"""Installed Linux package layout and read-only native package inspection."""

import io
from pathlib import Path
import stat
import subprocess
import tarfile


HOMEPAGE = "https://github.com/justinehler/OpenMT2001"
MAINTAINER = "OpenMT2001 contributors <noreply@users.noreply.github.com>"
DEB_DEPENDS = "libc6 (>= 2.35), libgcc-s1, libasound2t64 | libasound2, libxkbcommon0"
DEB_RECOMMENDS = ("libvulkan1, mesa-vulkan-drivers, libx11-6, libxcursor1, libxi6, "
                  "libwayland-client0, zenity, libxkbcommon-x11-0, libxcb1, libegl1, libdbus-1-3")
# Fedora and openSUSE name their library packages differently (alsa-lib and
# libasound2, libgcc and libgcc_s1), but both provide the same shared-library
# capabilities, so every library is named by its soname. Only glibc and zenity
# have one package name on both; mesa-vulkan-drivers is Fedora's name and an
# unknown recommendation is skipped elsewhere.
RPM_REQUIRES = ("glibc >= 2.35, libgcc_s.so.1()(64bit), libasound.so.2()(64bit), "
                "libxkbcommon.so.0()(64bit)")
RPM_RECOMMENDS = ("libvulkan.so.1()(64bit), mesa-vulkan-drivers, libX11.so.6()(64bit), "
                  "libXcursor.so.1()(64bit), libXi.so.6()(64bit), libwayland-client.so.0()(64bit), "
                  "zenity, libxkbcommon-x11.so.0()(64bit), libxcb.so.1()(64bit), "
                  "libEGL.so.1()(64bit), libdbus-1.so.3()(64bit)")
BIN_LINK = "../lib/openmt2001/openmt2001"
DESKTOP = """[Desktop Entry]
Type=Application
Name=OpenMT2001
GenericName=City-Building Strategy Game
Comment=Build and manage a city with your own game files
Exec=openmt2001
Icon=openmt2001
Categories=Game;Simulation;StrategyGame;
Keywords=city;tycoon;strategy;simulation;game;
Terminal=false
StartupWMClass=openmt2001
"""
# Cache updates run only when the host provides the desktop tools. No user paths.
CACHE_UPDATE = """if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || :
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || :
fi
"""


def rpm_capabilities(dependencies):
    return {part.strip() for part in dependencies.split(",")}


# Package names that exist on Fedora but not on openSUSE.
FEDORA_ONLY_NAMES = frozenset({"alsa-lib", "libgcc", "libxkbcommon"})


def staged_files():
    from package import package_files
    required, _ = package_files("linux-x86_64")
    prefix = "openmt2001-linux-x86_64/"
    return {name.removeprefix(prefix) for name in required}


def doc_files():
    return staged_files() - {"openmt2001", "ffmpeg", "COMMIT", "OpenMT2001.desktop", "openmt2001.png"}


def installed_files():
    runtime = staged_files() - {"OpenMT2001.desktop", "openmt2001.png"}
    return ({"usr/lib/openmt2001/" + name for name in runtime}
            | {"usr/share/doc/openmt2001/" + name for name in doc_files()}
            | {"usr/bin/openmt2001", "usr/share/applications/openmt2001.desktop",
               "usr/share/icons/hicolor/256x256/apps/openmt2001.png",
               "usr/share/doc/openmt2001/copyright"})


def validate_entries(entries):
    """Check names, types, modes, ownership and the sole public executable link."""
    from package import parent_directories
    expected = installed_files()
    directories = parent_directories(expected)
    seen = set()
    files = set()
    for name, mode, user, group, link in entries:
        # dpkg-deb emits './'; RPM emits absolute names. Never accept traversal.
        name = name.removeprefix("./").removeprefix("/").rstrip("/")
        if name in ("", ".") and stat.S_ISDIR(mode):
            continue
        if name in seen:
            raise ValueError(f"Duplicate installed path: {name}")
        seen.add(name)
        if (user, group) != ("root", "root"):
            raise ValueError(f"Non-root package ownership: {name}")
        if stat.S_ISDIR(mode):
            if name not in directories or stat.S_IMODE(mode) != 0o755:
                raise ValueError(f"Unexpected installed directory: {name}")
            continue
        if name not in expected:
            raise ValueError(f"Unexpected installed file: {name}")
        files.add(name)
        if name == "usr/bin/openmt2001":
            if not stat.S_ISLNK(mode) or link != BIN_LINK:
                raise ValueError("Installed launcher must link to the bundled engine")
        else:
            executable = name in {"usr/lib/openmt2001/openmt2001", "usr/lib/openmt2001/ffmpeg"}
            if not stat.S_ISREG(mode) or stat.S_IMODE(mode) != (0o755 if executable else 0o644):
                raise ValueError(f"Unexpected installed file type or mode: {name}")
    if missing := expected - files:
        raise ValueError(f"Missing installed files: {sorted(missing)}")
    return files


def inspect_deb(path):
    fields = subprocess.check_output(["dpkg-deb", "--field", str(path), "Package", "Architecture",
                                      "Depends", "Recommends"], text=True)
    expected = {"Package: openmt2001", "Architecture: amd64", "Depends: " + DEB_DEPENDS,
                "Recommends: " + DEB_RECOMMENDS}
    if set(fields.strip().splitlines()) != expected:
        raise ValueError("Unexpected Debian package identity or dependencies")
    data = subprocess.check_output(["dpkg-deb", "--fsys-tarfile", str(path)])
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        members = archive.getmembers()
        entries = [(member.name, member.mode | (stat.S_IFDIR if member.isdir() else
                    stat.S_IFREG if member.isfile() else stat.S_IFLNK if member.issym() else 0),
                    member.uname or str(member.uid), member.gname or str(member.gid), member.linkname)
                   for member in members]
        if any(member.uid != 0 or member.gid != 0 for member in members):
            raise ValueError("Non-root numeric Debian ownership")
        files = validate_entries(entries)
        launcher = archive.extractfile("./usr/share/applications/openmt2001.desktop")
        if launcher is None or launcher.read().decode("utf-8") != DESKTOP:
            raise ValueError("Unexpected installed desktop launcher")
    print(f"{Path(path).name}: amd64, {len(files)} installed files, root:root")
    return files


def inspect_rpm(path):
    query = "%{NAME}\n%{ARCH}\n[%{FILENAMES}\t%{FILEMODES}\t%{FILEUSERNAME}\t%{FILEGROUPNAME}\t%{FILELINKTOS}\n]"
    output = subprocess.check_output(["rpm", "--query", "--package", "--queryformat", query, str(path)], text=True)
    lines = output.splitlines()
    if lines[:2] != ["openmt2001", "x86_64"]:
        raise ValueError("Unexpected RPM package identity or architecture")
    entries = []
    for line in lines[2:]:
        parts = line.split("\t")
        if len(parts) != 5:
            raise ValueError("Malformed RPM file metadata")
        name, mode, user, group, link = parts
        entries.append((name, int(mode), user, group, link))
    files = validate_entries(entries)
    requires = {line.strip() for line in subprocess.check_output(
        ["rpm", "-qp", "--requires", str(path)], text=True).splitlines()}
    if missing := rpm_capabilities(RPM_REQUIRES) - requires:
        raise ValueError(f"Missing RPM runtime requirements: {sorted(missing)}")
    # A distribution's own package name would make the RPM uninstallable elsewhere.
    if foreign := requires & FEDORA_ONLY_NAMES:
        raise ValueError(f"RPM requires distribution-specific package names: {sorted(foreign)}")
    print(f"{Path(path).name}: x86_64, {len(files)} installed files, root:root")
    return files
