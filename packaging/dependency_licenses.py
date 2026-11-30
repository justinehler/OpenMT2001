#!/usr/bin/env python3
"""Collect locked, target-specific Cargo and vendored-source redistribution notices."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from package import TARGET_TRIPLES


STANDARD = Path(__file__).with_name("spdx")
PLASMA_REVIEW = json.loads(Path(__file__).with_name("plasma-license-exception.json").read_text(encoding="utf-8"))
ALLOWED = {"0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "CC0-1.0", "ISC", "MIT", "MIT-CMU",
           "Unicode-3.0", "Unlicense", "Zlib"}
NOTICE_NAME = re.compile(r"^(?:unlicense|licen[cs]e|copying|copyright|notice|authors)(?:$|[._-])", re.I)
COMMENTS = re.compile(r"/\*.*?\*/|<!--.*?-->|<copyright>.*?</copyright>|(?:(?:^[ \t]*//[^\n]*\n)+)", re.M | re.S)


def license_ids(expression):
    """Validate the whole SPDX expression, including legacy Cargo slash alternatives.

    All alternatives must be permissive. WITH is accepted only for the reviewed
    Apache/LLVM pair, never as a way to bypass the allowlist.
    """
    tokens = re.findall(r"[A-Za-z0-9.+-]+|[()/]", expression or "")
    if "".join(tokens) != re.sub(r"\s+", "", expression or ""):
        raise ValueError(f"Invalid licence expression: {expression!r}")
    position = 0
    ids = set()

    def group():
        nonlocal position
        if position == len(tokens):
            raise ValueError(f"Incomplete licence expression: {expression!r}")
        token = tokens[position]
        position += 1
        if token == "(":
            sequence()
            if position == len(tokens) or tokens[position] != ")":
                raise ValueError(f"Unbalanced licence expression: {expression!r}")
            position += 1
            return
        if token not in ALLOWED:
            raise ValueError(f"Licence is not on the permissive allowlist: {token}")
        ids.add(token)
        if position < len(tokens) and tokens[position] == "WITH":
            position += 1
            if token != "Apache-2.0" or position == len(tokens) or tokens[position] != "LLVM-exception":
                raise ValueError(f"Unapproved licence exception: {expression!r}")
            ids.add("LLVM-exception")
            position += 1

    def sequence():
        nonlocal position
        group()
        while position < len(tokens) and tokens[position] in ("AND", "OR", "/"):
            position += 1
            group()

    sequence()
    if position != len(tokens):
        raise ValueError(f"Invalid licence expression: {expression!r}")
    return sorted(ids)


def dependencies(metadata):
    """Start at the shipped game; exclude dev edges and unrelated workspace roots.

    Keep build dependencies and proc macros too: generated or inlined code may
    contribute to the binary, and their additional notices are harmless.
    Cargo's --filter-platform has already removed other target edges.
    """
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    pending = [p["id"] for p in packages.values() if p["name"] == "openmt-game" and p["id"] in metadata["workspace_members"]]
    if len(pending) != 1:
        raise ValueError("Expected one workspace openmt-game package")
    visited = set()
    while pending:
        current = pending.pop()
        if current in visited:
            continue
        visited.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] in (None, "build") for kind in dep["dep_kinds"]):
                pending.append(dep["pkg"])
    return sorted((packages[i] for i in visited), key=lambda p: (p["name"], p["version"], p["id"]))


def plasma_exception(crate, root):
    """A source-pinned distribution exception, accepted by the project owner on 2026-11-29 pending any later review.

    This never changes the SPDX allowlist or authorizes another crate/version.
    Full XML hashes pin the grants and copyrights as well as the licence IDs.
    """
    if crate["name"] != PLASMA_REVIEW["crate"]:
        return set()
    for field, expected in (("version", PLASMA_REVIEW["version"]),
                            ("license", PLASMA_REVIEW["cargo_license"]),
                            ("source", PLASMA_REVIEW["source"])):
        if crate.get(field) != expected:
            raise ValueError(f"Plasma licence exception requires renewed review: changed {field}")
    inputs = sorted(p.relative_to(root).as_posix()
                    for p in (root / "plasma-wayland-protocols/src/protocols").rglob("*.xml"))
    if inputs != PLASMA_REVIEW["xml_inputs"]:
        raise ValueError("Plasma licence exception requires renewed review: changed XML input list")
    expected = dict(PLASMA_REVIEW["lgpl_xml_sha256"])
    expected[PLASMA_REVIEW["license_file"]] = PLASMA_REVIEW["license_sha256"]
    for relative, digest in expected.items():
        path = root / relative
        if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Plasma licence exception requires renewed review: changed {relative}")
        if relative in PLASMA_REVIEW["lgpl_xml_sha256"]:
            expressions = re.findall(r"SPDX-License-Identifier:[ \t]*([^\n]+)", path.read_text(encoding="utf-8"))
            if expressions != ["LGPL-2.1-or-later"]:
                raise ValueError(f"Plasma licence exception requires renewed review: changed licence in {relative}")
    return set(expected)


def source_notices(crate):
    root = Path(crate["manifest_path"]).parent.resolve()
    exceptions = plasma_exception(crate, root)
    files = {p for p in root.rglob("*") if p.is_file() and NOTICE_NAME.match(p.name)}
    has_license = any(re.match(r"^(?:unlicense|licen[cs]e|copying)(?:$|[._-])", p.name, re.I) for p in files)
    if crate.get("license_file"):
        declared = (root / crate["license_file"]).resolve()
        if not declared.is_relative_to(root) or not declared.is_file():
            raise ValueError(f"Invalid or missing license_file for {crate['name']}")
        files.add(declared)
        has_license = True
    sections = []
    for path in sorted(files):
        text = path.read_text(encoding="utf-8")
        if not text.strip():
            raise ValueError(f"Empty notice: {path}")
        relative = path.relative_to(root).as_posix()
        sections.append((relative, f"--- {relative} ---\n{text}"))
    # Some vendored C/header/XML files carry the complete permission grant only
    # in source comments. Preserve those blocks as well as standalone notices.
    headers = set()
    for path in sorted(root.rglob("*")):
        if not path.is_file() or path in files or path.suffix.lower() not in {".rs", ".c", ".h", ".cpp", ".hpp", ".m", ".mm", ".xml"}:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for match in COMMENTS.finditer(text):
            block = match.group()
            relative = path.relative_to(root).as_posix()
            if re.search(r"copyright|SPDX-License-Identifier", block, re.I) and (block not in headers or relative in exceptions):
                headers.add(block)
                sections.append((relative, f"--- {relative} (source notice) ---\n{block}"))
    failures = []
    for relative, section in sections:
        # Vendored sources can carry an entire copyleft grant without an SPDX
        # identifier, even when the enclosing crate's manifest says MIT.
        if relative not in exceptions and re.search(r"GNU\s+(?:(?:LESSER|AFFERO)\s+)?GENERAL\s+PUBLIC\s+LICENSE|Mozilla\s+Public\s+License", section, re.I):
            failures.append(f"{section.splitlines()[0]}: copyleft licence text requires review")
        for expression in re.findall(r"SPDX-License-Identifier:[ \t]*([^\n]+)", section):
            expression = expression.strip().removesuffix("*/").strip()
            if relative in exceptions and expression == "LGPL-2.1-or-later":
                continue
            try:
                license_ids(expression)
            except ValueError as error:
                failures.append(f"{section.splitlines()[0]}: {error}")
    if failures:
        raise ValueError("Source licence review required:\n" + "\n".join(failures))
    if exceptions:
        sections.append(("", "Narrow source licence exception, accepted by the project owner on 2026-11-29 pending any later review: "
                         "the pinned Plasma XML inputs are LGPL-2.1-or-later; the Cargo manifest declares MIT.\n"
                         f"Corresponding source: https://crates.io/crates/wayland-protocols-plasma/{crate['version']} "
                         "(crate source archive) and https://github.com/justinehler/OpenMT2001 "
                         "(integration source; build revision is in COMMIT).\n"))
    return has_license, [text for _, text in sections]


def render(metadata, root, target, lock_digest):
    crates = dependencies(metadata)
    approved = {}
    collected = {}
    failures = []
    for crate in crates:
        try:
            approved[crate["id"]] = license_ids(crate.get("license"))
            if crate["id"] not in metadata["workspace_members"]:
                collected[crate["id"]] = source_notices(crate)
        except ValueError as error:
            failures.append(f"{crate['name']} {crate['version']}: {error}")
    if failures:
        raise ValueError("Dependency licence review required:\n" + "\n".join(failures))
    parts = [f"OpenMT2001 dependency notices\nTarget: {TARGET_TRIPLES[target]}\nCargo.lock SHA256: {lock_digest}\nFeatures: native\n",
             "Includes normal, build and proc-macro dependencies reachable from openmt-game.\n"
             "Workspace packages use the accompanying OpenMT2001.txt. Lua4.txt covers the vendored Lua runtime.\n"
             "System libraries supplied by the operating system and the separate FFmpeg executable are outside the Cargo graph.\n"]
    for crate in crates:
        if crate["id"] in metadata["workspace_members"]:
            continue
        authors = "; ".join(crate.get("authors", [])) or "Not declared in the published crate metadata"
        parts.append(f"\n{'=' * 78}\n{crate['name']} {crate['version']}\n"
                     f"Licence expression: {crate['license']}\nRepository: {crate.get('repository') or 'Not declared'}\n"
                     f"Authors: {authors}\n")
        has_files, notices = collected[crate["id"]]
        parts.extend(notices)
        if not has_files:
            parts.append("No standalone licence file in the published crate; standard SPDX text follows.\n")
            for identifier in approved[crate["id"]]:
                parts.append(f"--- SPDX {identifier} ---\n" + (STANDARD / f"{identifier}.txt").read_text(encoding="utf-8"))
    return "\n".join(parts)


def generate(root, target, toolchain=None):
    cargo = ["cargo"] + ([f"+{toolchain}"] if toolchain else [])
    rustc = ["rustc"] + ([f"+{toolchain}"] if toolchain else [])
    output = root / "_dependency-licenses" / f"dependencies-{target}.txt"
    output.unlink(missing_ok=True)
    digest = hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest()
    result = subprocess.run(cargo + ["metadata", "--locked", "--format-version", "1", "--features", "native",
                                    "--filter-platform", TARGET_TRIPLES[target]], cwd=root, check=True, capture_output=True, text=True)
    contents = render(json.loads(result.stdout), root, target, digest)
    # rustc distributes this complete notice document even with --profile minimal.
    # It covers precompiled std/compiler-builtins, which are outside Cargo.lock.
    sysroot = subprocess.run(rustc + ["--print", "sysroot"], cwd=root, check=True, capture_output=True, text=True)
    runtime = (Path(sysroot.stdout.strip()) / "share/doc/rust/COPYRIGHT-library.html").read_text(encoding="utf-8")
    if not runtime.strip():
        raise ValueError("Rust standard library notices are empty")
    if hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest() != digest:
        raise ValueError("Cargo.lock changed while collecting notices")
    output.parent.mkdir(exist_ok=True)
    temporary = output.with_suffix(".tmp")
    temporary.write_text(contents, encoding="utf-8")
    temporary.replace(output)
    runtime_output = output.parent / "Rust-runtime.html"
    temporary = runtime_output.with_suffix(".tmp")
    temporary.write_text(runtime, encoding="utf-8")
    temporary.replace(runtime_output)
    print(f"Wrote {output.name} ({len(contents)} characters)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGET_TRIPLES, required=True)
    parser.add_argument("--rust-toolchain")
    args = parser.parse_args()
    try:
        generate(Path.cwd(), args.target, args.rust_toolchain)
    except (ValueError, OSError) as error:
        parser.exit(1, f"{error}\n")
    except subprocess.CalledProcessError as error:
        parser.exit(1, error.stderr or str(error))


if __name__ == "__main__":
    main()
