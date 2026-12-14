"""Synthetic native package contracts; no original game data or root required."""

import contextlib
import importlib.util
import io
import os
from pathlib import Path
import re
import shutil
import stat
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import linux_packages as native
import package
from test_linux_versions import invented_elf
from test_package import build_environment


spec = importlib.util.spec_from_file_location("build_linux_packages", Path(__file__).with_name("build-linux-packages.py"))
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


def invented_entries():
    entries = []
    for name in sorted(native.installed_files()):
        if name == "usr/bin/openmt2001":
            mode, link = stat.S_IFLNK | 0o777, native.BIN_LINK
        else:
            executable = name in {"usr/lib/openmt2001/openmt2001", "usr/lib/openmt2001/ffmpeg"}
            mode, link = stat.S_IFREG | (0o755 if executable else 0o644), ""
        entries.append((name, mode, "root", "root", link))
    return entries


def invented_deb_data(entries):
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w") as archive:
        for name, mode, user, group, link in entries:
            entry = tarfile.TarInfo("./" + name)
            entry.mode = stat.S_IMODE(mode)
            entry.uid = entry.gid = 0
            entry.uname, entry.gname = user, group
            if stat.S_ISLNK(mode):
                entry.type, entry.linkname = tarfile.SYMTYPE, link
                archive.addfile(entry)
            else:
                data = native.DESKTOP.encode() if name.endswith(".desktop") else b"invented"
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
    return output.getvalue()


class LinuxPackagesTests(unittest.TestCase):
    def fixture(self, root):
        staged = root / "stage/openmt2001-linux-x86_64"
        staged.mkdir(parents=True)
        for name in native.staged_files():
            path = staged / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(invented_elf() if name in {"openmt2001", "ffmpeg"} else b"invented\n")
        (root / "crates/game").mkdir(parents=True)
        (root / "crates/game/Cargo.toml").write_text('[package]\nversion = "1.2.3-rc.1+build.2"\n')
        return staged

    def test_identity_uses_cargo_release_and_source_epoch(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.fixture(root)
            with build_environment(SOURCE_DATE_EPOCH="1234567890"):
                self.assertEqual(builder.build_identity(root, "2"), ("1.2.3~rc.1+build.2", "2", 1234567890))
                for release in ("0", "-1", "1\nInjected: yes", "1.alpha"):
                    with self.subTest(release=release), self.assertRaises(ValueError):
                        builder.build_identity(root, release)
            with build_environment(SOURCE_DATE_EPOCH=""), patch.object(builder.subprocess, "check_output", return_value="123\n"):
                self.assertEqual(builder.build_identity(root, "1")[2], 123)

    def test_native_packages_carry_the_tag_version_the_engine_reports(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.fixture(root)
            (root / "crates/game/Cargo.toml").write_text('[package]\nversion = "0.1.0"\n')
            for environment, expected in (({}, "0.1.0"), ({"GITHUB_REF": "refs/tags/v0.1.1"}, "0.1.1"),
                                          ({"OPENMT_VERSION": "0.1.1"}, "0.1.1"),
                                          ({"GITHUB_REF": "refs/tags/v0.2.0-rc.1"}, "0.2.0~rc.1")):
                with self.subTest(environment=environment), build_environment(SOURCE_DATE_EPOCH="1", **environment):
                    self.assertEqual(builder.build_identity(root, "1"), (expected, "1", 1))
            with build_environment(SOURCE_DATE_EPOCH="1", GITHUB_REF="refs/tags/v0.1"), self.assertRaises(ValueError):
                builder.build_identity(root, "1")

    @unittest.skipUnless(os.name == "posix", "symlink mtimes need a POSIX file system")
    def test_payload_preserves_licenses_and_uses_direct_launcher(self):
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stdout(io.StringIO()):
            root = Path(temporary)
            staged = self.fixture(root)
            payload = root / "payload"
            builder.populate(staged, payload)
            builder.normalize(payload, 1234567890)
            entries = []
            for path in payload.rglob("*"):
                name = path.relative_to(payload).as_posix()
                entries.append((name, path.lstat().st_mode, "root", "root", os.readlink(path) if path.is_symlink() else ""))
            self.assertEqual(native.validate_entries(entries), native.installed_files())
            self.assertEqual((payload / "usr/share/applications/openmt2001.desktop").read_text(), native.DESKTOP)
            self.assertEqual((payload / "usr/bin/openmt2001").readlink().as_posix(), native.BIN_LINK)
            builder.normalize(payload, 1234567890)
            self.assertTrue(all(int(path.lstat().st_mtime) == 1234567890 for path in payload.rglob("*")))
            self.assertFalse(any(name.startswith(("home/", "root/", "etc/")) for name in native.installed_files()))

    def test_staging_rejects_extras_symlinks_and_newer_glibc(self):
        for fault in ("extra", "symlink", "glibc"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                staged = self.fixture(root)
                if fault == "extra":
                    (staged / "secret.txt").write_text("invented unrelated data")
                elif fault == "symlink":
                    (staged / "README.md").unlink()
                    (staged / "README.md").symlink_to("LICENSE")
                else:
                    (staged / "openmt2001").write_bytes(invented_elf((("libc.so.6", ("GLIBC_2.39",)),)))
                with self.assertRaises(ValueError):
                    builder.populate(staged, root / "payload")

    def test_file_validation_rejects_missing_duplicate_extra_owner_and_bad_link(self):
        original = invented_entries()
        cases = [original[:-1], original + [original[0]],
                 original + [("home/player/data", stat.S_IFREG | 0o644, "root", "root", "")]]
        for field, value in ((1, stat.S_IFREG | 0o4755), (2, "player"), (4, "/bin/sh")):
            entries = original.copy()
            index = next(i for i, entry in enumerate(entries) if entry[0] == "usr/bin/openmt2001")
            changed = list(entries[index]); changed[field] = value; entries[index] = tuple(changed)
            cases.append(entries)
        for entries in cases:
            with self.subTest(entries=entries[-1]), self.assertRaises(ValueError):
                native.validate_entries(entries)

    def test_inspect_deb_checks_native_metadata_and_payload(self):
        fields = ("Package: openmt2001\nArchitecture: amd64\nDepends: " + native.DEB_DEPENDS
                  + "\nRecommends: " + native.DEB_RECOMMENDS + "\n")
        with patch.object(native.subprocess, "check_output", side_effect=[fields, invented_deb_data(invented_entries())]), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(package.inspect_deb(Path("synthetic.deb")), native.installed_files())
        with patch.object(native.subprocess, "check_output", return_value=fields.replace("amd64", "arm64")):
            with self.assertRaises(ValueError):
                package.inspect_deb(Path("synthetic.deb"))
        with patch.object(native.subprocess, "check_output", side_effect=[fields, invented_deb_data(invented_entries()[:-1])]):
            with self.assertRaises(ValueError):
                package.inspect_deb(Path("synthetic.deb"))

    def test_inspect_rpm_checks_native_metadata_and_dependencies(self):
        entries = invented_entries()
        query = "openmt2001\nx86_64\n" + "".join(
            f"/{name}\t{mode}\t{user}\t{group}\t{link}\n" for name, mode, user, group, link in entries)
        requires = ("libasound.so.2()(64bit)\nlibxkbcommon.so.0()(64bit)\nlibgcc_s.so.1()(64bit)\n"
                    "glibc >= 2.35\nrpmlib(PayloadFilesHavePrefix) <= 4.0-1\n")
        with patch.object(native.subprocess, "check_output", side_effect=[query, requires]), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(package.inspect_rpm(Path("synthetic.rpm")), native.installed_files())
        for output in (query.replace("x86_64", "aarch64"), query + "malformed\n"):
            with patch.object(native.subprocess, "check_output", return_value=output), self.assertRaises(ValueError):
                package.inspect_rpm(Path("synthetic.rpm"))
        for faulty in ("libasound.so.2()(64bit)\n", "alsa-lib\nlibxkbcommon\nlibgcc\nglibc >= 2.35\n",
                       requires + "alsa-lib\n"):
            with self.subTest(requires=faulty), patch.object(native.subprocess, "check_output", side_effect=[query, faulty]), self.assertRaises(ValueError):
                package.inspect_rpm(Path("synthetic.rpm"))

    def test_rpm_names_libraries_by_soname_so_fedora_and_opensuse_both_resolve_them(self):
        # Fedora's alsa-lib/libgcc/libxkbcommon are libasound2/libgcc_s1/libxkbcommon0 on openSUSE.
        soname = re.compile(r"lib[A-Za-z0-9_+-]+\.so\.\d+\(\)\(64bit\)")
        requires = native.rpm_capabilities(native.RPM_REQUIRES)
        self.assertEqual(requires, {"glibc >= 2.35", "libgcc_s.so.1()(64bit)", "libasound.so.2()(64bit)",
                                    "libxkbcommon.so.0()(64bit)"})
        for capability in requires - {"glibc >= 2.35"}:
            self.assertRegex(capability, soname)
        recommends = native.rpm_capabilities(native.RPM_RECOMMENDS)
        for capability in recommends - {"zenity", "mesa-vulkan-drivers"}:
            self.assertRegex(capability, soname)
        self.assertFalse((requires | recommends) & native.FEDORA_ONLY_NAMES)

    def test_copyright_files_name_the_font_licence_that_is_installed(self):
        installed = "usr/share/doc/openmt2001/licenses/NotoSans-OFL.txt"
        self.assertIn(installed, native.installed_files())
        self.assertIn("\nLicense: OFL-1.1\n See /" + installed + ".\n", builder.COPYRIGHT)
        self.assertIn("Files: src/player_config/native/onboarding/fonts/*\n", builder.COPYRIGHT)
        self.assertIn("licenses/NotoSans-OFL.txt", builder.RPM_COPYRIGHT)
        # Every Debian stanza after the header names its files, copyright and licence.
        for stanza in builder.COPYRIGHT.strip().split("\n\n")[1:]:
            for field in ("Files: ", "Copyright: ", "License: "):
                self.assertEqual(stanza.count("\n" + field) + stanza.startswith(field), 1, stanza)

    def test_maintainer_hooks_only_refresh_system_caches(self):
        self.assertIn("command -v update-desktop-database", native.CACHE_UPDATE)
        self.assertIn("command -v gtk-update-icon-cache", native.CACHE_UPDATE)
        self.assertNotIn("HOME", native.CACHE_UPDATE)
        self.assertNotIn("rm ", native.CACHE_UPDATE)


if __name__ == "__main__":
    unittest.main()
