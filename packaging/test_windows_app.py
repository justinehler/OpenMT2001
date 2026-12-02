"""Check the redistributable icon and manifest using invented container parsing."""

from pathlib import Path
import struct
import unittest
import xml.etree.ElementTree as ET

from macos_app import png
from windows_app import icon


class WindowsAppTests(unittest.TestCase):
    def test_icon_entries_match_the_macos_engine_artwork(self):
        data = icon()
        self.assertEqual(data, Path(__file__).with_name("windows").joinpath("OpenMT2001.ico").read_bytes())
        self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, 4))
        for index, size in enumerate((16, 32, 48, 256)):
            width, height, colors, reserved, planes, bits, length, offset = struct.unpack_from(
                "<BBBBHHII", data, 6 + 16 * index)
            self.assertEqual((width, height, colors, reserved, planes, bits),
                             (size % 256, size % 256, 0, 0, 1, 32))
            self.assertEqual(data[offset:offset + length], png(size))

    def test_manifest_declares_windows_launch_settings(self):
        manifest = ET.parse(Path(__file__).with_name("windows") / "OpenMT2001.manifest")
        values = {element.tag.split("}")[-1]: element for element in manifest.iter()}
        self.assertEqual(values["requestedExecutionLevel"].attrib, {"level": "asInvoker", "uiAccess": "false"})
        self.assertEqual(values["supportedOS"].attrib["Id"], "{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}")
        for name, value in (("longPathAware", "true"), ("activeCodePage", "UTF-8"),
                            ("dpiAwareness", "PerMonitorV2")):
            self.assertEqual(values[name].text, value)
