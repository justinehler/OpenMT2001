"""Synthetic Mach-O and app fixtures; no Apple tooling or game data needed."""
import os
from pathlib import Path
import plistlib
import struct
import subprocess
import tempfile
import unittest
import zlib

import macos_app


def macho(version, legacy=False):
    value = version[0] << 16 | version[1] << 8 | version[2]
    command = (struct.pack("<IIII", 0x24, 16, value, 0) if legacy
               else struct.pack("<IIIIII", 0x32, 24, 1, value, 0, 0))
    return struct.pack("<IIIIIIII", 0xfeedfacf, 0x100000c, 0, 2, 1, len(command), 0, 0) + command


class MacAppTests(unittest.TestCase):
    # Windows resolves "bash" to the WSL launcher; the hook only runs on macOS.
    @unittest.skipUnless(os.name == "posix", "macOS packaging hook uses a POSIX shell")
    def test_script_completes_layout_with_spaces_without_touching_staged_resources(self):
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "with spaces/OpenMT2001.app"
            binaries = app / "Contents/MacOS"
            binaries.mkdir(parents=True)
            engine = binaries / "openmt2001"
            engine.write_bytes(macho((11, 0, 0)))
            (binaries / "ffmpeg").write_bytes(macho((12, 3, 1), legacy=True))
            resources = app / "Contents/Resources"
            (resources / "licenses").mkdir(parents=True)
            for name in ("README.md", "LICENSE", "licenses/decoder.txt"):
                (resources / name).write_bytes(b"staged, unchanged\n")
            subprocess.run(["bash", str(Path(__file__).with_name("macos-app.sh")),
                            str(app), "1.2.3-alpha.1", "a" * 40], check=True)
            info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
            self.assertEqual(info["CFBundleExecutable"], engine.name)
            self.assertEqual(info["CFBundleDisplayName"], "OpenMT2001")
            self.assertEqual(info["CFBundleIdentifier"], "com.openmt2001.OpenMT2001")
            self.assertEqual(info["CFBundleShortVersionString"], "1.2.3")
            self.assertEqual(info["OpenMT2001Version"], "1.2.3-alpha.1")
            self.assertEqual(info["OpenMT2001Commit"], "a" * 40)
            self.assertRegex(info["CFBundleVersion"], r"^[1-9][0-9]{0,3}\.[0-9]{1,2}\.[0-9]{1,2}$")
            self.assertEqual(info["LSApplicationCategoryType"], "public.app-category.strategy-games")
            self.assertEqual(info["LSMinimumSystemVersion"], "12.3.1")
            self.assertTrue(info["NSHighResolutionCapable"])
            self.assertIn("MIT License", info["NSHumanReadableCopyright"])
            self.assertIn("multiplayer", info["NSLocalNetworkUsageDescription"])
            self.assertNotIn("NSMicrophoneUsageDescription", info)
            self.assertNotIn("NSBonjourServices", info)
            self.assertEqual((resources / "COMMIT").read_text(), "a" * 40 + "\n")
            self.assertEqual(engine.read_bytes(), macho((11, 0, 0)))
            self.assertTrue(engine.stat().st_mode & 0o111)
            for name in ("README.md", "LICENSE", "licenses/decoder.txt"):
                self.assertEqual((resources / name).read_bytes(), b"staged, unchanged\n")

    def test_icon_contains_valid_png_images_at_every_size(self):
        data = macos_app.icon()
        self.assertEqual(data[:4], b"icns")
        self.assertEqual(struct.unpack_from(">I", data, 4)[0], len(data))
        offset, sizes = 8, []
        while offset < len(data):
            length = struct.unpack_from(">I", data, offset + 4)[0]
            png = data[offset + 8:offset + length]
            self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
            width, height = struct.unpack_from(">II", png, 16)
            self.assertEqual(width, height)
            sizes.append(width)
            position, compressed = 8, bytearray()
            while position < len(png):
                size = struct.unpack_from(">I", png, position)[0]
                chunk = png[position + 4:position + 8 + size]
                self.assertEqual(zlib.crc32(chunk), struct.unpack_from(">I", png, position + 8 + size)[0])
                if chunk[:4] == b"IDAT":
                    compressed.extend(chunk[4:])
                position += 12 + size
            self.assertEqual(len(zlib.decompress(compressed)), height * (1 + width * 4))
            offset += length
        self.assertEqual(sizes, [16, 32, 64, 128, 256, 512, 1024])

    def test_rejects_bad_identity_and_missing_or_invalid_executables(self):
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "OpenMT2001.app"
            for version, commit in (("1.2.3\nInjected", "a" * 40), ("1.2.3", "oops")):
                with self.assertRaises(ValueError):
                    macos_app.complete(app, version, commit)
            binary = app / "Contents/MacOS/openmt2001"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"not a Mach-O")
            with self.assertRaises(ValueError):
                macos_app.complete(app, "1.2.3", "a" * 40)
            binary.write_bytes(macho((11, 0, 0))[:-1])
            with self.assertRaises(ValueError):
                macos_app.minimum_os(binary)


if __name__ == "__main__":
    unittest.main()
