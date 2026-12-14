"""Synthetic package contracts; no game files or signing credentials required."""

import contextlib
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import package
from test_windows_imports import invented_pe
from test_linux_versions import invented_elf


def unchecked_archive(root, target):
    """Forge malformed fixtures without passing through the production writer."""
    staging = root / "_package"
    base = staging / ("OpenMT2001.app" if target.startswith("macos-") else package.package_name(target))
    output = root / "dist" / package.archive_name(target)
    output.parent.mkdir(exist_ok=True)
    if output.suffix == ".zip":
        with zipfile.ZipFile(output, "w") as bundle:
            for path in base.rglob("*"):
                bundle.write(path, path.relative_to(staging).as_posix())
    else:
        with tarfile.open(output, "w:gz") as bundle:
            bundle.add(base, arcname=base.name)
            guide = staging / package.START_GUIDE
            if target.startswith("macos-") and guide.exists():
                bundle.add(guide, arcname=guide.name)
    return output


def build_environment(**values):
    """Hide the running CI job's own version and tag ref from version tests."""
    environment = {name: value for name, value in os.environ.items()
                   if name not in ("OPENMT_VERSION", "GITHUB_REF")}
    environment.update(values)
    return patch.dict(os.environ, environment, clear=True)


class PackagingTests(unittest.TestCase):
    def fixture(self, root, windows=False, ffmpeg=True):
        (root / "target/release").mkdir(parents=True)
        suffix = ".exe" if windows else ""
        binary = root / f"target/release/game{suffix}"
        binary.write_bytes(invented_pe() if windows else invented_elf())
        binary.chmod(0o755)
        for name in (*package.DOCS, *package.NOTICE_REFERENCES):
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text("synthetic documentation\n")
        launcher = root / "packaging/linux/OpenMT2001.desktop"
        launcher.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(Path(__file__).with_name("linux") / launcher.name, launcher)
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
            (root / f"_ffmpeg/ffmpeg{suffix}").write_bytes(
                invented_pe(("KERNEL32.dll", "msvcrt.dll")) if windows else invented_elf())
            for name in (*package.FFMPEG_LICENSES, package.FFMPEG_SOURCE):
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
                    (staged / "Contents/PkgInfo").write_text("synthetic app metadata\n")
                    (staged / "Contents/_CodeSignature").mkdir()
                    (staged / "Contents/_CodeSignature/CodeResources").write_text("synthetic signing metadata\n")
                archive = package.archive(root, target)
                with contextlib.redirect_stdout(io.StringIO()):
                    names = package.inspect(archive)
                self.assertEqual(archive.name, package.archive_name(target))
                self.assertFalse(any("do-not-ship" in name or "target/" in name for name in names))
                suffix = ".exe" if target.startswith("windows-") else ""
                self.assertTrue(any(name.endswith(f"/ffmpeg{suffix}") for name in names))
                self.assertTrue(any(name.endswith("/licenses/ffmpeg/COPYING.LGPLv2.1") for name in names))
                self.assertTrue(any(name.endswith(f"/licenses/dependencies-{target}.txt") for name in names))
                for name in (*package.DOCS, *package.NOTICE_REFERENCES):
                    self.assertTrue(any(member.endswith(f"/{name}") for member in names), name)
                resources = staged / "Contents/Resources" if target.startswith("macos-") else staged
                self.assertEqual((resources / "COMMIT").read_text(), "a" * 40 + "\n")
                guide = resources / package.START_GUIDE
                self.assertIn(f"START ON {dict(linux='LINUX', windows='WINDOWS', macos='macOS')[target.split('-')[0]]}",
                              guide.read_text())
                self.assertNotIn(b"\r", guide.read_bytes())
                self.assertTrue(all(len(line) <= 78 for line in guide.read_text().splitlines()))
                self.assertIn(guide.relative_to(root / "_package").as_posix(), names)
                if target.startswith("macos-"):
                    self.assertEqual((staged.parent / package.START_GUIDE).read_bytes(), guide.read_bytes())
                    self.assertIn(package.START_GUIDE, names)

    def test_inspection_requires_each_start_guide_copy(self):
        for target in package.TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, windows=target.startswith("windows-"))
                with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                    staged = package.stage(root, target)
                macos = target.startswith("macos-")
                resources = staged / "Contents/Resources" if macos else staged
                if macos:
                    (staged / "Contents/Info.plist").write_text("synthetic metadata\n")
                    (resources / "OpenMT2001.icns").write_text("synthetic icon\n")
                guides = [resources / package.START_GUIDE]
                if macos:
                    guides.append(staged.parent / package.START_GUIDE)
                for guide in guides:
                    contents = guide.read_bytes()
                    guide.unlink()
                    with self.assertRaisesRegex(ValueError, "START HERE.txt"):
                        package.inspect(unchecked_archive(root, target))
                    with self.assertRaisesRegex(ValueError, "START HERE.txt"):
                        package.archive(root, target)
                    guide.write_bytes(contents)

    def test_every_licence_path_named_in_the_notices_ships_in_every_package(self):
        # A reader of THIRD_PARTY_NOTICES.md must find each file it points to in the same download.
        root = Path(package.__file__).resolve().parents[1]
        notices = (root / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8")
        references = set(re.findall(r"`((?:licenses|third_party)/[^`\s]+)`", notices))
        references |= set(re.findall(r"\]\(((?:licenses|third_party)/[^)\s]+)\)", notices))
        for expected in ("licenses/NotoSans-OFL.txt", "licenses/FFmpeg-LGPL-2.1.txt",
                         "licenses/ffmpeg/", "third_party/lua4/COPYRIGHT"):
            self.assertIn(expected, references)
        for name in package.NOTICE_REFERENCES:
            self.assertTrue((root / name).is_file(), name)
        for target in package.TARGETS:
            required, _ = package.package_files(target)
            resources = ("OpenMT2001.app/Contents/Resources" if target.startswith("macos-")
                         else package.package_name(target))
            for reference in sorted(references):
                with self.subTest(target=target, reference=reference):
                    path = f"{resources}/{reference}"
                    if reference.endswith("/"):
                        self.assertTrue(any(name.startswith(path) for name in required), path)
                    else:
                        self.assertIn(path, required)

    def test_start_guide_template_has_no_unresolved_markers(self):
        # A stranger reads this file: no [[TODO]] marker may ship in any archive.
        package.check_no_markers(Path(package.__file__).with_name("START-HERE.txt"))

    def test_release_marker_gate_rejects_unresolved_and_accepts_finished_text(self):
        with tempfile.TemporaryDirectory() as directory:
            guide = Path(directory) / package.START_GUIDE
            guide.write_text("invented guide\n[[INVENTED-TODO]]\n[[ANOTHER-TODO]]\n")
            with self.assertRaisesRegex(ValueError, r"\[\[ANOTHER-TODO\]\].*\[\[INVENTED-TODO\]\]"):
                package.check_no_markers(guide)
            guide.write_text("invented finished guide\n")
            package.check_no_markers(guide)

    @unittest.skipUnless(os.name == "posix", "POSIX executable modes")
    def test_macos_archive_preserves_modes_and_has_no_appledouble_entries(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                app = package.stage(root, "macos-arm64")
            (app / "Contents/Info.plist").write_text("synthetic metadata\n")
            (app / "Contents/Resources/OpenMT2001.icns").write_text("synthetic icon\n")
            signature = app / "Contents/_CodeSignature/CodeResources"
            signature.parent.mkdir()
            signature.write_bytes(b"synthetic resource seal\n")
            for name in ("openmt2001", "ffmpeg"):
                (app / "Contents/MacOS" / name).chmod(0o755)
            with tarfile.open(package.archive(root, "macos-arm64")) as bundle:
                self.assertFalse(any(part.startswith("._") for name in bundle.getnames()
                                     for part in Path(name).parts))
                for name in ("openmt2001", "ffmpeg"):
                    member = bundle.getmember(f"OpenMT2001.app/Contents/MacOS/{name}")
                    self.assertEqual(member.mode, 0o755)
                self.assertEqual(bundle.extractfile("OpenMT2001.app/Contents/_CodeSignature/CodeResources").read(),
                                 signature.read_bytes())

    @unittest.skipUnless(os.name == "posix", "POSIX executable modes")
    def test_macos_archive_preserves_modes_and_has_no_appledouble_entries(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                app = package.stage(root, "macos-arm64")
            (app / "Contents/Info.plist").write_text("synthetic metadata\n")
            (app / "Contents/Resources/OpenMT2001.icns").write_text("synthetic icon\n")
            signature = app / "Contents/_CodeSignature/CodeResources"
            signature.parent.mkdir()
            signature.write_bytes(b"synthetic resource seal\n")
            ticket = app / "Contents/CodeResources"
            ticket.write_bytes(b"OpenMT-staple-fixture-v1\n")
            for name in ("openmt2001", "ffmpeg"):
                (app / "Contents/MacOS" / name).chmod(0o755)
            archive = package.archive(root, "macos-arm64")
            with contextlib.redirect_stdout(io.StringIO()):
                package.inspect(archive)
            with tarfile.open(archive) as bundle:
                self.assertFalse(any(part.startswith("._") for name in bundle.getnames()
                                     for part in Path(name).parts))
                for name in ("openmt2001", "ffmpeg"):
                    member = bundle.getmember(f"OpenMT2001.app/Contents/MacOS/{name}")
                    self.assertEqual(member.mode, 0o755)
                self.assertEqual(bundle.extractfile("OpenMT2001.app/Contents/_CodeSignature/CodeResources").read(),
                                 signature.read_bytes())
                self.assertEqual(bundle.extractfile("OpenMT2001.app/Contents/CodeResources").read(),
                                 ticket.read_bytes())

    def test_staging_rejects_unexpected_decoder_files(self):
        for name in ("licenses/invented-player-data.bin", "licenses/nested/invented.txt",
                     "licenses/ffmpeg-invented.tar.xz", "invented-local-data.bin"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root)
                unexpected = root / "_ffmpeg" / name
                unexpected.parent.mkdir(parents=True, exist_ok=True)
                unexpected.write_text("invented data, never original game content\n")
                with self.assertRaisesRegex(ValueError, "Unexpected package input"):
                    package.stage(root, "linux-x86_64")
                self.assertFalse((root / "_package").exists())

    @unittest.skipUnless(os.name == "posix", "Unix file modes")
    def test_linux_launcher_and_generated_icon_are_required_and_executable(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "linux-x86_64")
            launcher = staged / "OpenMT2001.desktop"
            self.assertEqual(stat.S_IMODE(launcher.stat().st_mode), 0o755)
            icon = (staged / "openmt2001.png").read_bytes()
            self.assertEqual(icon[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual(struct.unpack_from(">II", icon, 16), (256, 256))
            # The compile-time embed generator and archive use identical artwork.
            generated = root / "embedded.png"
            subprocess.run([sys.executable, str(Path(__file__).with_name("linux") / "icon.py"), str(generated)], check=True)
            self.assertEqual(generated.read_bytes(), icon)
            for name in ("OpenMT2001.desktop", "openmt2001.png"):
                with self.subTest(name=name):
                    missing = staged / name
                    data, mode = missing.read_bytes(), stat.S_IMODE(missing.stat().st_mode)
                    missing.unlink()
                    with self.assertRaisesRegex(ValueError, "Missing package files"):
                        package.archive(root, "linux-x86_64")
                    with self.assertRaisesRegex(ValueError, "Missing package files"):
                        package.inspect(unchecked_archive(root, "linux-x86_64"))
                    missing.write_bytes(data)
                    missing.chmod(mode)
            launcher.chmod(0o644)
            with self.assertRaisesRegex(ValueError, "mode 0755"):
                package.archive(root, "linux-x86_64")
            with self.assertRaisesRegex(ValueError, "mode 0755"):
                package.inspect(unchecked_archive(root, "linux-x86_64"))

    @unittest.skipUnless(os.name == "posix", "Linux launcher uses a POSIX shell")
    def test_linux_desktop_exec_handles_spaces_and_apostrophes(self):
        source = Path(__file__).with_name("linux") / "OpenMT2001.desktop"
        contents = source.read_text()
        self.assertTrue(contents.startswith("[Desktop Entry]\n"))
        keys = dict(line.split("=", 1) for line in contents.splitlines() if "=" in line)
        for key, value in {"Type": "Application", "Name": "OpenMT2001",
                           "GenericName": "City-Building Strategy Game", "Terminal": "false",
                           "Categories": "Game;Simulation;StrategyGame;",
                           "Keywords": "city;tycoon;strategy;simulation;game;",
                           "StartupWMClass": "openmt2001", "Icon": "openmt2001"}.items():
            self.assertEqual(keys[key], value)
        self.assertTrue(keys["Comment"].strip())
        if validator := shutil.which("desktop-file-validate"):
            subprocess.run([validator, str(source)], check=True, capture_output=True)
        # Decode Desktop Entry string escapes, then Exec's double-quoted arguments.
        # Field codes expand AFTER tokenization, keeping %k a single argument.
        command = keys["Exec"].replace("\\\\", "\\")
        arguments = [re.sub(r'\\(["`$\\])', r'\1', quoted) if quoted else plain
                     for quoted, plain in re.findall(r'"((?:\\.|[^"\\])*)"|(\S+)', command)]
        self.assertEqual(arguments[-1], "%k")
        for name in ("downloaded game", "player's downloaded game"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                extracted = Path(directory) / name
                extracted.mkdir()
                launcher = extracted / source.name
                shutil.copyfile(source, launcher)
                stub = extracted / "openmt2001"
                stub.write_text('#!/bin/sh\npwd -P > launched-from\n')
                stub.chmod(0o755)
                subprocess.run([*arguments[:-1], str(launcher)], cwd=directory, check=True)
                self.assertEqual((extracted / "launched-from").read_text().strip(), str(extracted.resolve()))

    def test_windows_staging_rejects_crt_imports_in_either_executable(self):
        for name in ("target/release/game.exe", "_ffmpeg/ffmpeg.exe"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, windows=True)
                (root / name).write_bytes(invented_pe(("VCRUNTIME140.dll",)))
                with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                    with self.assertRaisesRegex(ValueError, "imports CRT redistributable"):
                        package.stage(root, "windows-x86_64")

    def test_windows_staging_and_inspection_reject_console_game(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root, windows=True)
            (root / "target/release/game.exe").write_bytes(invented_pe(subsystem=3))
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                with self.assertRaisesRegex(ValueError, "expected 2"):
                    package.stage(root, "windows-x86_64")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root, windows=True)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "windows-x86_64")
            (staged / "openmt2001.exe").write_bytes(invented_pe(subsystem=3))
            with self.assertRaisesRegex(ValueError, "expected 2"):
                package.inspect(unchecked_archive(root, "windows-x86_64"))

    def test_windows_archive_rechecks_staged_executables(self):
        for name in ("openmt2001.exe", "ffmpeg.exe"):
            for data in (invented_pe((), ("MSVCP140.dll",)), b"not a PE file"):
                with self.subTest(name=name, malformed=data[:2] != b"MZ"), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    self.fixture(root, windows=True)
                    with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                        staged = package.stage(root, "windows-x86_64")
                    (staged / name).write_bytes(data)
                    with self.assertRaises(ValueError):
                        package.archive(root, "windows-x86_64")
                    self.assertFalse((root / "dist").exists())

    def test_linux_staging_rejects_version_needs_in_either_executable(self):
        for name in ("target/release/game", "_ffmpeg/ffmpeg"):
            for version in ("GLIBC_2.39", "GLIBCXX_3.4", "CXXABI_1.3"):
                with self.subTest(name=name, version=version), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    self.fixture(root)
                    (root / name).write_bytes(invented_elf((("libc.so.6", (version,)),), weak=True))
                    with self.assertRaises(ValueError):
                        package.stage(root, "linux-x86_64")
                    self.assertFalse((root / "_package").exists())

    def test_linux_archive_and_inspection_recheck_both_executables(self):
        for name in ("openmt2001", "ffmpeg"):
            for data in (invented_elf((("libc.so.6", ("GLIBC_2.36",)),)),
                         invented_elf((("libstdc++.so.6", ("CXXABI_1.3",)),)), b"not an ELF"):
                with self.subTest(name=name, malformed=data[:4] != b"\x7fELF"), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    self.fixture(root)
                    with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                        staged = package.stage(root, "linux-x86_64")
                    (staged / name).write_bytes(data)
                    with self.assertRaises(ValueError):
                        package.archive(root, "linux-x86_64")
                    self.assertFalse((root / "dist").exists())
                    with self.assertRaises(ValueError):
                        package.inspect(unchecked_archive(root, "linux-x86_64"))

    @unittest.skipUnless(os.name == "posix", "POSIX symlink fixtures")
    def test_staging_rejects_symlinked_inputs(self):
        for name in ("_ffmpeg/licenses/SOURCE.txt", "_ffmpeg/licenses", "docs/ALPHA.md", "docs"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root)
                source = root / name
                replacement = root / "invented-link-target"
                source.rename(replacement)
                source.symlink_to(replacement, target_is_directory=replacement.is_dir())
                with self.assertRaisesRegex(ValueError, "Symlink"):
                    package.stage(root, "linux-x86_64")
                self.assertFalse((root / "_package").exists())

    def test_archiving_and_inspection_reject_unexpected_files(self):
        for target in package.TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, windows=target.startswith("windows-"))
                with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                    staged = package.stage(root, target)
                if target.startswith("macos-"):
                    (staged / "Contents/Info.plist").write_text("synthetic metadata\n")
                    (staged / "Contents/Resources/OpenMT2001.icns").write_text("synthetic icon\n")
                resources = staged / "Contents/Resources" if target.startswith("macos-") else staged
                for name in ("invented-save.bin", "licenses/invented.txt", "invented-empty-directory"):
                    unexpected = resources / name
                    unexpected.parent.mkdir(parents=True, exist_ok=True)
                    if name.endswith("directory"):
                        unexpected.mkdir()
                    else:
                        unexpected.write_text("invented data\n")
                    with self.assertRaisesRegex(ValueError, "Unexpected package input"):
                        package.archive(root, target)
                    if unexpected.is_dir():
                        unexpected.rmdir()
                    else:
                        unexpected.unlink()
                archive = package.archive(root, target)
                # Forge an archive outside the writer to test the independent gate.
                member = staged.name + "/invented-player-data.bin"
                if archive.suffix == ".zip":
                    with zipfile.ZipFile(archive, "a") as bundle:
                        bundle.writestr(member, "invented data\n")
                else:
                    (staged / "invented-player-data.bin").write_text("invented data\n")
                    with tarfile.open(archive, "w:gz") as bundle:
                        bundle.add(staged, arcname=staged.name)
                        if target.startswith("macos-"):
                            bundle.add(staged.parent / package.START_GUIDE, arcname=package.START_GUIDE)
                with self.assertRaisesRegex(ValueError, "Unexpected archive member"):
                    package.inspect(archive)

    def test_packaged_notice_and_guide_links_resolve(self):
        repository = Path(__file__).resolve().parents[1]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            for name in (*package.DOCS, *package.NOTICE_REFERENCES):
                (root / name).write_bytes((repository / name).read_bytes())
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "linux-x86_64")
            for document in ("THIRD_PARTY_NOTICES.md", "docs/ALPHA.md"):
                notice = staged / document
                for link in re.findall(r"\]\(([^)]+)\)", notice.read_text()):
                    if "://" not in link:
                        self.assertTrue((notice.parent / link.split("#")[0]).is_file(), link)
            for name in package.NOTICE_REFERENCES:
                self.assertEqual((staged / name).read_bytes(), (repository / name).read_bytes())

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
                package.inspect(unchecked_archive(root, "linux-x86_64"))

    def test_macos_inspection_requires_app_metadata_and_icon(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="c" * 40):
                app = package.stage(root, "macos-arm64")
            for missing in ("Info.plist", "OpenMT2001.icns"):
                with self.assertRaisesRegex(ValueError, missing):
                    package.inspect(unchecked_archive(root, "macos-arm64"))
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
                                for name in (*package.FFMPEG_LICENSES, package.FFMPEG_SOURCE))
                for missing in required:
                    with self.subTest(missing=missing.name):
                        original = missing.read_bytes()
                        missing.unlink()
                        with self.assertRaisesRegex(ValueError, "Missing"):
                            package.inspect(unchecked_archive(root, target))
                        # A directory with the expected filename cannot stand in for a file.
                        missing.mkdir()
                        with self.assertRaisesRegex(ValueError, "Missing"):
                            package.inspect(unchecked_archive(root, target))
                        missing.rmdir()
                        missing.write_bytes(original)
                with contextlib.redirect_stdout(io.StringIO()):
                    package.inspect(package.archive(root, target))

    def test_checksums_cover_all_archives_and_reject_missing_platform(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in set(package.RELEASE_FILE_NAMES) - {package.MACOS_DMG}:
                (root / name).write_bytes(name.encode())
            package.checksums(root)
            lines = (root / "SHA256SUMS").read_text().splitlines()
            self.assertEqual(len(lines), 7)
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
        for tag in ("v1\nINJECTED=value", "v1.2.3\nINJECTED=value", "v1.2.3\n", "v", "v1", "v1.2",
                    "vv1.2.3", "v1.2.3 ", "v1.2.3_4", "v1.2.x", "v\u0661.2.3"):
            with self.subTest(tag=tag), patch.dict(os.environ, GITHUB_REF="refs/tags/" + tag, GITHUB_SHA="a" * 40):
                with self.assertRaises(ValueError):
                    package.identity(root)

    def test_a_tag_ahead_of_the_cargo_version_gives_one_version_to_every_job(self):
        # v0.1.1 tagged on a commit whose Cargo version is still 0.1.0 must not
        # split the build: the engine, the checks and the installers all use 0.1.1.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "crates/game").mkdir(parents=True)
            (root / "crates/game/Cargo.toml").write_text('[package]\nversion = "0.1.0"\n')
            with build_environment(GITHUB_REF="refs/tags/v0.1.1", GITHUB_SHA="b" * 40):
                self.assertEqual(package.identity(root), f"OPENMT_VERSION=0.1.1\nOPENMT_COMMIT={'b' * 40}")
                # A job that never ran `identity` (installer, native packages).
                self.assertEqual(package.build_version(root), "0.1.1")
            # The build job after `identity` exported it; also a local build that sets it.
            with build_environment(OPENMT_VERSION="0.1.1"):
                self.assertEqual(package.build_version(root), "0.1.1")
            for ref in ("refs/heads/main", "refs/pull/7/merge", "refs/tags/nightly", ""):
                with self.subTest(ref=ref), build_environment(GITHUB_REF=ref, GITHUB_SHA="b" * 40):
                    self.assertEqual(package.build_version(root), "0.1.0")
                    self.assertEqual(package.identity(root), f"OPENMT_VERSION=0.1.0\nOPENMT_COMMIT={'b' * 40}")
            with build_environment(GITHUB_REF="refs/tags/v0.2.0-rc.1+build.5"):
                self.assertEqual(package.build_version(root), "0.2.0-rc.1+build.5")
                self.assertEqual(package.VERSION.fullmatch(package.build_version(root))[1], "0.2.0")
            for version in ("1.2", "1.2.3\nINJECTED=value", "latest", " 1.2.3"):
                with self.subTest(version=version), build_environment(OPENMT_VERSION=version):
                    with self.assertRaises(ValueError):
                        package.build_version(root)
            (root / "crates/game/Cargo.toml").write_text('[package]\nversion = "0.1"\n')
            with build_environment(), self.assertRaises(ValueError):
                package.build_version(root)

    def test_the_real_cargo_version_is_a_valid_build_version(self):
        root = Path(__file__).resolve().parents[1]
        with build_environment():
            version = package.build_version(root)
        self.assertRegex(version, r"\A[0-9]+\.[0-9]+\.[0-9]+")
        result = subprocess.run([sys.executable, str(Path(package.__file__).resolve()), "version"],
                                capture_output=True, text=True, cwd=root, check=True,
                                env={**{name: value for name, value in os.environ.items()
                                        if name != "OPENMT_VERSION"},
                                     "GITHUB_REF": "refs/tags/v0.1.1", "PYTHONDONTWRITEBYTECODE": "1"})
        self.assertEqual(result.stdout, "0.1.1\n")

    @unittest.skipUnless(os.name == "posix", "macOS signing uses a POSIX shell")
    def test_macos_signing_shell_syntax(self):
        for name in ("adhoc-sign-macos.sh", "sign-macos.sh", "cleanup-macos-signing.sh"):
            with self.subTest(script=name):
                subprocess.run(["bash", "-n", str(Path(__file__).with_name(name))], check=True)

    @unittest.skipUnless(os.name == "posix", "POSIX command stubs")
    def test_adhoc_signing_order_fallback_and_verification_failure(self):
        credentials = ("MACOS_CERT_P12_BASE64", "MACOS_CERT_PASSWORD",
                       "APPLE_API_KEY_P8_BASE64", "APPLE_API_KEY_ID",
                       "APPLE_API_ISSUER_ID", "APPLE_TEAM_ID")
        cases = [("adhoc-sign-macos.sh", None, 0), ("adhoc-sign-macos.sh", None, 7),
                 ("sign-macos.sh", None, 0), ("sign-macos.sh", None, 7)]
        cases += [("sign-macos.sh", missing, 0) for missing in credentials]
        for script, missing, verify_status in cases:
            with self.subTest(script=script, missing=missing, verify_status=verify_status), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                app = root / "App with spaces.app"
                (app / "Contents/MacOS").mkdir(parents=True)
                (app / "Contents/Info.plist").write_text("synthetic metadata")
                commands = root / "bin"
                commands.mkdir()
                stub = commands / "codesign"
                stub.write_text('#!/usr/bin/env bash\nset -euo pipefail\n'
                                'printf "%s\\n" "$*" >> "$SIGN_TRACE"\n'
                                'if [[ "$1" == --verify ]]; then exit "$VERIFY_STATUS"; fi\n')
                stub.chmod(0o755)
                trace = root / "trace"
                environment = {key: value for key, value in os.environ.items()
                               if not key.startswith(("MACOS_", "APPLE_"))}
                environment.update(PATH=f"{commands}:{os.environ['PATH']}",
                                   SIGN_TRACE=str(trace), VERIFY_STATUS=str(verify_status))
                if missing:
                    environment.update({name: "synthetic-test-value" for name in credentials if name != missing})
                result = subprocess.run(["bash", str(Path(__file__).with_name(script)), str(app)],
                                        env=environment, capture_output=True, text=True)
                self.assertEqual(result.returncode, verify_status, result.stderr)
                expected = [f"--force --sign - {app}/Contents/MacOS/ffmpeg",
                            f"--force --sign - {app}/Contents/MacOS/openmt2001",
                            f"--force --sign - {app}",
                            f"--verify --deep --strict --verbose=2 {app}"]
                if not verify_status:
                    expected.append(f"-dv --verbose=2 {app}")
                self.assertEqual(trace.read_text().splitlines(), expected)
                if script == "sign-macos.sh":
                    self.assertIn("credentials incomplete", result.stdout)
                self.assertNotIn("synthetic-test-value", result.stdout + result.stderr)

if __name__ == "__main__":
    unittest.main()
