"""Synthetic release inventory and publication gates; no platform tools needed."""

import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest

import package


REPOSITORY = Path(__file__).resolve().parents[1]


class ReleaseFileTests(unittest.TestCase):
    def fill(self, directory):
        for name in package.RELEASE_FILE_NAMES:
            (directory / name).write_bytes(f"invented payload for {name}\n".encode())

    def test_inventory_preserves_portable_names_and_recommended_or_optional_downloads(self):
        self.assertEqual(set(package.RELEASE_FILES), set(package.TARGETS))
        self.assertEqual(len(package.RELEASE_FILE_NAMES), 8)
        self.assertEqual(len(set(package.RELEASE_FILE_NAMES)), 8)
        for target, files in package.RELEASE_FILES.items():
            with self.subTest(target=target):
                self.assertEqual([name for name, role in files if role == "portable"],
                                 [package.archive_name(target)])
                self.assertEqual(sum(role in ("recommended", "optional") for _, role in files), 1)
        self.assertEqual([name for files in package.RELEASE_FILES.values()
                          for name, role in files if role == "optional"], [package.MACOS_DMG])

    def test_checksums_cover_every_present_format_with_or_without_expectations(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.fill(directory)
            for expected in ((), package.RELEASE_FILE_NAMES):
                with self.subTest(expected=expected):
                    package.checksums(directory, expected)
                    actual = (directory / "SHA256SUMS").read_text().splitlines()
                    self.assertEqual(actual, [
                        f"{hashlib.sha256((directory / name).read_bytes()).hexdigest()}  {name}"
                        for name in sorted(package.RELEASE_FILE_NAMES)
                    ])

    def test_repeatable_expect_cli_rejects_each_missing_release_file(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.fill(directory)
            command = [sys.executable, str(REPOSITORY / "packaging/package.py"),
                       "checksums", str(directory)]
            for name in package.RELEASE_FILE_NAMES:
                command += ["--expect", name]
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            for name in package.RELEASE_FILE_NAMES:
                with self.subTest(missing=name):
                    (directory / "SHA256SUMS").unlink(missing_ok=True)
                    (directory / name).unlink()
                    result = subprocess.run(command, capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f"Missing expected release files: ['{name}']", result.stderr)
                    self.assertFalse((directory / "SHA256SUMS").exists())
                    (directory / name).write_bytes(b"new\n")

    def test_default_checksums_require_every_nonoptional_download(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.fill(directory)
            (directory / package.MACOS_DMG).unlink()
            package.checksums(directory)
            self.assertEqual(len((directory / "SHA256SUMS").read_text().splitlines()), 7)
            for name in set(package.RELEASE_FILE_NAMES) - {package.MACOS_DMG}:
                with self.subTest(missing=name):
                    (directory / "SHA256SUMS").unlink(missing_ok=True)
                    path = directory / name
                    original = path.read_bytes()
                    path.unlink()
                    with self.assertRaisesRegex(ValueError, "Missing expected release files"):
                        package.checksums(directory)
                    self.assertFalse((directory / "SHA256SUMS").exists())
                    path.write_bytes(original)

    def test_checksums_reject_unknown_files_and_expected_names(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.fill(directory)
            with self.assertRaisesRegex(ValueError, "Unknown expected"):
                package.checksums(directory, ["invented-unknown"])
            (directory / "openmt2001-invented").write_bytes(b"invented extra\n")
            with self.assertRaisesRegex(ValueError, "Unexpected release"):
                package.checksums(directory)

    def test_checksums_require_regular_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.fill(directory)
            path = directory / package.RELEASE_FILE_NAMES[0]
            path.unlink()
            path.mkdir()
            with self.assertRaisesRegex(ValueError, "Missing regular"):
                package.checksums(directory, package.RELEASE_FILE_NAMES)
            path.rmdir()
            if os.name == "posix":
                path.symlink_to(directory / package.RELEASE_FILE_NAMES[1])
                with self.assertRaisesRegex(ValueError, "Symlink"):
                    package.checksums(directory, package.RELEASE_FILE_NAMES)

    def test_workflow_expectations_and_documented_names_match_inventory(self):
        workflow = (REPOSITORY / ".github/workflows/package.yml").read_text()
        checksums = workflow.split("\n  checksums:\n", 1)[1].split("\n  smoke:\n", 1)[0]
        # The .dmg is optional until the signing job (environment-gated) produces it.
        required = set(package.RELEASE_FILE_NAMES) - {"openmt2001-macos-arm64.dmg"}
        self.assertEqual(set(re.findall(r"--expect (\S+)", checksums)), required)
        self.assertIn("needs: [build, appimage, linux-packages, windows-installer]", checksums)
        self.assertIn("pattern: openmt2001-*", checksums)
        for document in ("docs/ALPHA.md", "README.md", "packaging/START-HERE.txt",
                         ".github/workflows/alpha.yml"):
            contents = (REPOSITORY / document).read_text()
            for name in package.RELEASE_FILE_NAMES:
                with self.subTest(document=document, name=name):
                    self.assertIn(name, contents)

    @unittest.skipUnless(os.name == "posix", "publication gate runs on Linux")
    def test_nightly_publication_gate_checks_missing_files_and_corruption(self):
        workflow = (REPOSITORY / ".github/workflows/alpha.yml").read_text()
        gate = workflow.split("      - name: Verify every download before publishing\n", 1)[1]
        gate = gate.split("      - name:", 1)[0].split("        run: |\n", 1)[1]
        script = textwrap.dedent(gate)
        self.assertEqual(set(re.findall(r"openmt2001-[\w.\-]+", script)),
                         set(package.RELEASE_FILE_NAMES) - {"openmt2001-macos-arm64.dmg"})
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "dist"
            directory.mkdir()
            self.fill(directory)
            package.checksums(directory, package.RELEASE_FILE_NAMES)
            result = subprocess.run(["bash", "-c", script], cwd=root, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            # The .dmg is optional (only the environment-gated signing job builds it).
            for name in (*(n for n in package.RELEASE_FILE_NAMES if not n.endswith(".dmg")), "SHA256SUMS"):
                with self.subTest(missing=name):
                    path = directory / name
                    original = path.read_bytes()
                    path.unlink()
                    result = subprocess.run(["bash", "-c", script], cwd=root, capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f"Missing expected release file: {name}", result.stderr)
                    path.write_bytes(original)
            (directory / package.RELEASE_FILE_NAMES[0]).write_bytes(b"bad\n")
            result = subprocess.run(["bash", "-c", script], cwd=root, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("FAILED", result.stdout)


if __name__ == "__main__":
    unittest.main()
