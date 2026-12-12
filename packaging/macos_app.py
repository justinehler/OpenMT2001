"""Complete a staged native macOS app, using only redistributable inputs."""

import argparse
from pathlib import Path
import plistlib
import re
import struct
import zlib


def minimum_os(path):
    """Read the deployment target from our thin 64-bit Mach-O executables."""
    with path.open("rb") as source:
        header = source.read(32)
        if len(header) != 32 or header[:4] != b"\xcf\xfa\xed\xfe":
            raise ValueError(f"Expected a thin little-endian 64-bit Mach-O: {path}")
        count, size = struct.unpack_from("<II", header, 16)
        if size > 16 * 1024 * 1024 or count > size // 8:
            raise ValueError(f"Invalid Mach-O load commands: {path}")
        commands = source.read(size)
    offset = 0
    versions = []
    for _ in range(count):
        if offset + 8 > len(commands):
            raise ValueError(f"Truncated Mach-O load command: {path}")
        command, size = struct.unpack_from("<II", commands, offset)
        if size < 8 or offset + size > len(commands):
            raise ValueError(f"Invalid Mach-O load command size: {path}")
        if command == 0x32 and size >= 24:  # LC_BUILD_VERSION
            platform, version = struct.unpack_from("<II", commands, offset + 8)
            if platform != 1:  # PLATFORM_MACOS
                raise ValueError(f"Expected a macOS executable: {path}")
            versions.append(version)
        elif command == 0x24 and size >= 16:  # LC_VERSION_MIN_MACOSX
            versions.append(struct.unpack_from("<I", commands, offset + 8)[0])
        offset += size
    if not versions:
        raise ValueError(f"No macOS deployment target in {path}")
    version = max(versions)
    return version >> 16, (version >> 8) & 255, version & 255


def png(size):
    """Our own placeholder: three plain ivory/coral blocks on a navy tile."""
    pixels = bytearray()
    for y in range(size):
        pixels.append(0)  # PNG filter: none
        for x in range(size):
            u, v = (x + 0.5) / size, (y + 0.5) / size
            dx, dy = max(abs(u - 0.5) - 0.30, 0), max(abs(v - 0.5) - 0.30, 0)
            color = (22, 39, 58, 255) if dx * dx + dy * dy < 0.16 ** 2 else (0, 0, 0, 0)
            if 0.25 <= u < 0.40 and 0.43 <= v < 0.75:
                color = (235, 226, 205, 255)
            elif 0.44 <= u < 0.59 and 0.25 <= v < 0.75:
                color = (235, 226, 205, 255)
            elif 0.63 <= u < 0.78 and 0.54 <= v < 0.75:
                color = (231, 133, 101, 255)
            pixels.extend(color)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(pixels, 9)) + chunk(b"IEND", b""))


def icon():
    entries = bytearray()
    for kind, size in ((b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
                       (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)):
        data = png(size)
        entries.extend(kind + struct.pack(">I", len(data) + 8) + data)
    return b"icns" + struct.pack(">I", len(entries) + 8) + entries


def complete(app, version, commit):
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Expected the full build commit SHA")
    match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:[-+][A-Za-z0-9.+_-]+)?", version)
    if not match:
        raise ValueError("Expected a major.minor.patch version (optional prerelease/build suffix)")
    short_version = ".".join(str(int(part)) for part in match.groups())
    # Apple limits CFBundleVersion to 4.2.2 decimal digits. Keep a stable,
    # valid build number derived from the SHA, and store the full SHA too.
    build = int(commit[:12], 16) % 99_990_000 + 10_000
    build_version = f"{build // 10000}.{build // 100 % 100}.{build % 100}"
    contents = app / "Contents"
    executable = contents / "MacOS/openmt2001"
    binaries = [executable]
    ffmpeg = contents / "MacOS/ffmpeg"
    if ffmpeg.exists():
        binaries.append(ffmpeg)
    minimum = max(minimum_os(path) for path in binaries)
    resources = contents / "Resources"
    resources.mkdir(parents=True, exist_ok=True)
    metadata = {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleIdentifier": "com.openmt2001.OpenMT2001",
        "CFBundleName": "OpenMT2001",
        "CFBundleDisplayName": "OpenMT2001",
        "CFBundleExecutable": "openmt2001",
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleShortVersionString": short_version,
        "CFBundleVersion": build_version,
        "CFBundleIconFile": "OpenMT2001.icns",
        "LSApplicationCategoryType": "public.app-category.strategy-games",
        "LSMinimumSystemVersion": ".".join(map(str, minimum)),
        "NSHighResolutionCapable": True,
        "NSHumanReadableCopyright": "Copyright (c) 2026 Justin Ehler. MIT License.",
        "NSLocalNetworkUsageDescription": "Find and connect to other players for multiplayer games on your local network.",
        "OpenMT2001Version": version,
        "OpenMT2001Commit": commit,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(metadata))
    (contents / "PkgInfo").write_bytes(b"APPL????")
    (resources / "OpenMT2001.icns").write_bytes(icon())
    (resources / "COMMIT").write_text(commit + "\n", encoding="ascii")
    for binary in binaries:
        binary.chmod(binary.stat().st_mode | 0o111)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("version")
    parser.add_argument("commit")
    args = parser.parse_args()
    complete(args.app, args.version, args.commit)
