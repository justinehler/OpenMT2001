#!/usr/bin/env python3
"""Build native Debian/RPM installers from the validated portable Linux folder.

Requires Python 3.11+, dpkg-deb and rpmbuild. No root privileges are needed.
SOURCE_DATE_EPOCH defaults to the checked-out commit's timestamp.
"""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from linux_packages import (BIN_LINK, CACHE_UPDATE, DEB_DEPENDS, DEB_RECOMMENDS, DESKTOP,
                            HOMEPAGE, MAINTAINER, RPM_RECOMMENDS, RPM_REQUIRES,
                            doc_files, installed_files, staged_files)
from package import VERSION, build_version, check_linux_binaries, package_files, validate_tree


COPYRIGHT = """Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: OpenMT2001
Source: https://github.com/justinehler/OpenMT2001

Files: *
Copyright: 2026 Justin Ehler
License: MIT
 See /usr/share/doc/openmt2001/LICENSE for the full license text.
Comment: The engine is MIT licensed. Bundled components retain their licenses,
 recorded in THIRD_PARTY_NOTICES.md, licenses/dependencies-linux-x86_64.txt,
 licenses/Rust-runtime.html, licenses/NotoSans-OFL.txt,
 third_party/lua4/COPYRIGHT and licenses/ffmpeg/.
 All paths are relative to /usr/share/doc/openmt2001/.

Files: ffmpeg licenses/ffmpeg/*
Copyright: 2000-2026 FFmpeg developers
License: LGPL-2.1+
 See /usr/share/doc/openmt2001/licenses/ffmpeg/COPYING.LGPLv2.1.
Comment: Complete corresponding source, configure options and notices are in
 /usr/share/doc/openmt2001/licenses/ffmpeg/.

Files: third_party/lua4/*
Copyright: 1994-2000 TeCGraf, PUC-Rio
License: Lua-4.0
 See /usr/share/doc/openmt2001/third_party/lua4/COPYRIGHT.

Files: src/player_config/native/onboarding/fonts/*
Copyright: 2010, 2012-2020 Google Inc.
           2015-2020 Google LLC
License: OFL-1.1
 See /usr/share/doc/openmt2001/licenses/NotoSans-OFL.txt.
Comment: Noto Sans Regular and Bold, reduced to Latin characters, are compiled
 into the engine executable for the first-run setup window.
"""


RPM_COPYRIGHT = """OpenMT2001
Copyright (c) 2026 Justin Ehler. Engine license: MIT (see LICENSE).

Bundled components retain their own copyrights and licenses. See
THIRD_PARTY_NOTICES.md, licenses/dependencies-linux-x86_64.txt,
licenses/Rust-runtime.html and third_party/lua4/COPYRIGHT.
FFmpeg is copyright (c) 2000-2026 FFmpeg developers, LGPL-2.1-or-later;
see licenses/ffmpeg/COPYING.LGPLv2.1 and licenses/ffmpeg/ for complete
corresponding source, configure options and notices.
Noto Sans (Regular and Bold, reduced to Latin characters) is copyright
Google Inc. and Google LLC, SIL Open Font License 1.1; see
licenses/NotoSans-OFL.txt.

All paths above are relative to /usr/share/doc/openmt2001/.
RPM marks the copyright and license notices as license files.
"""


def build_identity(root, release):
    # The engine's own version: the release tag on a v* tag build, Cargo's otherwise.
    match = VERSION.fullmatch(build_version(root))
    if not re.fullmatch(r"[1-9][0-9]*", release):
        raise ValueError("Expected a positive numeric package release")
    # '~' sorts prereleases before the final version in both dpkg and RPM.
    native = match[1] + ("~" + match[2] if match[2] else "") + ("+" + match[3] if match[3] else "")
    epoch = int(os.environ.get("SOURCE_DATE_EPOCH") or subprocess.check_output(
        ["git", "-C", str(root), "show", "-s", "--format=%ct", "HEAD"], text=True).strip())
    if epoch < 0:
        raise ValueError("SOURCE_DATE_EPOCH must be nonnegative")
    return native, release, epoch


def write(path, contents, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(contents, encoding="utf-8")
    path.chmod(mode)


def populate(staged, payload):
    if staged.name != "openmt2001-linux-x86_64" or staged.is_symlink():
        raise ValueError("Expected the regular staged openmt2001-linux-x86_64 folder")
    required, allowed = package_files("linux-x86_64")
    # Reuse the portable package allowlist; never recursively copy arbitrary input.
    validate_tree(staged.parent, allowed, required)
    check_linux_binaries(staged / "openmt2001", staged / "ffmpeg")
    for name in sorted(staged_files() - {"OpenMT2001.desktop", "openmt2001.png"}):
        target = payload / "usr/lib/openmt2001" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(staged / name, target)
        target.chmod(0o755 if name in {"openmt2001", "ffmpeg"} else 0o644)
    for name in sorted(doc_files()):
        target = payload / "usr/share/doc/openmt2001" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(staged / name, target)
        target.chmod(0o644)
    write(payload / "usr/share/doc/openmt2001/copyright", COPYRIGHT)
    write(payload / "usr/share/applications/openmt2001.desktop", DESKTOP)
    icon = payload / "usr/share/icons/hicolor/256x256/apps/openmt2001.png"
    icon.parent.mkdir(parents=True)
    shutil.copyfile(staged / "openmt2001.png", icon)
    icon.chmod(0o644)
    (payload / "usr/bin").mkdir()
    (payload / "usr/bin/openmt2001").symlink_to(BIN_LINK)


def normalize(tree, epoch):
    for path in sorted(tree.rglob("*")):
        if path.is_dir():
            path.chmod(0o755)
        os.utime(path, (epoch, epoch), follow_symlinks=False)
    tree.chmod(0o755)
    os.utime(tree, (epoch, epoch))


def build_deb(payload, output, version, release, epoch, env):
    size = sum(path.stat().st_size for path in payload.rglob("*") if path.is_file() and not path.is_symlink())
    write(payload / "DEBIAN/control", f"""Package: openmt2001
Version: {version}-{release}
Section: games
Priority: optional
Architecture: amd64
Maintainer: {MAINTAINER}
Homepage: {HOMEPAGE}
Installed-Size: {(size + 1023) // 1024}
Depends: {DEB_DEPENDS}
Recommends: {DEB_RECOMMENDS}
Description: City-building engine for your own game files
 Build and manage a city using a modern open-source engine.
 Requires the player's own compatible game data; no game data is included.
""")
    # Desktop/icon packages normally own the directory triggers. These guarded
    # hooks also cover systems where those helper packages are installed later.
    for hook in ("postinst", "postrm"):
        write(payload / "DEBIAN" / hook, "#!/bin/sh\nset -e\n" + CACHE_UPDATE + "exit 0\n", 0o755)
    normalize(payload, epoch)
    subprocess.run(["dpkg-deb", "--root-owner-group", "--threads-max=1", "-Zxz", "--build",
                    str(payload), str(output)], check=True, env=env)
    shutil.rmtree(payload / "DEBIAN")


def build_rpm(payload, output, version, release, epoch, env, scratch):
    write(payload / "usr/share/doc/openmt2001/copyright", RPM_COPYRIGHT)
    top = scratch / "rpm"
    for directory in ("BUILD", "BUILDROOT", "RPMS", "SOURCES", "SPECS", "SRPMS"):
        (top / directory).mkdir(parents=True)
    # Explicit sorted entries avoid directory recursion and accidental inclusion
    # of builder files. Only directories owned by this application are packaged.
    from package import parent_directories
    owned_dirs = {name for name in parent_directories(installed_files()) if
                  name.startswith(("usr/lib/openmt2001", "usr/share/doc/openmt2001"))}
    files = [f'%dir "/{name}"' for name in sorted(owned_dirs)]
    for name in sorted(installed_files()):
        legal = name.startswith("usr/share/doc/openmt2001/licenses/") or name in {
            "usr/share/doc/openmt2001/copyright", "usr/share/doc/openmt2001/LICENSE",
            "usr/share/doc/openmt2001/THIRD_PARTY_NOTICES.md",
            "usr/share/doc/openmt2001/third_party/lua4/COPYRIGHT"}
        files.append(("%license " if legal else "") + f'"/{name}"')
    spec = f"""Name: openmt2001
Version: {version}
Release: {release}
Summary: City-building engine for your own game files
License: MIT AND LGPL-2.1-or-later AND OFL-1.1 AND LicenseRef-Bundled-Components
URL: {HOMEPAGE}
Packager: {MAINTAINER}
BuildArch: x86_64
Requires: {RPM_REQUIRES}
Recommends: {RPM_RECOMMENDS}

%description
Build and manage a city using a modern open-source engine.
Requires the player's own compatible game data; no game data is included.
See /usr/share/doc/openmt2001/ for all bundled component license notices.

%prep
%build
%install
# The validated payload is prepared by the Python builder.
cp -a "{payload}/." "%{{buildroot}}/"

%post
{CACHE_UPDATE}
%postun
{CACHE_UPDATE}
%files
%defattr(-,root,root,-)
{chr(10).join(files)}
"""
    write(top / "SPECS/openmt2001.spec", spec)
    normalize(payload, epoch)
    subprocess.run(["rpmbuild", "-bb", "--define", f"_topdir {top}",
                    "--define", "_buildhost openmt2001", "--define", "use_source_date_epoch_as_buildtime 1",
                    "--define", "clamp_mtime_to_source_date_epoch 1", "--define", "_build_id_links none",
                    "--define", "_binary_payload w9.gzdio", "--define", "__os_install_post %{nil}",
                    str(top / "SPECS/openmt2001.spec")], check=True, env=env)
    built = list((top / "RPMS/x86_64").glob("*.rpm"))
    if len(built) != 1:
        raise ValueError("Expected one binary RPM")
    shutil.copyfile(built[0], output)


def build(staged, output, root, release="1"):
    version, release, epoch = build_identity(root, release)
    env = dict(os.environ, SOURCE_DATE_EPOCH=str(epoch), TZ="UTC", LC_ALL="C", PYTHONHASHSEED="0")
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="openmt-linux-packages-") as temporary:
        scratch = Path(temporary)
        payload = scratch / "payload"
        populate(staged, payload)
        build_deb(payload, output / "openmt2001-linux-x86_64.deb", version, release, epoch, env)
        build_rpm(payload, output / "openmt2001-linux-x86_64.rpm", version, release, epoch, env, scratch)
    print(f"Built {version}-{release}, SOURCE_DATE_EPOCH={epoch}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("staged", type=Path, help="openmt2001-linux-x86_64 folder inside a clean staging directory")
    parser.add_argument("--output", type=Path, default=Path("dist"))
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--release", default="1")
    args = parser.parse_args()
    build(args.staged.resolve(), args.output.resolve(), args.root.resolve(), args.release)


if __name__ == "__main__":
    main()
