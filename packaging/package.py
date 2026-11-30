#!/usr/bin/env python3
"""Stage only redistributable files; keep archive names shared by both callers."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import tarfile
import tomllib
import zipfile


TARGETS = ("linux-x86_64", "windows-x86_64", "macos-arm64")
TARGET_TRIPLES = dict(zip(TARGETS, ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-apple-darwin")))
FFMPEG_LICENSES = ("COPYING.LGPLv2.1", "FFmpeg-LICENSE.md", "buildconf.txt", "license.txt", "SOURCE.txt")
DOCS = ("README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "COMPATIBILITY.md")


def package_name(target):
    return f"openmt2001-{target}"


def archive_name(target):
    suffix = ".zip" if target.startswith("windows-") else ".tar.gz"
    return package_name(target) + suffix


def identity(root):
    version = tomllib.loads((root / "crates/game/Cargo.toml").read_text())["package"]["version"]
    ref = os.environ.get("GITHUB_REF", "")
    if ref.startswith("refs/tags/v"):
        version = ref.removeprefix("refs/tags/v")
    # Environment-file writes must never contain untrusted newlines.
    if not version or any(c not in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.+-_" for c in version):
        raise ValueError("Invalid build version")
    commit = os.environ["GITHUB_SHA"]
    if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        raise ValueError("Expected the full build commit SHA")
    return f"OPENMT_VERSION={version}\nOPENMT_COMMIT={commit}"


def stage(root, target):
    dependency_name = f"dependencies-{target}.txt"
    dependency_notices = root / "_dependency-licenses" / dependency_name
    contents = dependency_notices.read_text(encoding="utf-8")
    digest = hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest()
    if not contents.strip() or f"Target: {TARGET_TRIPLES[target]}\n" not in contents or f"Cargo.lock SHA256: {digest}\n" not in contents:
        raise ValueError("Dependency notices are empty, stale or for a different target")
    runtime_notices = root / "_dependency-licenses/Rust-runtime.html"
    if not runtime_notices.read_text(encoding="utf-8").strip():
        raise ValueError("Rust standard library notices are empty")
    staging = root / "_package"
    if staging.exists():
        raise ValueError("Staging directory already exists; use a clean checkout")
    macos = target.startswith("macos-")
    suffix = ".exe" if target.startswith("windows-") else ""
    package = staging / ("OpenMT2001.app" if macos else package_name(target))
    binaries = package / "Contents/MacOS" if macos else package
    resources = package / "Contents/Resources" if macos else package
    binaries.mkdir(parents=True)
    resources.mkdir(parents=True, exist_ok=True)
    shutil.copy2(root / f"target/release/game{suffix}", binaries / f"openmt2001{suffix}")
    for name in DOCS:
        shutil.copy2(root / name, resources / name)
    (resources / "COMMIT").write_text(os.environ["OPENMT_COMMIT"] + "\n")
    licenses = resources / "licenses"
    licenses.mkdir()
    shutil.copy2(root / "LICENSE", licenses / "OpenMT2001.txt")
    shutil.copy2(root / "third_party/lua4/COPYRIGHT", licenses / "Lua4.txt")
    shutil.copy2(dependency_notices, licenses / dependency_name)
    shutil.copy2(runtime_notices, licenses / "Rust-runtime.html")
    # D5 owns the source build and its notices. Only its binary and licenses
    # are copied, never its build tree or any user-supplied original assets.
    ffmpeg = root / "_ffmpeg"
    if ffmpeg.exists():
        shutil.copy2(ffmpeg / f"ffmpeg{suffix}", binaries / f"ffmpeg{suffix}")
        if not (ffmpeg / "licenses").is_dir() or not any((ffmpeg / "licenses").iterdir()):
            raise ValueError("Bundled FFmpeg requires its license files")
        shutil.copytree(ffmpeg / "licenses", licenses / "ffmpeg")
    return package


def archive(root, target):
    staging = root / "_package"
    package = staging / ("OpenMT2001.app" if target.startswith("macos-") else package_name(target))
    output = root / "dist" / archive_name(target)
    output.parent.mkdir(exist_ok=True)
    if output.suffix == ".zip":
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as bundle:
            for path in sorted(package.rglob("*")):
                bundle.write(path, path.relative_to(staging).as_posix())
    else:
        with tarfile.open(output, "w:gz") as bundle:
            bundle.add(package, arcname=package.name)
    return output


def inspect(path):
    target = next((t for t in TARGETS if path.name == archive_name(t)), None)
    if target is None:
        raise ValueError(f"Unexpected archive: {path.name}")
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as bundle:
            names = set(bundle.namelist())
            files = {member.filename for member in bundle.infolist() if not member.is_dir()}
    else:
        with tarfile.open(path) as bundle:
            names = set(bundle.getnames())
            files = {member.name for member in bundle.getmembers() if member.isfile()}
    base = "OpenMT2001.app" if target.startswith("macos-") else package_name(target)
    binaries = f"{base}/Contents/MacOS" if target.startswith("macos-") else base
    resources = f"{base}/Contents/Resources" if target.startswith("macos-") else base
    suffix = ".exe" if target.startswith("windows-") else ""
    required = {f"{binaries}/openmt2001{suffix}", f"{binaries}/ffmpeg{suffix}", f"{resources}/COMMIT"}
    if target.startswith("macos-"):
        required.update({f"{base}/Contents/Info.plist", f"{resources}/OpenMT2001.icns"})
    required.update(f"{resources}/{name}" for name in DOCS)
    required.update(f"{resources}/licenses/{name}" for name in ("OpenMT2001.txt", "Lua4.txt", "Rust-runtime.html"))
    required.add(f"{resources}/licenses/dependencies-{target}.txt")
    decoder_licenses = f"{resources}/licenses/ffmpeg"
    required.update(f"{decoder_licenses}/{name}" for name in FFMPEG_LICENSES)
    if not required.issubset(files):
        raise ValueError(f"Missing package files: {sorted(required - files)}")
    if not any(name.startswith(f"{decoder_licenses}/ffmpeg-") and name.endswith(".tar.xz") for name in files):
        raise ValueError("Missing bundled FFmpeg source archive")
    for name in sorted(names):
        if name.startswith("/") or ".." in Path(name).parts or not name.startswith(base + "/") and name.rstrip("/") != base:
            raise ValueError(f"Unsafe archive member: {name}")
        print(name)
    return names


def checksums(directory):
    archives = sorted(directory.glob("openmt2001-*"))
    if {path.name for path in archives} != {archive_name(target) for target in TARGETS}:
        raise ValueError("Expected exactly the three platform archives")
    lines = []
    for path in archives:
        with path.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (directory / "SHA256SUMS").write_text("".join(lines), encoding="ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("identity")
    for name in ("stage", "archive"):
        command = commands.add_parser(name)
        command.add_argument("--target", choices=TARGETS, required=True)
    commands.add_parser("inspect").add_argument("archives", nargs="+", type=Path)
    commands.add_parser("checksums").add_argument("directory", type=Path)
    args = parser.parse_args()
    root = Path.cwd()
    if args.command == "identity":
        print(identity(root))
    elif args.command == "stage":
        stage(root, args.target)
    elif args.command == "archive":
        archive(root, args.target)
    elif args.command == "inspect":
        for path in args.archives:
            inspect(path)
    elif args.command == "checksums":
        checksums(args.directory)


if __name__ == "__main__":
    main()
