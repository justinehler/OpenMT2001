"""Deployment files that must follow the workspace; no Docker or network needed."""

from pathlib import Path
import re
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[1]


class DeployFileTests(unittest.TestCase):
    def test_online_services_image_builds_with_the_workspace_lock(self):
        dockerfile = (ROOT / "deploy/online-services/Dockerfile").read_text(encoding="utf-8")
        # Cargo.lock belongs to the workspace: --locked rejects it beside a lone crate, so the
        # image needs the workspace manifest and the manifest of every member.
        self.assertIn("\nCOPY Cargo.toml Cargo.lock ./\n", dockerfile)
        members = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["members"]
        self.assertIn("crates/online-services", members)
        for member in members:
            if member != ".":
                with self.subTest(member=member):
                    self.assertIn(f"\nCOPY {member}/Cargo.toml {member}/Cargo.toml\n", dockerfile)
        # Only the service crate's sources are needed, and nothing else may be copied in.
        copies = re.findall(r"(?m)^COPY (?!--from=)(\S+(?: \S+)*) \S+$", dockerfile)
        self.assertEqual(sorted(copies), sorted(["Cargo.toml Cargo.lock", "crates/online-services/src"]
                                                + [f"{member}/Cargo.toml" for member in members if member != "."]))
        builds = re.findall(r"(?m)^RUN (cargo build(?:.*\\\n)*.*)$", dockerfile)
        self.assertEqual(len(builds), 1)
        for flag in ("--locked", "--release", "-p openmt-online-services",
                     "--bin openmt2001-directory", "--bin openmt2001-relay"):
            self.assertIn(flag, builds[0])


if __name__ == "__main__":
    unittest.main()
