#!/usr/bin/env python3
"""Exercise the real installer on a disposable Windows CI runner."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile
import time


def check(installer, payload, version, commit, logs):
    if os.name != "nt":
        raise ValueError("Installer proof requires Windows")
    import winreg

    logs.mkdir(parents=True, exist_ok=True)
    sentinels = (Path(os.environ["APPDATA"]) / "OpenMT2001/config.json",
                 Path(os.environ["LOCALAPPDATA"]) / "OpenMT2001/x.txt")
    group = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/OpenMT2001"
    links = [group / name for name in
             ("OpenMT2001.lnk", "Start guide.lnk", "Uninstall OpenMT2001.lnk")]
    desktop_link = Path(os.environ["USERPROFILE"]) / "Desktop/OpenMT2001.lnk"
    # Do not overwrite a developer's profile if this CI proof is run manually.
    if any(path.exists() for path in (*sentinels, *links, desktop_link)):
        raise ValueError("Installer proof needs a clean disposable Windows profile")
    sentinel_text = '{"installer_test": "preserve this user data"}\n'
    created = []
    with tempfile.TemporaryDirectory(prefix="openmt-installer-", dir=os.environ["RUNNER_TEMP"]) as scratch:
        install_dir = Path(scratch) / "installed engine"
        uninstaller = install_dir / "unins000.exe"

        def uninstall(label):
            subprocess.run([str(uninstaller), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART",
                            f"/LOG={logs / (label + '-uninstall.log')}"], check=True, timeout=120)
            # Uninstall's temporary child can briefly outlive its launcher.
            deadline = time.monotonic() + 30
            while uninstaller.exists() and time.monotonic() < deadline:
                time.sleep(0.1)
            for relative in installed_files:
                assert not (install_dir / relative).exists(), f"Uninstall left installed file: {relative}"
            assert not uninstaller.exists(), "Uninstaller did not remove itself"
            assert not any(path.exists() for path in links), "Uninstall left a Start-menu link"
            for path in sentinels:
                assert path.read_text(encoding="utf-8") == sentinel_text, f"User data changed: {path}"

        installed_files = [path.relative_to(payload) for path in payload.rglob("*") if path.is_file()]
        installed_files.append(Path("OpenMT2001.ico"))
        try:
            for path in sentinels:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(sentinel_text, encoding="utf-8")
                created.append(path)
            for no_icons in (False, True):
                label = "no-icons" if no_icons else "start-menu"
                arguments = [str(installer), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART",
                             "/CURRENTUSER", f"/DIR={install_dir}",
                             f"/LOG={logs / (label + '-install.log')}"]
                if no_icons:
                    arguments.append("/NOICONS")
                subprocess.run(arguments, check=True, timeout=180)
                for relative in installed_files:
                    assert (install_dir / relative).is_file(), f"Missing installed file: {relative}"
                assert uninstaller.is_file(), "Missing uninstaller"
                output = logs / (label + "-version.txt")
                with output.open("wb") as stdout:
                    subprocess.run([str(install_dir / "openmt2001.exe"), "--version"],
                                   stdout=stdout, check=True, timeout=30)
                expected = f"OpenMT2001 {version} (commit {commit})"
                assert output.read_text(encoding="utf-8").strip() == expected
                assert (install_dir / "COMMIT").read_text(encoding="utf-8").strip() == commit
                for path in links:
                    assert path.is_file() != no_icons, f"Incorrect shortcut state: {path}"
                assert not desktop_link.exists(), "Desktop shortcut must be opt-in"
                key_name = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C34695D-EAC4-4E19-BDAA-FC1F15416873}_is1"
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_name, 0,
                                    winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as key:
                    assert winreg.QueryValueEx(key, "DisplayName")[0] == "OpenMT2001"
                    assert winreg.QueryValueEx(key, "DisplayVersion")[0] == version
                # Uninstall must preserve user-created files even inside {app}.
                extra = install_dir / "user-created.txt"
                extra.write_text("keep this file", encoding="utf-8")
                uninstall(label)
                assert extra.read_text(encoding="utf-8") == "keep this file"
                extra.unlink()
                print(f"{label}: installed files, version, per-user shortcuts/registration and data-preserving uninstall OK")
        finally:
            if uninstaller.exists():
                subprocess.run([str(uninstaller), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"],
                               check=True, timeout=120)
            for path in created:
                path.unlink(missing_ok=True)
                if not any(path.parent.iterdir()):
                    path.parent.rmdir()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installer", type=Path)
    parser.add_argument("payload", type=Path)
    # The version the packaged engine reports (`package.py version`): the tag on
    # a v* tag build, Cargo's otherwise. The installer must register the same one.
    parser.add_argument("version")
    parser.add_argument("commit")
    parser.add_argument("logs", type=Path)
    arguments = parser.parse_args()
    check(arguments.installer.resolve(), arguments.payload.resolve(), arguments.version,
          arguments.commit, arguments.logs.resolve())
