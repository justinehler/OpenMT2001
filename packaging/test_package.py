"""Synthetic package contracts; no game files or signing credentials required."""

import contextlib
import hashlib
import io
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import package


class PackagingTests(unittest.TestCase):
    def fixture(self, root, windows=False, ffmpeg=True):
        (root / "target/release").mkdir(parents=True)
        suffix = ".exe" if windows else ""
        binary = root / f"target/release/game{suffix}"
        binary.write_bytes(b"synthetic executable\n")
        binary.chmod(0o755)
        for name in package.DOCS:
            (root / name).write_text("synthetic documentation\n")
        (root / "third_party/lua4").mkdir(parents=True)
        (root / "third_party/lua4/COPYRIGHT").write_text("synthetic license\n")
        (root / "Cargo.lock").write_text("synthetic lockfile\n")
        (root / "_dependency-licenses").mkdir()
        (root / "_dependency-licenses/Rust-runtime.html").write_text("synthetic Rust runtime notices\n")
        digest = hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest()
        for target, triple in package.TARGET_TRIPLES.items():
            (root / "_dependency-licenses" / f"dependencies-{target}.txt").write_text(
                f"Target: {triple}\nCargo.lock SHA256: {digest}\nsynthetic dependency copyright\n")
        (root / "do-not-ship.dat").write_text("unrelated local file\n")
        if ffmpeg:
            (root / "_ffmpeg/licenses").mkdir(parents=True)
            (root / f"_ffmpeg/ffmpeg{suffix}").write_bytes(b"synthetic ffmpeg\n")
            for name in (*package.FFMPEG_LICENSES, "ffmpeg-synthetic.tar.xz"):
                (root / "_ffmpeg/licenses" / name).write_text("synthetic notice\n")

    def test_platform_archives_contain_only_staged_files(self):
        for target in package.TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, windows=target.startswith("windows-"))
                with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                    staged = package.stage(root, target)
                if target.startswith("macos-"):
                    (staged / "Contents/Info.plist").write_bytes(b"synthetic metadata\n")
                    (staged / "Contents/Resources/OpenMT2001.icns").write_bytes(b"synthetic icon\n")
                archive = package.archive(root, target)
                with contextlib.redirect_stdout(io.StringIO()):
                    names = package.inspect(archive)
                self.assertEqual(archive.name, package.archive_name(target))
                self.assertFalse(any("do-not-ship" in name or "target/" in name for name in names))
                suffix = ".exe" if target.startswith("windows-") else ""
                self.assertTrue(any(name.endswith(f"/ffmpeg{suffix}") for name in names))
                self.assertTrue(any(name.endswith("/licenses/ffmpeg/COPYING.LGPLv2.1") for name in names))
                self.assertTrue(any(name.endswith(f"/licenses/dependencies-{target}.txt") for name in names))
                resources = staged / "Contents/Resources" if target.startswith("macos-") else staged
                self.assertEqual((resources / "COMMIT").read_text(), "a" * 40 + "\n")

    def test_staging_rejects_missing_stale_or_wrong_target_notices(self):
        for contents in (None, "", "Target: wrong\n", "Cargo.lock SHA256: old\n"):
            with self.subTest(contents=contents), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root)
                notice = root / "_dependency-licenses/dependencies-linux-x86_64.txt"
                if contents is None:
                    notice.unlink()
                else:
                    notice.write_text(contents)
                with self.assertRaises((ValueError, FileNotFoundError)):
                    package.stage(root, "linux-x86_64")
                self.assertFalse((root / "_package").exists())

    def test_inspection_requires_dependency_notices(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "linux-x86_64")
            notice = staged / "licenses/dependencies-linux-x86_64.txt"
            notice.unlink()
            with self.assertRaisesRegex(ValueError, "dependencies-linux-x86_64.txt"):
                package.inspect(package.archive(root, "linux-x86_64"))

    def test_macos_inspection_requires_app_metadata_and_icon(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="c" * 40):
                app = package.stage(root, "macos-arm64")
            for missing in ("Info.plist", "OpenMT2001.icns"):
                archive = package.archive(root, "macos-arm64")
                with self.assertRaisesRegex(ValueError, missing):
                    package.inspect(archive)
                destination = (app / "Contents/Info.plist" if missing == "Info.plist"
                               else app / "Contents/Resources/OpenMT2001.icns")
                destination.write_bytes(b"synthetic fixture\n")
            with contextlib.redirect_stdout(io.StringIO()):
                package.inspect(package.archive(root, "macos-arm64"))

    def test_every_archive_requires_ffmpeg_licenses_and_source(self):
        for target in package.TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, windows=target.startswith("windows-"))
                with patch.dict(os.environ, OPENMT_COMMIT="b" * 40):
                    staged = package.stage(root, target)
                macos = target.startswith("macos-")
                resources = staged / "Contents/Resources" if macos else staged
                binaries = staged / "Contents/MacOS" if macos else staged
                if macos:
                    (staged / "Contents/Info.plist").write_bytes(b"synthetic metadata\n")
                    (resources / "OpenMT2001.icns").write_bytes(b"synthetic icon\n")
                suffix = ".exe" if target.startswith("windows-") else ""
                required = [binaries / f"ffmpeg{suffix}"]
                required.extend(resources / "licenses/ffmpeg" / name
                                for name in (*package.FFMPEG_LICENSES, "ffmpeg-synthetic.tar.xz"))
                for missing in required:
                    with self.subTest(missing=missing.name):
                        original = missing.read_bytes()
                        missing.unlink()
                        with self.assertRaisesRegex(ValueError, "Missing"):
                            package.inspect(package.archive(root, target))
                        # A directory with the expected filename cannot stand in for a file.
                        missing.mkdir()
                        with self.assertRaisesRegex(ValueError, "Missing"):
                            package.inspect(package.archive(root, target))
                        missing.rmdir()
                        missing.write_bytes(original)
                with contextlib.redirect_stdout(io.StringIO()):
                    package.inspect(package.archive(root, target))

    def test_checksums_cover_all_archives_and_reject_missing_platform(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for target in package.TARGETS:
                (root / package.archive_name(target)).write_bytes(target.encode())
            package.checksums(root)
            lines = (root / "SHA256SUMS").read_text().splitlines()
            self.assertEqual(len(lines), 3)
            for line in lines:
                digest, name = line.split("  ")
                self.assertEqual(digest, hashlib.sha256((root / name).read_bytes()).hexdigest())
            (root / package.archive_name(package.TARGETS[0])).unlink()
            with self.assertRaises(ValueError):
                package.checksums(root)

    def test_identity_rejects_environment_file_injection(self):
        root = Path(__file__).resolve().parents[1]
        with patch.dict(os.environ, GITHUB_REF="refs/tags/v1.2.3", GITHUB_SHA="a" * 40):
            self.assertEqual(package.identity(root), f"OPENMT_VERSION=1.2.3\nOPENMT_COMMIT={'a' * 40}")
        with patch.dict(os.environ, GITHUB_REF="refs/tags/v1\nINJECTED=value", GITHUB_SHA="a" * 40):
            with self.assertRaises(ValueError):
                package.identity(root)

    @unittest.skipUnless(os.name == "posix", "macOS signing uses a POSIX shell")
    def test_signing_without_secrets_does_not_invoke_apple_tools(self):
        script = Path(__file__).with_name("sign-macos.sh")
        result = subprocess.run(
            ["bash", script.as_posix(), "/does/not/exist.app"],
            env={key: value for key, value in os.environ.items() if not key.startswith("MACOS_")},
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("shipping unsigned", result.stdout)

    @unittest.skipUnless(os.name == "posix", "POSIX command stubs")
    def test_signing_includes_ffmpeg_notarizes_and_cleans_up_on_failure(self):
        for status in ("Accepted", "Invalid"):
            with self.subTest(status=status), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                app = root / "OpenMT2001.app"
                (app / "Contents/MacOS").mkdir(parents=True)
                (app / "Contents/Info.plist").write_text("synthetic metadata")
                for name in ("openmt2001", "ffmpeg", "helper.dylib"):
                    (app / f"Contents/MacOS/{name}").write_text("synthetic Mach-O")
                commands = root / "bin"
                commands.mkdir()
                stubs = {
                    "security": 'echo "security $1" >> "$SIGN_TRACE"',
                    "file": 'echo Mach-O',
                    "codesign": 'for arg; do last="$arg"; done; echo "codesign $last" >> "$SIGN_TRACE"; [[ " $* " == *" --verify "* || " $* " == *" --options runtime "* ]]',
                    "ditto": 'echo ditto >> "$SIGN_TRACE"; for arg; do last="$arg"; done; touch "$last"',
                    "xcrun": 'echo "xcrun $1 $2" >> "$SIGN_TRACE"; if [[ "$1 $2" == "notarytool submit" ]]; then printf \'{"status":"%s"}\\n\' "$NOTARY_STATUS"; fi',
                }
                for name, body in stubs.items():
                    path = commands / name
                    path.write_text("#!/usr/bin/env bash\nset -euo pipefail\n" + body + "\n")
                    path.chmod(0o755)
                trace = root / "trace"
                environment = dict(os.environ, PATH=f"{commands}:{os.environ['PATH']}", RUNNER_TEMP=directory, SIGN_TRACE=str(trace), NOTARY_STATUS=status)
                environment.update({name: "synthetic-test-value" for name in ("MACOS_CERTIFICATE_PASSWORD", "MACOS_SIGNING_IDENTITY", "MACOS_NOTARY_APPLE_ID", "MACOS_NOTARY_PASSWORD", "MACOS_NOTARY_TEAM_ID")})
                environment["MACOS_CERTIFICATE_P12_BASE64"] = "dGVzdA=="
                result = subprocess.run(["bash", str(Path(__file__).with_name("sign-macos.sh")), str(app)], env=environment, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0 if status == "Accepted" else 1, result.stderr)
                operations = trace.read_text()
                for name in ("openmt2001", "ffmpeg", "helper.dylib"):
                    self.assertIn(f"codesign {app}/Contents/MacOS/{name}", operations)
                self.assertIn(f"codesign {app}\n", operations)
                self.assertIn("xcrun notarytool submit", operations)
                self.assertEqual("xcrun stapler staple" in operations, status == "Accepted")
                self.assertTrue(operations.endswith("security delete-keychain\n"))
                self.assertFalse(list(root.glob("openmt-sign.*")))
                self.assertNotIn("synthetic-test-value", result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
