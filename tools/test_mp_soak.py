"""Synthetic log checks; run with python3 -m unittest discover -s tools."""
import importlib.machinery
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

loader = importlib.machinery.SourceFileLoader("mp_soak", str(Path(__file__).with_name("mp-soak")))
spec = importlib.util.spec_from_loader(loader.name, loader)
soak = importlib.util.module_from_spec(spec)
loader.exec_module(soak)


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
                            self.stdout.write(json.dumps(event) + "\n")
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
            stdout="survivor summary\n", returncode=0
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
