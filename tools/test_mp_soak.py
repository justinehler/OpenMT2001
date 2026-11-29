"""Exercise host-loss orchestration without a game install or child processes."""
import contextlib
import importlib.machinery
import importlib.util
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

loader = importlib.machinery.SourceFileLoader("mp_soak", str(Path(__file__).with_name("mp-soak")))
spec = importlib.util.spec_from_loader(loader.name, loader)
soak = importlib.util.module_from_spec(spec)
loader.exec_module(soak)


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
            summary = "survivors after host loss: first divergent hour: day 1 10:00 (host tick 8750, client 1 tick 8750): shared tag 3"
            with contextlib.redirect_stdout(output):
                soak.first_byte(summary, out, ["host", "client1", "client2"], [0])
            self.assertIn("first difference at byte 1", output.getvalue())

    def test_host_cut_passes_both_survivors_to_the_comparator(self):
        self.assertEqual(self.run_soak(0), 0)

    def test_a_survivor_comparison_failure_fails_the_soak(self):
        self.assertEqual(self.run_soak(1), 1)


if __name__ == "__main__":
    unittest.main()
