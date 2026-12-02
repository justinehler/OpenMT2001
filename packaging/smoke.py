#!/usr/bin/env python3
"""Exercise a downloaded package without game files (Python 3 stdlib only).

All child commands use pipes, a package working directory, and fresh user/temp
directories. The write check covers the entire smoke workspace outside those
user directories, including content changes to existing package files. This is
a filesystem regression check, not an OS sandbox against arbitrary absolute
paths; use a disposable machine/container for downloaded executables.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import tarfile
import tempfile
import zipfile


TARGETS = ("linux-x86_64", "windows-x86_64", "macos-arm64")
# Every linked dependency is required, including audio. Add exceptions here
# only when the loader can actually start the executable without them.
ALLOWED_MISSING_LIBRARIES = frozenset()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def member_path(name):
    path = PurePosixPath(name)
    require(name and not path.is_absolute() and ".." not in path.parts
            and "\\" not in name and ":" not in name,
            "Unsafe archive path: " + name)
    return path


def extract_archive(archive, destination, target):
    """Reject links, special files and traversal before extracting anything."""
    base = "OpenMT2001.app" if target.startswith("macos-") else "openmt2001-" + target

    def validate(entries):
        seen = set()
        for name, regular in entries:
            path = member_path(name)
            # macOS archives carry the plain-text start guide beside the app bundle.
            beside_app = target.startswith("macos-") and path.parts == ("START HERE.txt",)
            require(path.parts and (path.parts[0] == base or beside_app), "Unexpected package root: " + name)
            require(path not in seen, "Duplicate archive member: " + name)
            require(regular, "Unsafe archive member type: " + name)
            seen.add(path)

    if target.startswith("windows-"):
        with zipfile.ZipFile(archive) as bundle:
            validate((m.filename, stat.S_IFMT(m.external_attr >> 16) in
                      (0, stat.S_IFREG, stat.S_IFDIR)) for m in bundle.infolist())
            bundle.extractall(destination)
    else:
        with tarfile.open(archive, "r:gz") as bundle:
            members = bundle.getmembers()
            validate((m.name, m.isfile() or m.isdir()) for m in members)
            # Supported on Python 3.8+; all members were checked above, and
            # destination is new, so no link can redirect an extraction.
            for member in members:
                bundle.extract(member, destination)
    package = destination / base
    require(package.is_dir(), "Missing package directory")
    return package


def snapshot(root, excluded=()):
    """List directories, links and files, hashing files to catch overwrites."""
    result = {}
    for path in sorted(root.rglob("*")):
        if any(path == entry or entry in path.parents for entry in excluded):
            continue
        info = path.lstat()
        kind = stat.S_IFMT(info.st_mode)
        if path.is_symlink():
            detail = os.readlink(path)
        elif stat.S_ISREG(info.st_mode):
            digest = hashlib.sha256()
            with path.open("rb") as source:
                for block in iter(lambda: source.read(1024 * 1024), b""):
                    digest.update(block)
            detail = (info.st_size, info.st_mtime_ns, digest.hexdigest())
        else:
            detail = None
        result[path.relative_to(root).as_posix()] = (kind, stat.S_IMODE(info.st_mode), detail)
    return result


def listing_diff(before, after):
    return [name for name in sorted(before.keys() | after.keys())
            if before.get(name) != after.get(name)]


def fresh_environment(home):
    home.mkdir()
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("OPENMT2001_") and key not in
           ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS")}
    for key, relative in {
        "HOME": ".", "USERPROFILE": ".", "XDG_CONFIG_HOME": "config",
        "XDG_DATA_HOME": "data", "XDG_CACHE_HOME": "cache",
        "XDG_STATE_HOME": "state", "XDG_RUNTIME_DIR": "runtime",
        "APPDATA": "appdata", "LOCALAPPDATA": "localappdata",
        "TMPDIR": "tmp", "TMP": "tmp", "TEMP": "tmp",
    }.items():
        directory = home / relative
        directory.mkdir(exist_ok=True)
        env[key] = str(directory)
    (home / "runtime").chmod(0o700)
    return env


def run(command, cwd, env):
    print("$ " + " ".join(str(arg) for arg in command), flush=True)
    result = subprocess.run([str(arg) for arg in command], cwd=cwd, env=env,
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True, errors="replace", timeout=30)
    print("exit:", result.returncode)
    for label, output in (("stdout", result.stdout), ("stderr", result.stderr)):
        if output.strip():
            print(label + ":\n" + output.rstrip())
    return result


def assert_version(result, commit):
    require(result.returncode == 0, "--version exited " + str(result.returncode))
    require(re.fullmatch(r"[0-9a-f]{40}", commit) is not None, "Invalid COMMIT file")
    require(any(line.startswith("OpenMT2001 ") and
                re.search(r"(?<![0-9a-f])" + commit + r"(?![0-9a-f])", line)
                for line in result.stdout.splitlines()), "Version output does not contain package COMMIT")


def assert_help(result):
    require(result.returncode == 0, "Help exited " + str(result.returncode))
    require(bool((result.stdout + result.stderr).strip()), "Empty help output")


def assert_headless_help(result):
    assert_help(result)
    require(re.search(r"\bheadless\b", result.stdout + result.stderr) is not None,
            "Missing headless subcommand help")


def assert_no_game(result):
    require(result.returncode > 0, "No-game startup did not fail cleanly (exit " + str(result.returncode) + ")")
    # Accept a single JSON object or JSON lines interspersed with diagnostics.
    objects = []
    for text in [result.stdout, *result.stdout.splitlines()]:
        try:
            objects.append(json.loads(text))
        except ValueError:
            pass
    require(any(isinstance(value, dict) and value.get("status") == "error"
                and isinstance(value.get("message"), str) and value["message"].strip()
                for value in objects), "No JSON error object with a non-empty message on stdout")


def assert_dependencies(result, allowed=ALLOWED_MISSING_LIBRARIES):
    require(result.returncode == 0, "ldd exited " + str(result.returncode))
    output = result.stdout + result.stderr
    missing = set(re.findall(r"^\s*(\S+)\s+=>\s+not found\s*$", output, re.MULTILINE))
    require(not missing - allowed, "Missing libraries: " + ", ".join(sorted(missing - allowed)))
    # Missing GLIBC symbol versions appear on stderr, not as '=> not found'.
    require(not re.search(r"\bnot found\b", "\n".join(
        line for line in output.splitlines() if not any(
            re.fullmatch(r"\s*" + re.escape(name) + r"\s+=>\s+not found\s*", line)
            for name in allowed))), "Loader reports an unavailable library or symbol version")
    require(bool(output.strip()), "Empty loader output")


def smoke(target, archive):
    rows = []

    def check(name, action):
        try:
            action()
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            rows.append((name, "FAIL", str(error)))
        else:
            rows.append((name, "PASS", ""))

    with tempfile.TemporaryDirectory(prefix="openmt-smoke-") as directory:
        root = Path(directory).resolve()
        extracted = root / "extracted"
        extracted.mkdir()
        package = extract_archive(archive, extracted, target)
        macos = target.startswith("macos-")
        binary = package / ("Contents/MacOS/openmt2001" if macos else
                            "openmt2001.exe" if target.startswith("windows-") else "openmt2001")
        resources = package / "Contents/Resources" if macos else package
        commit = (resources / "COMMIT").read_text(encoding="ascii").strip()
        homes = root / "users"
        homes.mkdir()
        source = root / "empty-source"
        source.mkdir()
        before = snapshot(root, (homes,))

        def engine(args, assertion, name):
            env = fresh_environment(homes / name)
            assertion(run([binary, *args], package, env))

        check("version + COMMIT", lambda: engine(["--version"], lambda r: assert_version(r, commit), "version"))
        check("help", lambda: engine(["--help"], assert_help, "help"))
        check("no-game JSON error", lambda: engine(
            ["--source", str(source), "--non-interactive"], assert_no_game, "no-game"))
        print("Headless: no real no-game self-test exists; checking subcommand help only.")
        check("headless help", lambda: engine(["headless", "--help"], assert_headless_help, "headless"))
        if target.startswith("linux-"):
            print("Allowed missing libraries:", ", ".join(sorted(ALLOWED_MISSING_LIBRARIES)) or "(none)")
            check("dynamic dependencies", lambda: assert_dependencies(
                run(["ldd", binary], package, fresh_environment(homes / "ldd"))))
        if macos:
            env = fresh_environment(homes / "signing")

            def signature():
                result = run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", package], package, env)
                require(result.returncode == 0, "codesign verification failed")

            check("macOS signature", signature)
            for command in (["spctl", "--assess", "--type", "execute", "-vv", package],
                            ["xattr", "-lr", package]):
                try:
                    run(command, package, env)
                except (OSError, subprocess.TimeoutExpired) as error:
                    print("Informational macOS check:", error)

        def unchanged():
            changes = listing_diff(before, snapshot(root, (homes,)))
            require(not changes, "Writes outside isolated user directories: " + ", ".join(changes))

        check("package/workspace unchanged", unchanged)

    print("\nCheck                         Result  Detail")
    for name, status, detail in rows:
        print(f"{name:29} {status:6}  {detail}")
    return 1 if any(status == "FAIL" for _, status, _ in rows) else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    try:
        return smoke(args.target, args.archive.resolve())
    except (OSError, ValueError, tarfile.TarError, zipfile.BadZipFile) as error:
        print("Check                         Result  Detail\narchive/layout                FAIL   " + str(error))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
