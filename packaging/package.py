#!/usr/bin/env python3
"""Stage only redistributable files; keep archive names shared by both callers."""

import argparse
import hashlib
import os
import mmap
from pathlib import Path
import re
import shutil
import stat
import struct
import tarfile
import tomllib
import zipfile

from linux_versions import check_linux_versions
from windows_imports import check_windows_gui, check_windows_imports, pe_details
from macos_app import png


MACOS_DMG = "openmt2001-macos-arm64.dmg"

TARGETS = ("linux-x86_64", "windows-x86_64", "macos-arm64")
# Public download names and their purpose; portable archive names stay stable.
RELEASE_FILES = {
    "linux-x86_64": [
        ("openmt2001-linux-x86_64.AppImage", "recommended"),
        ("openmt2001-linux-x86_64.deb", "Ubuntu/Debian/Mint"),
        ("openmt2001-linux-x86_64.rpm", "Fedora/openSUSE"),
        ("openmt2001-linux-x86_64.tar.gz", "portable"),
    ],
    "windows-x86_64": [
        ("openmt2001-windows-x86_64-setup.exe", "recommended"),
        ("openmt2001-windows-x86_64.zip", "portable"),
    ],
    "macos-arm64": [
        (MACOS_DMG, "optional"),
        ("openmt2001-macos-arm64.tar.gz", "portable"),
    ],
}
RELEASE_FILE_NAMES = tuple(name for files in RELEASE_FILES.values() for name, _ in files)
TARGET_TRIPLES = dict(zip(TARGETS, ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-apple-darwin")))
FFMPEG_LICENSES = ("COPYING.LGPLv2.1", "FFmpeg-LICENSE.md", "buildconf.txt", "license.txt", "SOURCE.txt")
# Match the source version pinned by build-ffmpeg.sh; never glob local archives.
FFMPEG_SOURCE = "ffmpeg-8.0.3.tar.xz"
DOCS = (
    "README.md",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "COMPATIBILITY.md",
    "docs/ALPHA.md",
    "docs/MULTIPLAYER.md",
    "docs/DEDICATED-SERVER.md",
    "docs/MODDING.md",
)
START_GUIDE = "START HERE.txt"
# Preserve the relative destinations referenced by THIRD_PARTY_NOTICES.md.
NOTICE_REFERENCES = ("third_party/lua4/COPYRIGHT", "third_party/lua4/README.md",
                     "licenses/FFmpeg-LICENSE.md", "licenses/FFmpeg-LGPL-2.1.txt",
                     "licenses/FFmpeg-SOURCE.txt", "licenses/NotoSans-OFL.txt",
                     "packaging/build-ffmpeg.sh")


def parent_directories(files):
    return {parent.as_posix() for name in files for parent in Path(name).parents if parent != Path(".")}


def regular_file(root, name):
    path = root / name
    relative = Path(name)
    if any((root / part).is_symlink() for part in (relative, *relative.parents)):
        raise ValueError(f"Symlink is not a package input: {path}")
    if not path.is_file():
        raise ValueError(f"Missing regular package file: {path}")
    return path


def validate_tree(root, allowed, required=()):
    """Reject extras, links and special files before any recursive archiving."""
    if root.is_symlink() or not root.is_dir():
        raise ValueError(f"Missing regular package directory: {root}")
    directories = parent_directories(allowed)
    files = set()
    for path in root.rglob("*"):
        name = path.relative_to(root).as_posix()
        if path.is_symlink():
            raise ValueError(f"Symlink is not a package input: {path}")
        if path.is_dir() and name in directories:
            continue
        if path.is_dir() and name in allowed:
            raise ValueError(f"Missing regular package file: {path}")
        if not path.is_file() or name not in allowed:
            raise ValueError(f"Unexpected package input: {path}")
        files.add(name)
    if missing := set(required) - files:
        raise ValueError(f"Missing package files: {sorted(missing)}")


def package_files(target):
    macos = target.startswith("macos-")
    base = "OpenMT2001.app" if macos else package_name(target)
    binaries = f"{base}/Contents/MacOS" if macos else base
    resources = f"{base}/Contents/Resources" if macos else base
    suffix = ".exe" if target.startswith("windows-") else ""
    required = {f"{binaries}/openmt2001{suffix}", f"{binaries}/ffmpeg{suffix}", f"{resources}/COMMIT",
                f"{resources}/{START_GUIDE}"}
    required.update(f"{resources}/{name}" for name in (*DOCS, *NOTICE_REFERENCES))
    required.update(f"{resources}/licenses/{name}" for name in
                    ("OpenMT2001.txt", "Lua4.txt", "Rust-runtime.html", f"dependencies-{target}.txt"))
    required.update(f"{resources}/licenses/ffmpeg/{name}" for name in (*FFMPEG_LICENSES, FFMPEG_SOURCE))
    optional = set()
    if target.startswith("linux-"):
        required.update({f"{base}/OpenMT2001.desktop", f"{base}/openmt2001.png"})
    if macos:
        required.add(START_GUIDE)
        required.update({f"{base}/Contents/Info.plist", f"{resources}/OpenMT2001.icns"})
        # App metadata, code signature, and the ticket written by stapler.
        optional.update({f"{base}/Contents/PkgInfo", f"{base}/Contents/_CodeSignature/CodeResources",
                         f"{base}/Contents/CodeResources"})
    return required, required | optional


def package_name(target):
    return f"openmt2001-{target}"


def archive_name(target):
    suffix = ".zip" if target.startswith("windows-") else ".tar.gz"
    return package_name(target) + suffix


def check_windows_binaries(package):
    # FFmpeg is a separate MinGW executable, not a library linked into Rust.
    for name in ("openmt2001.exe", "ffmpeg.exe"):
        path = package / name
        data = path.read_bytes()
        if name == "openmt2001.exe":
            check_windows_gui(data, name)
        subsystem, _ = pe_details(data)
        print(f"{name} PE subsystem: {subsystem}")
        imports = check_windows_imports(data, name)
        print(f"{name} imports: {', '.join(sorted(imports))}")


def check_linux_binary(data, label):
    maximum = check_linux_versions(data, label)
    print(f"{label} maximum GLIBC requirement: {'.'.join(map(str, maximum))}")


def check_linux_binaries(game, ffmpeg):
    for path, label in ((game, "openmt2001"), (ffmpeg, "ffmpeg")):
        check_linux_binary(path.read_bytes(), label)


# major.minor.patch with an optional pre-release and build suffix: the one shape
# the engine, Info.plist, installer and native package versions all accept.
VERSION = re.compile(r"([0-9]+\.[0-9]+\.[0-9]+)(?:-([0-9A-Za-z.-]+))?(?:\+([0-9A-Za-z.-]+))?")


def checked_version(version, source):
    # Environment-file writes must never contain untrusted newlines; fullmatch
    # with an explicit character set rejects them and every other shape.
    if not VERSION.fullmatch(version):
        raise ValueError(f"Invalid build version from {source}: expected major.minor.patch "
                         "with an optional -prerelease or +build suffix")
    return version


def release_version(root):
    """A v* tag names the version; every other build uses the game's Cargo version."""
    ref = os.environ.get("GITHUB_REF", "")
    if ref.startswith("refs/tags/v"):
        return checked_version(ref.removeprefix("refs/tags/v"), "the release tag")
    cargo = tomllib.loads((root / "crates/game/Cargo.toml").read_text(encoding="utf-8"))
    return checked_version(cargo["package"]["version"], "crates/game/Cargo.toml")


def build_version(root):
    """The version the engine embeds, for every check and package of the same build.

    The build job exports OPENMT_VERSION from `identity`. Jobs that never ran
    it get the same answer from the tag or Cargo, so a `v0.1.1` tag on a 0.1.0
    Cargo version gives 0.1.1 to the engine, installers and their checks alike.
    """
    version = os.environ.get("OPENMT_VERSION")
    return checked_version(version, "OPENMT_VERSION") if version else release_version(root)


def identity(root):
    version = release_version(root)
    commit = os.environ["GITHUB_SHA"]
    if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        raise ValueError("Expected the full build commit SHA")
    return f"OPENMT_VERSION={version}\nOPENMT_COMMIT={commit}"


def stage_start_guide(package, target):
    """Select plain-text sections; keep a Finder-visible copy beside the app."""
    platform = target.split("-", 1)[0]
    template = regular_file(Path(__file__).resolve().parent, "START-HERE.txt").read_text(encoding="utf-8")
    parts = re.split(r"^@@ ([a-z-]+)\n", template, flags=re.MULTILINE)
    sections = dict(zip(parts[1::2], parts[2::2]))
    contents = "\n\n".join(sections[name].strip() for name in
                           ("intro", f"{platform}-start", "setup", f"{platform}-data",
                            "report", f"{platform}-log")) + "\n"
    resources = package / "Contents/Resources" if platform == "macos" else package
    (resources / START_GUIDE).write_text(contents, encoding="utf-8", newline="\n")
    check_no_markers(resources / START_GUIDE)
    if platform == "macos":
        shutil.copy2(resources / START_GUIDE, package.parent / START_GUIDE)


def check_no_markers(path):
    """Release gate for a rendered guide (or its source template)."""
    path = Path(path)
    markers = sorted(set(re.findall(r"\[\[[^\]\r\n]+\]\]", path.read_text(encoding="utf-8"))))
    if markers:
        raise ValueError(f"Unresolved start-guide markers in {path}: {', '.join(markers)}")


def stage(root, target):
    dependency_name = f"dependencies-{target}.txt"
    dependency_notices = root / "_dependency-licenses" / dependency_name
    contents = regular_file(root, f"_dependency-licenses/{dependency_name}").read_text(encoding="utf-8")
    digest = hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest()
    if not contents.strip() or f"Target: {TARGET_TRIPLES[target]}\n" not in contents or f"Cargo.lock SHA256: {digest}\n" not in contents:
        raise ValueError("Dependency notices are empty, stale or for a different target")
    runtime_notices = root / "_dependency-licenses/Rust-runtime.html"
    if not regular_file(root, "_dependency-licenses/Rust-runtime.html").read_text(encoding="utf-8").strip():
        raise ValueError("Rust standard library notices are empty")
    staging = root / "_package"
    if staging.exists():
        raise ValueError("Staging directory already exists; use a clean checkout")
    macos = target.startswith("macos-")
    suffix = ".exe" if target.startswith("windows-") else ""
    ffmpeg = root / "_ffmpeg"
    ffmpeg_files = {f"ffmpeg{suffix}", *(f"licenses/{name}" for name in (*FFMPEG_LICENSES, FFMPEG_SOURCE))}
    validate_tree(ffmpeg, ffmpeg_files, ffmpeg_files)
    for name in (*DOCS, *NOTICE_REFERENCES, f"target/release/game{suffix}"):
        regular_file(root, name)
    if target.startswith("linux-"):
        check_linux_binaries(root / "target/release/game", ffmpeg / "ffmpeg")
    package = staging / ("OpenMT2001.app" if macos else package_name(target))
    binaries = package / "Contents/MacOS" if macos else package
    resources = package / "Contents/Resources" if macos else package
    binaries.mkdir(parents=True)
    resources.mkdir(parents=True, exist_ok=True)
    stage_start_guide(package, target)
    shutil.copy2(root / f"target/release/game{suffix}", binaries / f"openmt2001{suffix}")
    for name in (*DOCS, *NOTICE_REFERENCES):
        (resources / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / name, resources / name)
    (resources / "COMMIT").write_text(os.environ["OPENMT_COMMIT"] + "\n")
    licenses = resources / "licenses"
    licenses.mkdir(exist_ok=True)
    shutil.copy2(root / "LICENSE", licenses / "OpenMT2001.txt")
    shutil.copy2(root / "third_party/lua4/COPYRIGHT", licenses / "Lua4.txt")
    shutil.copy2(dependency_notices, licenses / dependency_name)
    shutil.copy2(runtime_notices, licenses / "Rust-runtime.html")
    shutil.copy2(ffmpeg / f"ffmpeg{suffix}", binaries / f"ffmpeg{suffix}")
    (licenses / "ffmpeg").mkdir()
    for name in (*FFMPEG_LICENSES, FFMPEG_SOURCE):
        shutil.copy2(ffmpeg / "licenses" / name, licenses / "ffmpeg" / name)
    if target.startswith("linux-"):
        launcher = regular_file(root, "packaging/linux/OpenMT2001.desktop")
        shutil.copy2(launcher, package / launcher.name)
        (package / launcher.name).chmod(0o755)
        (package / "openmt2001.png").write_bytes(png(256))
    if target.startswith("windows-"):
        check_windows_binaries(package)
    return package


def archive(root, target):
    staging = root / "_package"
    package = staging / ("OpenMT2001.app" if target.startswith("macos-") else package_name(target))
    required, allowed = package_files(target)
    validate_tree(staging, allowed, required)
    # Windows file systems carry no Unix modes: the archive member mode is checked by inspect().
    if target.startswith("linux-") and os.name != "nt" and stat.S_IMODE((package / "OpenMT2001.desktop").stat().st_mode) != 0o755:
        raise ValueError("Linux desktop launcher must have mode 0755")
    if target.startswith("windows-"):
        check_windows_binaries(package)
    if target.startswith("linux-"):
        check_linux_binaries(package / "openmt2001", package / "ffmpeg")
    output = root / "dist" / archive_name(target)
    output.parent.mkdir(exist_ok=True)
    if output.suffix == ".zip":
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as bundle:
            for path in sorted(package.rglob("*")):
                bundle.write(path, path.relative_to(staging).as_posix())
    else:
        with tarfile.open(output, "w:gz") as bundle:
            def launcher_mode(member):
                # File systems without Unix modes (Windows test runs) must still archive the launcher as 0755.
                if member.name.endswith("/OpenMT2001.desktop"):
                    member.mode = 0o755
                return member

            bundle.add(package, arcname=package.name, filter=launcher_mode)
            if target.startswith("macos-"):
                bundle.add(staging / START_GUIDE, arcname=START_GUIDE)
    return output


def inspect(path):
    target = next((t for t in TARGETS if path.name == archive_name(t)), None)
    if target is None:
        raise ValueError(f"Unexpected archive: {path.name}")
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as bundle:
            members = bundle.infolist()
            entries = [(member.filename, member.is_dir()) for member in members]
            for member in members:
                mode = member.external_attr >> 16
                if stat.S_IFMT(mode) not in (0, stat.S_IFREG, stat.S_IFDIR):
                    raise ValueError(f"Unsafe archive member type: {member.filename}")
    else:
        with tarfile.open(path) as bundle:
            members = bundle.getmembers()
            entries = [(member.name, member.isdir()) for member in members]
            for member in members:
                if not member.isfile() and not member.isdir():
                    raise ValueError(f"Unsafe archive member type: {member.name}")
                if target.startswith("linux-") and os.name != "nt" and member.name == f"{package_name(target)}/OpenMT2001.desktop" and member.mode != 0o755:
                    raise ValueError("Linux desktop launcher must have mode 0755")
    names = {name for name, _ in entries}
    if len(names) != len(entries):
        raise ValueError("Duplicate archive members")
    files = {name for name, directory in entries if not directory}
    required, allowed = package_files(target)
    if not required.issubset(files):
        raise ValueError(f"Missing package files: {sorted(required - files)}")
    directories = parent_directories(allowed)
    for name, directory in entries:
        expected = directories if directory else allowed
        if (name.rstrip("/") if directory else name) not in expected:
            raise ValueError(f"Unexpected archive member: {name}")
    if target.startswith("linux-"):
        with tarfile.open(path) as bundle:
            for name in ("openmt2001", "ffmpeg"):
                with bundle.extractfile(f"{package_name(target)}/{name}") as binary:
                    check_linux_binary(binary.read(), name)
    if target.startswith("windows-"):
        name = f"{package_name(target)}/openmt2001.exe"
        with zipfile.ZipFile(path) as bundle:
            subsystem = check_windows_gui(bundle.read(name), name)
        print(f"{name} PE subsystem: {subsystem} (Windows GUI)")
    for name in sorted(names):
        print(name)
    return names


def inspect_dmg(path):
    """Check the UDIF envelope; hdiutil verifies its compressed contents on macOS."""
    size = path.stat().st_size
    if size <= 512:
        raise ValueError("DMG is too small for a UDIF payload and trailer")
    with path.open("rb") as image:
        image.seek(-512, os.SEEK_END)
        trailer = image.read(512)
    if trailer[:4] != b"koly":
        raise ValueError("Missing UDIF trailer magic at EOF-512")
    if int.from_bytes(trailer[8:12], "big") != 512:
        raise ValueError("Invalid UDIF trailer size")
    # Both the compressed data fork and XML block map must fit before the
    # trailer. A signed image can also have a signature in that region.
    for name, offset in (("data fork", 24), ("XML block map", 216)):
        start = int.from_bytes(trailer[offset:offset + 8], "big")
        length = int.from_bytes(trailer[offset + 8:offset + 16], "big")
        if not length or start + length > size - 512:
            raise ValueError(f"Invalid UDIF {name} size")
    print(f"{path.name}: UDIF trailer valid ({size} bytes)")


def inspect_appimage(path):
    """Check the outer x86_64 type-2 ELF and an embedded SquashFS superblock.

    This structural gate is complemented by executing --version in CI; it does
    not claim to validate every compressed file inside the SquashFS payload.
    """
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError("AppImage must be a regular file")
    info = path.stat()
    if not info.st_mode & 0o111:
        raise ValueError("AppImage must be executable")
    if not 1024 * 1024 <= info.st_size <= 2 * 1024**3:
        raise ValueError("AppImage size outside 1 MiB–2 GiB sanity bounds")
    with path.open("rb") as source, mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as data:
        if (data[:7] != b"\x7fELF\x02\x01\x01" or data[8:11] != b"AI\x02"
                or struct.unpack_from("<HHI", data, 16) not in ((2, 62, 1), (3, 62, 1))
                or struct.unpack_from("<H", data, 52)[0] != 64):
            raise ValueError("Expected an x86_64 ELF type-2 AppImage")
        # The payload must follow the ELF tables and all file-backed sections.
        phoff, shoff = struct.unpack_from("<QQ", data, 32)
        phsize, phnum, shsize, shnum = struct.unpack_from("<4H", data, 54)
        extent = 64
        for offset, width, count, expected in ((phoff, phsize, phnum, 56), (shoff, shsize, shnum, 64)):
            if count and (width != expected or offset < 64 or offset + width * count > len(data)):
                raise ValueError("Invalid AppImage ELF table")
            extent = max(extent, offset + width * count if count else 64)
        for index in range(phnum):
            program = phoff + phsize * index
            start = struct.unpack_from("<Q", data, program + 8)[0]
            size = struct.unpack_from("<Q", data, program + 32)[0]
            if size:
                extent = max(extent, start + size)
        for index in range(shnum):
            section = shoff + shsize * index
            if struct.unpack_from("<I", data, section + 4)[0] != 8:  # SHT_NOBITS has no file bytes.
                start, size = struct.unpack_from("<QQ", data, section + 24)
                extent = max(extent, start + size)
        offset = data.find(b"hsqs", extent)
        while offset != -1 and offset + 96 <= len(data):
            inodes, _, block_size = struct.unpack_from("<III", data, offset + 4)
            compression, block_log = struct.unpack_from("<HH", data, offset + 20)
            major, minor = struct.unpack_from("<HH", data, offset + 28)
            used = struct.unpack_from("<Q", data, offset + 40)[0]
            if (inodes and major == 4 and minor == 0 and 1 <= compression <= 6
                    and 12 <= block_log <= 20 and block_size == 1 << block_log
                    and 96 <= used <= len(data) - offset):
                print(f"{path.name}: executable x86_64 AppImage, SquashFS at {offset}, {info.st_size} bytes")
                return offset
            offset = data.find(b"hsqs", offset + 4)
        raise ValueError("Missing or truncated embedded SquashFS filesystem")
def inspect_deb(path):
    from linux_packages import inspect_deb as inspect_native
    return inspect_native(path)


def inspect_rpm(path):
    from linux_packages import inspect_rpm as inspect_native
    return inspect_native(path)
def inspect_installer(path):
    """Check the unsigned Inno Setup container, without executing Windows code.

    The installer loader may be PE32 even though its payload is x86-64.
    This is a structural check, not an authenticity or signature check.
    """
    size = path.stat().st_size
    if not 1024 * 1024 <= size <= 1024 * 1024 * 1024:
        raise ValueError("Installer size outside the 1 MiB to 1 GiB range")
    with path.open("rb") as source:
        dos = source.read(64)
        if dos[:2] != b"MZ":
            raise ValueError("Installer missing DOS signature")
        pe_offset, = struct.unpack_from("<I", dos, 0x3c)
        if not 64 <= pe_offset <= size - 24:
            raise ValueError("Installer PE header outside file")
        source.seek(pe_offset)
        pe = source.read(24)
        if pe[:4] != b"PE\0\0":
            raise ValueError("Installer missing PE signature")
        machine, = struct.unpack_from("<H", pe, 4)
        optional_size, = struct.unpack_from("<H", pe, 20)
        if optional_size < 70 or pe_offset + 24 + optional_size > size:
            raise ValueError("Installer optional header outside file")
        optional = source.read(optional_size)
        magic, = struct.unpack_from("<H", optional)
        if (machine, magic) not in ((0x14c, 0x10b), (0x8664, 0x20b)):
            raise ValueError("Installer must have an x86 or x64 PE loader")
        subsystem, = struct.unpack_from("<H", optional, 68)
        if subsystem != 2:
            raise ValueError("Installer must use the Windows GUI subsystem")
        # Inno stores this ASCII setup-data identifier in its executable.
        signature = b"Inno Setup Setup Data (6."
        source.seek(0)
        tail = b""
        while block := source.read(1024 * 1024):
            window = tail + block
            if signature in window:
                print(f"{path.name}: Inno Setup 6, Windows GUI, {size} bytes")
                return
            tail = window[-(len(signature) - 1):]
    raise ValueError("Installer missing Inno Setup 6 signature")


def checksums(directory, expected=()):
    """Require the seven downloads; hash them and any optional signed DMG present."""
    expected = {name for files in RELEASE_FILES.values() for name, role in files
                if role != "optional"} | set(expected)
    allowed = set(RELEASE_FILE_NAMES)
    if unknown := expected - allowed:
        raise ValueError(f"Unknown expected release files: {sorted(unknown)}")
    archives = sorted(directory.glob("openmt2001-*"))
    names = {path.name for path in archives}
    if missing := expected - names:
        raise ValueError(f"Missing expected release files: {sorted(missing)}")
    if unexpected := names - allowed:
        raise ValueError(f"Unexpected release files: {sorted(unexpected)}")
    lines = []
    for path in archives:
        with regular_file(directory, path.name).open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (directory / "SHA256SUMS").write_text("".join(lines), encoding="ascii")


def select_artifacts_status(directory):
    """Flatten separate artifact downloads, preferring signed macOS and Windows builds."""
    macos_name = package_name("macos-arm64")
    macos_candidates = [directory / f"{macos_name}-{kind}" for kind in ("signed", "adhoc")]
    selected_macos = next((path for path in macos_candidates if path.exists()), None)
    if selected_macos is None:
        raise ValueError("Missing macOS artifact (signed or ad-hoc)")
    dmg_artifact = directory / f"{macos_name}-dmg-signed"
    if dmg_artifact.exists() and selected_macos != macos_candidates[0]:
        raise ValueError("Signed DMG requires the signed macOS app artifact")

    win_name = package_name("windows-x86_64")
    win_zip_candidates = [directory / f"{win_name}-signed", directory / win_name]
    win_installer_candidates = [
        directory / f"{win_name}-installer-signed",
        directory / f"{win_name}-installer",
    ]
    win_zip_signed = win_zip_candidates[0].exists()
    win_installer_signed = win_installer_candidates[0].exists()
    if win_zip_signed != win_installer_signed:
        raise ValueError("Signed Windows zip and installer artifacts must both be present together")
    selected_win_zip = next((path for path in win_zip_candidates if path.exists()), None)
    selected_win_installer = next((path for path in win_installer_candidates if path.exists()), None)

    files = []
    discarded = []
    # Validate every input before moving anything. Each artifact has an exact
    # file inventory; macOS and Windows archives may have signed/unsigned pairs.
    expected = {package_name(target): {archive_name(target)} for target in TARGETS if target != "macos-arm64"}
    expected.update({path.name: {archive_name("macos-arm64")} for path in macos_candidates})
    expected[dmg_artifact.name] = {MACOS_DMG}
    expected[f"{win_name}-signed"] = {archive_name("windows-x86_64")}
    expected.update({
        "openmt2001-linux-x86_64-appimage": {"openmt2001-linux-x86_64.AppImage"},
        "openmt2001-linux-x86_64-packages": {"openmt2001-linux-x86_64.deb", "openmt2001-linux-x86_64.rpm"},
        "openmt2001-windows-x86_64-installer": {"openmt2001-windows-x86_64-setup.exe"},
        "openmt2001-windows-x86_64-installer-signed": {"openmt2001-windows-x86_64-setup.exe"},
        "SHA256SUMS": {"SHA256SUMS"},
    })
    for artifact in sorted(directory.iterdir()):
        if artifact.name not in expected:
            raise ValueError(f"Unexpected artifact: {artifact.name}")
        names = expected[artifact.name]
        validate_tree(artifact, names, names)
        is_discarded = (
            (artifact in macos_candidates and artifact != selected_macos)
            or (artifact in win_zip_candidates and artifact != selected_win_zip)
            or (artifact in win_installer_candidates and artifact != selected_win_installer)
        )
        for name in sorted(names):
            source = regular_file(artifact, name)
            (discarded if is_discarded else files).append(source)
    for source in files:
        destination = directory / source.name
        if destination == source.parent:
            # The checksum artifact and its sole file are both SHA256SUMS.
            temporary = directory / ".selected-SHA256SUMS"
            source.replace(temporary)
            destination.rmdir()
            temporary.replace(destination)
        else:
            source.replace(destination)
    for source in discarded:
        source.unlink()
    for name in expected:
        artifact = directory / name
        if artifact.is_dir():
            artifact.rmdir()
    macos_signed = selected_macos == macos_candidates[0]
    windows_signed = win_zip_signed and win_installer_signed
    print("Selected macOS artifact: " + ("signed and notarized" if macos_signed else "ad-hoc sealed (not notarized)"))
    if not (directory / MACOS_DMG).exists():
        print("No signed macOS DMG available; no unsigned DMG is built or published.")
    print("Selected Windows artifacts: " + ("Authenticode-signed" if windows_signed else "unsigned"))
    return macos_signed, windows_signed


def select_artifacts(directory):
    """Flatten separate artifact downloads and return whether macOS was signed."""
    return select_artifacts_status(directory)[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("identity")
    commands.add_parser("version", help="print the version this build embeds")
    for name in ("stage", "archive"):
        command = commands.add_parser(name)
        command.add_argument("--target", choices=TARGETS, required=True)
    commands.add_parser("inspect").add_argument("archives", nargs="+", type=Path)
    commands.add_parser("inspect-dmg").add_argument("images", nargs="+", type=Path)
    selection = commands.add_parser("select-artifacts")
    selection.add_argument("directory", type=Path)
    selection.add_argument("--github-output", type=Path)
    commands.add_parser("inspect-appimage").add_argument("path", type=Path)
    commands.add_parser("inspect-linux-packages").add_argument("packages", nargs="+", type=Path)
    commands.add_parser("inspect-installer").add_argument("installer", type=Path)
    checksum_command = commands.add_parser("checksums")
    checksum_command.add_argument("directory", type=Path)
    checksum_command.add_argument("--expect", action="append", default=[], choices=RELEASE_FILE_NAMES,
                                  metavar="NAME", help="require this release file (repeatable)")
    args = parser.parse_args()
    root = Path.cwd()
    if args.command == "identity":
        print(identity(root))
    elif args.command == "version":
        print(build_version(root))
    elif args.command == "stage":
        stage(root, args.target)
    elif args.command == "archive":
        archive(root, args.target)
    elif args.command == "inspect":
        for path in args.archives:
            inspect(path)
    elif args.command == "inspect-dmg":
        for path in args.images:
            inspect_dmg(path)
    elif args.command == "inspect-appimage":
        inspect_appimage(args.path)
    elif args.command == "inspect-linux-packages":
        for path in args.packages:
            if path.suffix == ".deb":
                inspect_deb(path)
            elif path.suffix == ".rpm":
                inspect_rpm(path)
            else:
                raise ValueError(f"Unexpected native Linux package: {path.name}")
    elif args.command == "checksums":
        checksums(args.directory, args.expect)
    elif args.command == "select-artifacts":
        macos_signed, windows_signed = select_artifacts_status(args.directory)
        if args.github_output:
            with args.github_output.open("a", encoding="utf-8") as output:
                output.write(f"macos_signed={str(macos_signed).lower()}\n")
                output.write(f"windows_signed={str(windows_signed).lower()}\n")
    elif args.command == "inspect-installer":
        inspect_installer(args.installer)


if __name__ == "__main__":
    main()
