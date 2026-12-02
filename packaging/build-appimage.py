#!/usr/bin/env python3
"""Build the Linux AppImage from the same staged files as the portable archive.

Download the two pinned inputs with curl (see `pins`), then pass their paths to
`build`. Both hashes are verified before executing appimagetool. No host shared
libraries are copied: ALSA, graphics/display drivers and desktop services remain
host dependencies. The static runtime needs no host libfuse2; normal mounting
still needs working kernel FUSE and fusermount/fusermount3. Without those, use
--appimage-extract-and-run (there is no automatic extraction fallback).
"""

import argparse
import configparser
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess

from package import inspect_appimage, package_files, validate_tree


# Versioned releases, published 2025-11-18 and 2025-12-08 respectively. Never use
# the mutable continuous tag, or appimagetool's default runtime download.
APPIMAGETOOL_URL = "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256 = "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_URL = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256 = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
OUTPUT_NAME = "openmt2001-linux-x86_64.AppImage"
APPRUN = '''#!/bin/sh
set -eu
APPDIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export OPENMT2001_FFMPEG="${OPENMT2001_FFMPEG:-$APPDIR/usr/bin/ffmpeg}"
exec "$APPDIR/usr/bin/openmt2001" "$@"
'''


def verify(path, expected):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Missing regular build tool: {path}")
    with path.open("rb") as source:
        actual = hashlib.file_digest(source, "sha256").hexdigest()
    if actual != expected:
        raise ValueError(f"SHA256 mismatch for {path}: {actual}, expected {expected}")


def build_appdir(staged, appdir, version):
    if not re.fullmatch(r"[A-Za-z0-9.+_-]+", version):
        raise ValueError("Invalid AppImage version")
    required, allowed = package_files("linux-x86_64")
    prefix = "openmt2001-linux-x86_64/"
    validate_tree(staged, {p.removeprefix(prefix) for p in allowed},
                  {p.removeprefix(prefix) for p in required})
    if appdir.exists():
        raise ValueError(f"AppDir already exists: {appdir}")
    binaries = appdir / "usr/bin"
    documents = appdir / "usr/share/doc/openmt2001"
    binaries.mkdir(parents=True)
    documents.mkdir(parents=True)
    for name in ("openmt2001", "ffmpeg"):
        shutil.copy2(staged / name, binaries / name)
        (binaries / name).chmod(0o755)
    # Preserve notice/source paths relative to THIRD_PARTY_NOTICES.md.
    for name in sorted(required):
        relative = name.removeprefix(prefix)
        if relative in ("openmt2001", "ffmpeg", "OpenMT2001.desktop", "openmt2001.png"):
            continue
        target = documents / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(staged / relative, target)
    desktop = configparser.ConfigParser(interpolation=None)
    desktop.optionxform = str
    desktop.read(staged / "OpenMT2001.desktop", encoding="utf-8")
    entry = desktop["Desktop Entry"]
    entry["Exec"] = "openmt2001"
    entry["X-AppImage-Version"] = version
    # Keep StartupWMClass and all other application metadata from the archive.
    for destination in (appdir / "OpenMT2001.desktop",
                        appdir / "usr/share/applications/OpenMT2001.desktop"):
        destination.parent.mkdir(parents=True, exist_ok=True)
        with destination.open("w", encoding="utf-8", newline="\n") as output:
            desktop.write(output, space_around_delimiters=False)
    for destination in (appdir / "openmt2001.png",
                        appdir / "usr/share/icons/hicolor/256x256/apps/openmt2001.png"):
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(staged / "openmt2001.png", destination)
    (appdir / "AppRun").write_text(APPRUN, encoding="utf-8", newline="\n")
    (appdir / "AppRun").chmod(0o755)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("pins", help="Print curl input URLs and SHA256s for CI")
    build = commands.add_parser("build")
    build.add_argument("staged", type=Path)
    build.add_argument("--appimagetool", type=Path, required=True)
    build.add_argument("--runtime", type=Path, required=True)
    build.add_argument("--version", required=True)
    build.add_argument("--appdir", type=Path, default=Path("_appimage/OpenMT2001.AppDir"))
    build.add_argument("--output", type=Path, default=Path("dist") / OUTPUT_NAME)
    args = parser.parse_args()
    if args.command == "pins":
        for name in ("APPIMAGETOOL_URL", "APPIMAGETOOL_SHA256", "RUNTIME_URL", "RUNTIME_SHA256"):
            print(f"{name}={globals()[name]}")
        return
    verify(args.appimagetool, APPIMAGETOOL_SHA256)
    verify(args.runtime, RUNTIME_SHA256)
    if args.output.exists():
        raise ValueError(f"Output already exists: {args.output}")
    build_appdir(args.staged, args.appdir, args.version)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([str(args.appimagetool.resolve()), "--appimage-extract-and-run",
                    "--runtime-file", str(args.runtime.resolve()), "--no-appstream",
                    # Avoid using every CPU on a large CI/shared build host.
                    "--mksquashfs-opt", "-processors", "--mksquashfs-opt", "2",
                    str(args.appdir.resolve()), str(args.output.resolve())],
                   env={**os.environ, "ARCH": "x86_64", "VERSION": args.version}, check=True)
    args.output.chmod(0o755)
    inspect_appimage(args.output)


if __name__ == "__main__":
    main()
