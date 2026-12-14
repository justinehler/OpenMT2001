"""Invented installer containers and the Windows installer safety contract."""

import contextlib
import io
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

import package


def invented_installer(x64=False):
    data = bytearray(1024 * 1024)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3c, 0x80)
    data[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<H", data, 0x84, 0x8664 if x64 else 0x14c)
    struct.pack_into("<H", data, 0x94, 240 if x64 else 224)
    struct.pack_into("<H", data, 0x98, 0x20b if x64 else 0x10b)
    struct.pack_into("<H", data, 0x98 + 68, 2)
    signature = b"Inno Setup Setup Data (6.7.1)"
    data[512:512 + len(signature)] = signature
    return data


class WindowsInstallerTests(unittest.TestCase):
    def inspect(self, data):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "setup.exe"
            path.write_bytes(data)
            with contextlib.redirect_stdout(io.StringIO()) as output:
                package.inspect_installer(path)
            return output.getvalue()

    def test_accepts_gui_pe32_and_pe32_plus_loaders(self):
        for x64 in (False, True):
            with self.subTest(x64=x64):
                self.assertIn("Inno Setup 6, Windows GUI, 1048576 bytes", self.inspect(invented_installer(x64)))

    def test_rejects_missing_dos_or_pe_signature(self):
        for offset in (0, 0x80):
            with self.subTest(offset=offset):
                data = invented_installer()
                data[offset:offset + 2] = b"xx"
                with self.assertRaisesRegex(ValueError, "signature"):
                    self.inspect(data)

    def test_rejects_pe_pointer_outside_file_or_inside_dos_header(self):
        for offset in (0, 32, 1024 * 1024 - 20, 0xffffffff):
            with self.subTest(offset=offset):
                data = invented_installer()
                struct.pack_into("<I", data, 0x3c, offset)
                with self.assertRaisesRegex(ValueError, "PE header outside"):
                    self.inspect(data)

    def test_rejects_short_or_truncated_optional_header(self):
        for optional_size in (0, 69):
            with self.subTest(optional_size=optional_size):
                data = invented_installer()
                struct.pack_into("<H", data, 0x94, optional_size)
                with self.assertRaisesRegex(ValueError, "optional header outside"):
                    self.inspect(data)
        data = invented_installer()
        offset = len(data) - 30
        data[offset:offset + 24] = data[0x80:0x98]
        struct.pack_into("<I", data, 0x3c, offset)
        with self.assertRaisesRegex(ValueError, "optional header outside"):
            self.inspect(data)

    def test_rejects_console_subsystem(self):
        data = invented_installer()
        struct.pack_into("<H", data, 0x98 + 68, 3)
        with self.assertRaisesRegex(ValueError, "Windows GUI"):
            self.inspect(data)

    def test_rejects_wrong_loader_architecture_or_header_magic(self):
        for offset, value in ((0x84, 0xaa64), (0x98, 0x20b), (0x98, 0)):
            with self.subTest(offset=offset, value=value):
                data = invented_installer()
                struct.pack_into("<H", data, offset, value)
                with self.assertRaisesRegex(ValueError, "PE loader"):
                    self.inspect(data)

    def test_rejects_missing_or_other_major_inno_signature(self):
        for replacement in (b"Other Setup Setup Data (", b"Inno Setup Setup Data (7."):
            with self.subTest(replacement=replacement):
                data = invented_installer()
                data[512:512 + 24] = replacement
                with self.assertRaisesRegex(ValueError, "Inno Setup 6 signature"):
                    self.inspect(data)

    def test_finds_signature_across_read_boundary(self):
        data = invented_installer()
        data[512:550] = b"\0" * 38
        data += b"\0" * 512
        signature = b"Inno Setup Setup Data (6.7.1)"
        offset = 1024 * 1024 - 10
        data[offset:offset + len(signature)] = signature
        self.assertIn("Inno Setup 6", self.inspect(data))

    def test_rejects_unreasonable_sizes_before_reading(self):
        for size in (0, 64, 1024 * 1024 - 1, 1024 * 1024 * 1024 + 1):
            with self.subTest(size=size), tempfile.TemporaryDirectory() as temporary:
                path = Path(temporary) / "setup.exe"
                with path.open("wb") as source:
                    source.truncate(size)
                with self.assertRaisesRegex(ValueError, "size outside"):
                    package.inspect_installer(path)

    def test_inspection_has_a_separate_command(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "setup.exe"
            path.write_bytes(invented_installer())
            result = subprocess.run([sys.executable, str(Path(package.__file__).resolve()),
                                     "inspect-installer", str(path)], capture_output=True, text=True,
                                    env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}, check=True)
            self.assertIn("Inno Setup 6", result.stdout)

    def test_script_declares_install_shortcuts_and_version_contract(self):
        script = Path(__file__).with_name("windows").joinpath("OpenMT2001.iss").read_text(encoding="utf-8")
        for directive in ("PrivilegesRequired=lowest", "PrivilegesRequiredOverridesAllowed=dialog",
                          "DefaultDirName={code:DefaultInstallDir}", "AppVersion={#AppVersion}",
                          "VersionInfoTextVersion={#AppVersion} (commit {#AppCommit})",
                          "VersionInfoProductTextVersion={#AppVersion} (commit {#AppCommit})",
                          # Binary version resources take numbers only; a tag's suffix stays in the text.
                          "VersionInfoVersion={#AppNumericVersion}",
                          "VersionInfoProductVersion={#AppNumericVersion}",
                          "SetupIconFile=OpenMT2001.ico", "UninstallDisplayIcon={app}\\OpenMT2001.ico",
                          "CloseApplications=yes", "OutputBaseFilename=openmt2001-windows-x86_64-setup"):
            self.assertIn(directive, script)
        self.assertNotIn("LicenseFile=", script)
        self.assertIn("ExpandConstant('{localappdata}\\Programs\\OpenMT2001')", script)
        self.assertIn("if IsAdminInstallMode then", script)
        self.assertNotIn("\nSignTool=", script)
        self.assertIn('Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked', script)
        self.assertIn('Name: "{group}\\OpenMT2001";', script)
        self.assertIn('Name: "{group}\\Start guide"; Filename: "{app}\\START HERE.txt"', script)
        self.assertIn('Name: "{group}\\Uninstall OpenMT2001";', script)
        self.assertIn("Flags: nowait postinstall skipifsilent", script)

    def test_data_deletion_requires_default_off_interactive_checkbox(self):
        script = Path(__file__).with_name("windows").joinpath("OpenMT2001.iss").read_text(encoding="utf-8")
        # Inno evaluates an [UninstallDelete] Check at install time, so the opt-in must not use one.
        self.assertNotIn("[UninstallDelete]", script)
        self.assertNotIn("[InstallDelete]", script)
        self.assertEqual(script.count("DelTree("), 1)
        self.assertIn("DelTree(Folder, True, True, True);", script)
        self.assertIn("(CurUninstallStep = usPostUninstall) and ShouldRemoveUserData", script)
        self.assertIn("RemoveUserDataFolder(ExpandConstant('{userappdata}\\OpenMT2001'));", script)
        self.assertIn("RemoveUserDataFolder(ExpandConstant('{localappdata}\\OpenMT2001'));", script)
        self.assertEqual(script.count("RemoveUserDataFolder("), 3)
        self.assertIn("Length(Folder) > Length('\\OpenMT2001')", script)
        self.assertIn("Result := RemoveUserData and not UninstallSilent;", script)
        self.assertIn("RemoveUserData := False;", script)
        self.assertIn("if UninstallSilent then\n    Exit;", script)
        self.assertIn("DeleteData.Checked := False;", script)
        self.assertIn("RemoveUserData := DeleteData.Checked;", script)
        self.assertIn("Also delete my saves, configuration and imported game data", script)
        self.assertIn("Original files and imports in other folders are always left alone.", script)
