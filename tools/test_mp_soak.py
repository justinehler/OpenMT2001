"""Synthetic checks for multiplayer loss and auction soak orchestration."""
import contextlib
import importlib.machinery
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

loader = importlib.machinery.SourceFileLoader("mp_soak", str(Path(__file__).with_name("mp-soak")))
spec = importlib.util.spec_from_loader(loader.name, loader)
soak = importlib.util.module_from_spec(spec)
loader.exec_module(soak)


class FreezeTests(unittest.TestCase):
    def test_stops_at_the_tick_and_continues_after_the_duration(self):
        signals = []
        running = SimpleNamespace(pid=1, poll=lambda: None, send_signal=signals.append)
        with tempfile.TemporaryDirectory() as out:
            log = Path(out, "host.log")
            log.write_text('{"tick":100}\n')
            peers = [("host", running, None, None)]
            freeze = soak.Freeze(0, 5.0, 200)
            clock = [10.0]
            with patch.object(soak.time, "monotonic", lambda: clock[0]), \
                    contextlib.redirect_stdout(io.StringIO()):
                freeze.step(peers, out)
                self.assertEqual(signals, [])
                log.write_text('{"tick":200}\n')
                freeze.step(peers, out)
                clock[0] = 14.9
                freeze.step(peers, out)
                self.assertEqual(signals, [soak.signal.SIGSTOP])
                clock[0] = 15.0
                freeze.step(peers, out)
                freeze.step(peers, out)
        self.assertEqual(signals, [soak.signal.SIGSTOP, soak.signal.SIGCONT])
        self.assertTrue(freeze.done)


class HostLossTests(unittest.TestCase):
    def run_soak(self, comparison_status):
        class Peer:
            pid = 12345

            def __init__(self, command, stdout, stderr):
                self.host = "--host" in command
                self.killed = False
                stdout.write('{"tick":8125}\n')
                stdout.flush()

            def poll(self):
                return -9 if self.killed else (None if self.host else 0)

            def kill(self):
                self.killed = True

        comparisons = []

        def compare(command, **_):
            comparisons.append(command)
            return subprocess.CompletedProcess(command, comparison_status, "comparison result\n", "")

        with tempfile.TemporaryDirectory() as out:
            args = ["mp-soak", "game", "--players", "3", "--drop-host", "8125", "--out", out]
            with patch.object(soak.sys, "argv", args), patch.object(soak.subprocess, "Popen", Peer), \
                    patch.object(soak.subprocess, "run", compare), patch.object(soak.time, "sleep"), \
                    contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                result = soak.main()
            self.assertEqual(comparisons, [[
                "game", "headless", "--compare", "--lost", "0",
                str(Path(out, "host.log")), str(Path(out, "client1.log")), str(Path(out, "client2.log")),
            ]])
            return result

    def test_post_cut_byte_diagnostic_compares_the_two_survivors(self):
        with tempfile.TemporaryDirectory() as out:
            for name, contents in [("host", b"old"), ("client1", b"abc"), ("client2", b"axc")]:
                shared = Path(out, f"{name}-shared")
                shared.mkdir()
                (shared / "8750-3.bin").write_bytes(contents)
            output = io.StringIO()
            summary = "survivors after host loss (reference client 1): first divergent hour: day 1 10:00 (host tick 8750, client 1 tick 8750): shared tag 3"
            with contextlib.redirect_stdout(output):
                soak.first_byte(summary, out, ["host", "client1", "client2"], [0])
            self.assertIn("first difference at byte 1", output.getvalue())

    def test_host_cut_passes_both_survivors_to_the_comparator(self):
        self.assertEqual(self.run_soak(0), 0)

    def test_a_survivor_comparison_failure_fails_the_soak(self):
        self.assertEqual(self.run_soak(1), 1)


class DelayedRunTests(unittest.TestCase):
    def run_delayed(self, sample=None):
        relay = SimpleNamespace(port=2345, stalls=0, errors=[], close=lambda: None)

        class Peer:
            pid = 1

            def __init__(self, command, stdout, stderr):
                if "--host" in command and sample:
                    stdout.write(json.dumps(sample) + "\n")
                    stdout.flush()

            def poll(self):
                return 0

        with tempfile.TemporaryDirectory() as out, patch.object(soak.sys, "argv", [
            "mp-soak", "game", "--delay-ms", "50", "--out", out,
        ]), patch.object(soak, "DelayRelay", return_value=relay), patch.object(
            soak.subprocess, "Popen", Peer
        ), patch.object(soak.subprocess, "run", return_value=SimpleNamespace(
            stdout="in sync\n", stderr="", returncode=0
        )), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return soak.main()

    def test_zero_compared_samples_cannot_pass_a_delayed_run(self):
        self.assertEqual(self.run_delayed(), 1)
        self.assertEqual(self.run_delayed(dict(sample=200, result="no local sample")), 1)
        self.assertEqual(self.run_delayed(dict(sample=200, result="match")), 0)

    def test_start_failure_closes_relay_and_logs(self):
        with tempfile.TemporaryDirectory() as out, patch.object(soak.sys, "argv", [
            "mp-soak", "game", "--delay-ms", "50", "--out", out,
        ]), patch.object(soak, "DelayRelay") as relay, patch.object(
            soak.subprocess, "Popen", side_effect=FileNotFoundError
        ) as popen, contextlib.redirect_stderr(io.StringIO()):
            relay.return_value.errors = []
            with self.assertRaises(FileNotFoundError):
                soak.main()
            relay.return_value.close.assert_called_once()
            self.assertTrue(popen.call_args.kwargs["stdout"].closed)
            self.assertTrue(popen.call_args.kwargs["stderr"].closed)


class AuthorityLossTests(unittest.TestCase):
    def run_losses(self, humans, second_promotion=True):
        peers = []

        class Peer:
            def __init__(self, command, stdout, stderr):
                self.index = len(peers)
                self.pid = self.index + 1
                self.stdout = stdout
                self.killed = self.promoted = self.finished = False
                peers.append(self)
                self.write(dict(tick=5000))

            def write(self, event):
                self.stdout.write(json.dumps(event, separators=(",", ":")) + "\n")
                self.stdout.flush()

            def poll(self):
                if self.killed:
                    return -9
                if self.index == 1 and peers[0].killed and not self.promoted:
                    self.write(dict(tick=5500, event="promoted"))
                    self.write(dict(tick=10000))
                    self.promoted = True
                if self.index >= 2 and peers[1].killed and not self.finished:
                    if self.index == 2 and second_promotion:
                        self.write(dict(tick=10500, event="promoted"))
                    if humans == 3:
                        self.write(dict(tick=10525, sequence="Win"))
                    self.write(dict(tick=15000))
                    self.finished = True
                return 0 if self.finished else None

            def kill(self):
                self.killed = True

        with tempfile.TemporaryDirectory() as out, patch.object(soak.sys, "argv", [
            "mp-soak", "game", "--out", out, "--players", str(humans),
            "--drop-authority", "5000", "--drop-authority", "10000",
        ]), patch.object(soak.subprocess, "Popen", Peer), patch.object(
            soak.subprocess, "run", return_value=SimpleNamespace(stdout="in sync\n", stderr="", returncode=0)
        ) as compare, patch.object(soak.time, "sleep"), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            result = soak.main()
        self.assertEqual([p.killed for p in peers], [True, True] + [False] * (humans - 2))
        self.assertEqual(compare.call_args.args[0][3:7], ["--lost", "0", "--lost", "1"])
        return result

    def test_second_loss_kills_the_observed_promoted_peer(self):
        for humans in (3, 4):
            with self.subTest(humans=humans):
                self.assertEqual(self.run_losses(humans), 0)

    def test_each_authority_loss_requires_another_promotion(self):
        self.assertEqual(self.run_losses(4, second_promotion=False), 1)


class RemovedHumanTests(unittest.TestCase):
    def test_removed_process_waits_through_host_loss_and_ignores_sample_results(self):
        peers, frame = [], [0]
        with tempfile.TemporaryDirectory() as out:
            release = Path(out, "release-result")

            class Peer:
                def __init__(self, command, stdout, stderr):
                    self.index = len(peers)
                    self.pid = self.index + 1
                    self.stdout, self.command = stdout, command
                    self.killed = self.removed = self.finished = False
                    peers.append(self)
                    self.write(dict(connected="host" if self.index == 0 else "client", slot=self.index))
                    self.write(dict(tick=0))

                def write(self, event):
                    self.stdout.write(json.dumps(event, separators=(",", ":")) + "\n")
                    self.stdout.flush()

                def poll(self):
                    if self.killed:
                        return -9
                    if self.index == 0 and frame[0] >= 2:
                        self.write(dict(tick=27000))
                        self.write(dict(sample=27000, result="match"))
                    if self.index == 1 and frame[0] >= 1 and not self.removed:
                        self.write(dict(tick=24375, result=1, sequence="Lose"))
                        self.write(dict(end="result 1", ticks=24375))
                        self.removed = True
                    if self.index == 2 and frame[0] >= 4 and not self.finished:
                        self.write(dict(tick=30000, result=2, sequence="Win"))
                        self.finished = True
                    if self.index == 1:
                        return 0 if release.exists() else None
                    return 0 if self.finished else None

                def kill(self):
                    self.killed = True

            def advance(_):
                if frame[0] < 4:
                    self.assertFalse(release.exists(), "a sample is not a completed result")
                frame[0] += 1
                self.assertLess(frame[0], 10, "orchestration never released the removed process")

            with patch.object(soak.sys, "argv", [
                "mp-soak", "game", "--out", out, "--players", "3",
                "--bankrupt-slot", "1", "--drop-host", "27000", "--starting-cash", "0:20000",
            ]), patch.object(soak.subprocess, "Popen", Peer), patch.object(
                soak.subprocess, "run", return_value=SimpleNamespace(stdout="in sync\n", stderr="", returncode=0)
            ), patch.object(soak.time, "sleep", advance), contextlib.redirect_stdout(io.StringIO()), \
                    contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(soak.main(), 0)
            self.assertTrue(release.exists())
            self.assertIn("--hold-result", peers[1].command)
            self.assertTrue(all("0:20000" in peer.command and "1:-1000000" in peer.command for peer in peers))
            self.assertEqual([p.killed for p in peers], [True, False, False])


class AuctionDropTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.out = Path(self.temp.name)
        self.bidding = dict(tick=1000, auction="bidding", auction_id=1, category=1, winner=-1)
        self.resolved = dict(self.bidding, tick=1100, auction="resolved", winner=1)
        self.promoted = dict(tick=1050, event="promoted", role="host")
        self.summary = dict(peer="host", tick=15000, outcome="result shown")

    def write(self, name, *events, partial=""):
        path = self.out / f"{name}.log"
        path.write_text("".join(json.dumps(event) + "\n" for event in events) + partial)
        return path

    def test_waits_for_both_peers_and_same_auction(self):
        self.write("host", self.bidding)
        self.assertIsNone(soak.bidding_on_both(self.out))
        self.write("client1", dict(self.bidding, category=6))
        self.assertIsNone(soak.bidding_on_both(self.out))
        self.write("client1", self.bidding, partial='{"tick":')
        self.assertEqual(soak.bidding_on_both(self.out), [self.bidding, self.bidding])

    def test_old_bidding_cannot_trigger_drop_after_settlement(self):
        self.write("host", self.bidding, dict(self.bidding, auction="settling"))
        self.write("client1", self.bidding)
        self.assertIsNone(soak.bidding_on_both(self.out))
        self.write("host", self.bidding)
        self.write("client1", self.bidding, self.resolved)
        self.assertIsNone(soak.bidding_on_both(self.out))

    @patch("builtins.print")
    def test_requires_exactly_one_resolution_after_promotion_and_clock_progress(self, _print):
        path = self.write("client1", self.bidding, self.promoted, self.resolved, self.summary)
        self.assertTrue(soak.auction_survived(path, self.bidding))
        for events in (
            [self.bidding, self.promoted, self.summary],
            [self.bidding, self.resolved, self.promoted, self.summary],
            [self.bidding, dict(self.bidding, auction="settling"), self.promoted,
             self.resolved, self.summary],
            [self.bidding, self.promoted, self.resolved, self.resolved, self.summary],
            [self.bidding, self.promoted, dict(self.resolved, category=6), self.summary],
            [self.bidding, self.promoted, self.resolved, dict(self.summary, tick=1100)],
        ):
            with self.subTest(events=events):
                self.assertFalse(soak.auction_survived(self.write("client1", *events), self.bidding))

    @patch("builtins.print")
    def test_auction_mode_waits_on_host_kills_only_host_and_compares_survivor(self, _print):
        peers = []
        bidding, promoted, resolved, summary = (
            self.bidding, self.promoted, self.resolved, self.summary)

        class Peer:
            def __init__(self, command, stdout, stderr):
                self.command, self.stdout = command, stdout
                self.pid = len(peers) + 1
                self.killed = self.finished = False
                peers.append(self)
                stdout.write(json.dumps(bidding) + "\n")
                stdout.flush()

            def kill(self):
                self.killed = True

            def poll(self):
                if self.killed:
                    return -9
                if self.pid == 2 and peers[0].killed:
                    if not self.finished:
                        for event in (promoted, resolved, summary):
                            self.stdout.write(json.dumps(event, separators=(",", ":")) + "\n")
                        self.stdout.flush()
                        self.finished = True
                    return 0
                return None

        with patch.object(soak.sys, "argv", [
            "mp-soak", "game", "--out", str(self.out), "--drop-host-in-auction",
            "--", "--auctions", "pass",
        ]), patch.object(soak, "free_port", return_value=2300), patch.object(
            soak.subprocess, "Popen", side_effect=Peer
        ), patch.object(soak.subprocess, "run", return_value=SimpleNamespace(
            stdout="survivor summary\n", stderr="", returncode=0
        )) as compare, patch.object(soak.time, "sleep"):
            self.assertEqual(soak.main(), 0)
        self.assertEqual([peer.killed for peer in peers], [True, False])
        host_auctions = [i for i, arg in enumerate(peers[0].command) if arg == "--auctions"]
        self.assertEqual(peers[0].command[host_auctions[-1] + 1], "wait")
        self.assertEqual(peers[1].command[peers[1].command.index("--auctions") + 1], "pass")
        self.assertEqual(compare.call_args.args[0][3:5], ["--lost", "0"])

    @patch("builtins.print")
    def test_auction_mode_rejects_extra_humans_before_starting_peers(self, _print):
        with patch.object(soak.sys, "argv", [
            "mp-soak", "game", "--players", "3", "--drop-host-in-auction",
        ]), patch.object(soak.subprocess, "Popen") as popen, patch.object(soak.sys, "stderr"):
            with self.assertRaises(SystemExit) as error:
                soak.main()
        self.assertEqual(error.exception.code, 2)
        popen.assert_not_called()


if __name__ == "__main__":
    unittest.main()
