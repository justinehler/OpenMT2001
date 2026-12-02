"""Synthetic AppImage contracts; no upstream tools or game files required."""

import contextlib
import importlib.util
import io
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import package
import test_package

spec = importlib.util.spec_from_file_location("build_appimage", Path(__file__).with_name("build-appimage.py"))
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


def invented_appimage():
    data = bytearray(1024 * 1024)
    data[:7] = b"\x7fELF\x02\x01\x01"
    data[8:11] = b"AI\x02"
    struct.pack_into("<HHI", data, 16, 2, 62, 1)
    struct.pack_into("<H", data, 52, 64)
    data[4096:4100] = b"hsqs"
    struct.pack_into("<III", data, 4100, 2, 0, 131072)
    struct.pack_into("<HH", data, 4116, 6, 17)
    struct.pack_into("<HH", data, 4124, 4, 0)
    struct.pack_into("<Q", data, 4136, 1024)
    return data


@unittest.skipUnless(os.name == "posix", "AppImages require Unix executable permissions")
class AppImageTests(unittest.TestCase):
    def inspect(self, data, mode=0o755):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / builder.OUTPUT_NAME
            path.write_bytes(data)
            path.chmod(mode)
            with contextlib.redirect_stdout(io.StringIO()):
                return package.inspect_appimage(path)

    def test_valid_type2_image(self):
        self.assertEqual(self.inspect(invented_appimage()), 4096)

    def test_inspection_subcommand(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / builder.OUTPUT_NAME
            path.write_bytes(invented_appimage())
            path.chmod(0o755)
            result = subprocess.run([os.sys.executable, str(Path(package.__file__)),
                                     "inspect-appimage", str(path)],
                                    text=True, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("SquashFS at 4096", result.stdout)

    def test_requires_executable(self):
        with self.assertRaisesRegex(ValueError, "executable"):
            self.inspect(invented_appimage(), 0o644)

    def test_size_bounds(self):
        with self.assertRaisesRegex(ValueError, "size"):
            self.inspect(invented_appimage()[:8192])
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "oversized.AppImage"
            with path.open("wb") as output:
                output.truncate(2 * 1024**3 + 1)
            path.chmod(0o755)
            with self.assertRaisesRegex(ValueError, "size"):
                package.inspect_appimage(path)

    def test_requires_elf_x86_64_and_type2_marker(self):
        for offset, replacement in ((0, b"nope"), (4, b"\x01"), (8, b"AI\x01"), (18, b"\xb7\x00"), (52, b"\x00\x00")):
            with self.subTest(offset=offset):
                data = invented_appimage()
                data[offset:offset + len(replacement)] = replacement
                with self.assertRaisesRegex(ValueError, "ELF"):
                    self.inspect(data)

    def test_missing_or_invalid_squashfs(self):
        for offset, value in ((4096, b"none"), (4124, b"\x03\x00"), (4136, struct.pack("<Q", 2**32)), (4108, b"\x01\x00\x00\x00")):
            with self.subTest(offset=offset):
                data = invented_appimage()
                data[offset:offset + len(value)] = value
                with self.assertRaisesRegex(ValueError, "SquashFS"):
                    self.inspect(data)

    def test_squashfs_inside_elf_section_is_not_payload(self):
        data = invented_appimage()
        struct.pack_into("<Q", data, 40, 128)
        struct.pack_into("<HH", data, 58, 64, 1)
        struct.pack_into("<I", data, 132, 1)
        struct.pack_into("<QQ", data, 152, 4096, 8192)
        with self.assertRaisesRegex(ValueError, "SquashFS"):
            self.inspect(data)

    def test_invalid_elf_table(self):
        data = invented_appimage()
        struct.pack_into("<Q", data, 32, len(data) - 1)
        struct.pack_into("<HH", data, 54, 56, 1)
        with self.assertRaisesRegex(ValueError, "table"):
            self.inspect(data)

    def test_rejects_symlink(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "image"
            path.symlink_to("missing")
            with self.assertRaisesRegex(ValueError, "regular"):
                package.inspect_appimage(path)

    def test_pinned_tools_fail_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "tool"
            path.write_bytes(b"invented tool")
            with self.assertRaisesRegex(ValueError, "SHA256 mismatch"):
                builder.verify(path, builder.APPIMAGETOOL_SHA256)

    def test_appdir_layout_notices_metadata_and_launcher(self):
        with tempfile.TemporaryDirectory(prefix="AppImage with spaces ") as directory:
            root = Path(directory)
            test_package.PackagingTests().fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "linux-x86_64")
            appdir = root / "OpenMT2001.AppDir"
            builder.build_appdir(staged, appdir, "0.1.0-test")
            self.assertEqual((appdir / "usr/bin/ffmpeg").read_bytes(), (staged / "ffmpeg").read_bytes())
            documents = appdir / "usr/share/doc/openmt2001"
            for name in ("START HERE.txt", "COMMIT", "LICENSE", "third_party/lua4/COPYRIGHT", "licenses/ffmpeg/ffmpeg-8.0.3.tar.xz"):
                self.assertEqual((documents / name).read_bytes(), (staged / name).read_bytes())
            desktop = (appdir / "OpenMT2001.desktop").read_text()
            self.assertIn("Exec=openmt2001\n", desktop)
            self.assertIn("StartupWMClass=openmt2001\n", desktop)
            self.assertIn("X-AppImage-Version=0.1.0-test\n", desktop)
            self.assertEqual(desktop, (appdir / "usr/share/applications/OpenMT2001.desktop").read_text())
            self.assertTrue((appdir / "usr/share/icons/hicolor/256x256/apps/openmt2001.png").is_file())
            # The launcher works from an unrelated cwd and preserves arguments
            # and explicit decoder overrides, even when paths contain spaces.
            game = appdir / "usr/bin/openmt2001"
            game.write_text('#!/bin/sh\nprintf "%s\\n" "$OPENMT2001_FFMPEG" "$@"\n')
            env = {k: v for k, v in os.environ.items() if k != "OPENMT2001_FFMPEG"}
            output = subprocess.check_output([str(appdir / "AppRun"), "--version", "a b"], cwd="/", env=env, text=True)
            self.assertEqual(output.splitlines(), [str(appdir / "usr/bin/ffmpeg"), "--version", "a b"])
            output = subprocess.check_output([str(appdir / "AppRun")], env={**env, "OPENMT2001_FFMPEG": "/custom decoder"}, text=True)
            self.assertEqual(output.strip(), "/custom decoder")
            self.assertFalse(any(path.suffix == ".so" for path in appdir.rglob("*")))

    def test_unexpected_staged_library_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            test_package.PackagingTests().fixture(root)
            with patch.dict(os.environ, OPENMT_COMMIT="a" * 40):
                staged = package.stage(root, "linux-x86_64")
            (staged / "libgtk.so").write_bytes(b"invented")
            with self.assertRaisesRegex(ValueError, "Unexpected"):
                builder.build_appdir(staged, root / "AppDir", "0.1.0")


if __name__ == "__main__":
    unittest.main()
