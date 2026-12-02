"""Invented archive, CLI and filesystem fixtures; never game files."""

import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import smoke


COMMIT = "a1" * 20


def completed(code=0, stdout="", stderr=""):
    return subprocess.CompletedProcess([], code, stdout, stderr)


class SmokeTests(unittest.TestCase):
    def test_version_requires_success_engine_name_and_full_commit(self):
        smoke.assert_version(completed(stdout=f"OpenMT2001 0.1.0 (commit {COMMIT})\n"), COMMIT)
        for result, commit in (
            (completed(1, f"OpenMT2001 {COMMIT}"), COMMIT),
            (completed(stdout=f"other-engine {COMMIT}"), COMMIT),
            (completed(stdout=f"OpenMT2001 {COMMIT[:7]}"), COMMIT),
            (completed(stdout=f"OpenMT2001 {COMMIT}a"), COMMIT),
            (completed(stdout=f"OpenMT2001 {COMMIT}"), ""),
        ):
            with self.subTest(result=result, commit=commit), self.assertRaises(ValueError):
                smoke.assert_version(result, commit)

    def test_help_requires_zero_exit_and_output(self):
        smoke.assert_help(completed(stdout="usage: invented"))
        smoke.assert_help(completed(stderr="usage: invented"))
        for result in (completed(), completed(2, stderr="usage: invented")):
            with self.assertRaises(ValueError):
                smoke.assert_help(result)

    def test_no_game_accepts_error_object_or_json_line(self):
        for output in ('{"status":"error","message":"invented missing input"}',
                       'diagnostic\n{"status":"error","message":"invented missing input"}\n',
                       '{\n "status": "error",\n "message": "invented"\n}'):
            smoke.assert_no_game(completed(1, output))

    def test_headless_help_must_describe_the_subcommand(self):
        smoke.assert_headless_help(completed(stderr="usage: game headless --scenario TOKEN"))
        with self.assertRaises(ValueError):
            smoke.assert_headless_help(completed(stdout="generic engine help"))

    def test_no_game_rejects_success_crash_and_malformed_error(self):
        for result in (
            completed(0, '{"status":"error","message":"invented"}'),
            completed(-11, '{"status":"error","message":"invented"}'),
            completed(1, "not JSON"), completed(1, '[]'),
            completed(1, '{"status":"ok","message":"invented"}'),
            completed(1, '{"status":"error","message":"  "}'),
            completed(1, '{"status":"error","message":123}'),
            completed(1, stderr='{"status":"error","message":"invented"}'),
        ):
            with self.subTest(result=result), self.assertRaises(ValueError):
                smoke.assert_no_game(result)

    def test_loader_checks_missing_libraries_and_symbol_versions(self):
        smoke.assert_dependencies(completed(stdout="libinvented.so => /usr/lib/libinvented.so (0x1234)\n"))
        smoke.assert_dependencies(completed(stdout="liboptional.so => not found\n"), {"liboptional.so"})
        for result in (
            completed(stdout="librequired.so => not found\n"),
            completed(stdout="liboptional.so => not found\nlibrequired.so => not found\n"),
            completed(stderr="binary: /lib/libc.so.6: version `GLIBC_9.99' not found (required by binary)"),
            completed(1, "statically linked"), completed(),
        ):
            with self.subTest(result=result), self.assertRaises(ValueError):
                smoke.assert_dependencies(result, {"liboptional.so"})

    def test_listing_catches_add_remove_overwrite_and_empty_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            file = root / "existing"
            file.write_text("aaaa")
            before = smoke.snapshot(root)
            previous = file.stat()
            file.write_text("bbbb")
            os.utime(file, ns=(previous.st_atime_ns, previous.st_mtime_ns))
            (root / "empty").mkdir()
            self.assertEqual(smoke.listing_diff(before, smoke.snapshot(root)), ["empty", "existing"])
            file.unlink()
            self.assertEqual(smoke.listing_diff(before, smoke.snapshot(root)), ["empty", "existing"])

    def test_listing_excludes_only_designated_user_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            home = root / "home"
            home.mkdir()
            before = smoke.snapshot(root, (home,))
            (home / "allowed").write_text("invented state")
            (root / "home-other").mkdir()
            self.assertEqual(smoke.listing_diff(before, smoke.snapshot(root, (home,))), ["home-other"])

    def test_fresh_environment_redirects_user_and_temporary_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            with patch.dict(os.environ, {"OPENMT2001_FIXTURES": "/invented", "DISPLAY": ":99"}):
                env = smoke.fresh_environment(home)
            for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME",
                        "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR",
                        "TMPDIR", "TMP", "TEMP"):
                path = Path(env[key])
                self.assertTrue(path == home or home in path.parents, key)
                self.assertTrue(path.is_dir(), key)
            self.assertNotIn("OPENMT2001_FIXTURES", env)
            self.assertNotIn("DISPLAY", env)

    def test_extracts_each_platform_layout_and_preserves_tar_executable(self):
        for target in smoke.TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                base = "OpenMT2001.app" if target.startswith("macos-") else "openmt2001-" + target
                name = base + "/" + ("Contents/MacOS/openmt2001" if target.startswith("macos-")
                                     else "openmt2001.exe" if target.startswith("windows-") else "openmt2001")
                archive = root / "invented-archive"
                if target.startswith("windows-"):
                    with zipfile.ZipFile(archive, "w") as bundle:
                        bundle.writestr(name, "invented executable")
                else:
                    with tarfile.open(archive, "w:gz") as bundle:
                        member = tarfile.TarInfo(name)
                        member.size = 4
                        member.mode = 0o755
                        bundle.addfile(member, io.BytesIO(b"stub"))
                extracted = root / "extracted"
                extracted.mkdir()
                self.assertEqual(smoke.extract_archive(archive, extracted, target), extracted / base)
                self.assertTrue((extracted / name).is_file())
                if os.name == "posix" and not target.startswith("windows-"):
                    self.assertEqual((extracted / name).stat().st_mode & 0o777, 0o755)

    def test_rejects_unsafe_archive_paths(self):
        for name in ("../outside", "/absolute", "base/../../outside", "base\\..\\outside", "C:/outside"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                smoke.member_path(name)

    def test_rejects_archive_links_duplicates_and_wrong_root_before_extraction(self):
        base = "openmt2001-linux-x86_64"
        for names, link in (([base + "/link"], True),
                            ([base + "/same"] * 2, False), (["wrong/file"], False)):
            with self.subTest(names=names, link=link), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                archive = root / "invented.tar.gz"
                with tarfile.open(archive, "w:gz") as bundle:
                    for name in names:
                        member = tarfile.TarInfo(name)
                        if link:
                            member.type = tarfile.SYMTYPE
                            member.linkname = "/outside"
                        bundle.addfile(member)
                extracted = root / "extracted"
                extracted.mkdir()
                with self.assertRaises(ValueError):
                    smoke.extract_archive(archive, extracted, "linux-x86_64")
                self.assertEqual(list(extracted.iterdir()), [])

    def test_commands_always_pipe_output_and_have_thirty_second_timeout(self):
        with patch("smoke.subprocess.run", return_value=completed()) as mocked:
            smoke.run(["invented", "--help"], Path("/invented"), {"HOME": "/invented/home"})
        kwargs = mocked.call_args.kwargs
        self.assertEqual(kwargs["stdout"], subprocess.PIPE)
        self.assertEqual(kwargs["stderr"], subprocess.PIPE)
        self.assertEqual(kwargs["stdin"], subprocess.DEVNULL)
        self.assertEqual(kwargs["timeout"], 30)


if __name__ == "__main__":
    unittest.main()
