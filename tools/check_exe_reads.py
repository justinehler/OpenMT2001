#!/usr/bin/env python3
"""Fail when a change adds a fixed-address read of the player's executable
outside the named game-data layer (docs/game-data-layers.md).

An address is only right for the build it was taken from, so code that reads one
where it needs the value breaks every other game version. This counts, per file,
the calls that read the executable by position, including calls to local helpers
and closures that pass an address on to such a read, and compares the counts
with .github/exe-read-baseline. The baseline may only shrink.

    python3 tools/check_exe_reads.py            # check the working tree
    python3 tools/check_exe_reads.py --update   # record removed reads

This reads source text only: it needs neither a build nor any game files.
"""
import argparse
from collections import Counter
import os
from pathlib import Path
import re
import subprocess
import sys

BASELINE = ".github/exe-read-baseline"
ROOTS = ("src", "crates", "build.rs")
# The extractors and the PE facade they use. Everything else is a consumer.
LAYER = ("src/executable/", "src/game_data/", "src/game_data.rs", "src/pe/", "src/pe.rs")

# Every way into the file's bytes by position. `at` is only defined by PeImage
# and RawPe; a new unrelated method of that name would be counted too.
READ = re.compile(
    r"""\.\s*(?:at|f32_at|file_at|file_offset|file_bytes|located_family)\s*\(
      | \b(?:PeImage|RawPe)(?:\s*::\s*<[^>]*>)?\s*::\s*
            (?:at|f32_at|file_at|file_offset|file_bytes|located_family)\b
      | (?<!fn\s)\b(?:name_at|integer_cap_f32|process_allocation)\s*\(
      | \bCanonicalSpan\s*\{
    """,
    re.VERBOSE,
)

LITERAL = re.compile(
    r"""//[^\n]*
      | /\*
      | \b[bc]?r(?P<hashes>\#*)".*?"(?P=hashes)
      | (?:\b[bc])?"(?:\\.|[^"\\])*"
      | (?:\bb)?'(?:\\(?:u\{[^}]*\}|x..|.)|[^\\'\n])'
    """,
    re.VERBOSE | re.DOTALL,
)


def blank(text):
    return re.sub(r"[^\n]", " ", text)


def strip(source):
    """Blank comments, strings and characters, keeping offsets and lines."""
    out, done = [], 0
    while match := LITERAL.search(source, done):
        end = match.end()
        if match.group() == "/*":  # Block comments nest.
            depth = 1
            for edge in re.compile(r"/\*|\*/").finditer(source, end):
                depth += 1 if edge.group() == "/*" else -1
                end = edge.end()
                if not depth:
                    break
            else:
                end = len(source)
        out += [source[done : match.start()], blank(source[match.start() : end])]
        done = end
    out.append(source[done:])
    return "".join(out)


def closing(code, start):
    """Offset just past the bracket that closes the one at `start`."""
    depth = 0
    for match in re.compile(r"[(\[{}\])]").finditer(code, start):
        depth += 1 if match.group() in "([{" else -1
        if not depth:
            return match.end()
    return len(code)


def end_of_item(code, start, comma_ends):
    """Offset past the item, statement, field or arm that begins at `start`."""
    at = start
    for match in re.compile(r"[(\[{};,)\]]").finditer(code, start):
        if match.start() < at:
            continue
        token = match.group()
        if token in "([":
            at = closing(code, match.start())
        elif token == "{":
            return closing(code, match.start())
        elif token == ";" or (token == "," and comma_ends):
            return match.end()
        elif token in ")]}":
            return match.start()
    return len(code)


def without_tests(source):
    """Stripped source with test-only items blanked out."""
    code = strip(source)
    position = 0
    attribute = re.compile(r"#(!?)\s*\[")
    while match := attribute.search(code, position):
        end = closing(code, match.end() - 1)
        position = end
        body = re.sub(r"\s", "", source[match.end() : end - 1])
        test_only = (
            body == "test"
            or body == "cfg(test)"
            or body == 'cfg(any(test,feature="test-support"))'
            or (body.startswith("cfg(all(") and re.search(r"[(,]test[,)]", body) and "not(" not in body)
        )
        if not test_only:
            continue
        if match.group(1):  # `#![cfg(test)]` covers the whole file.
            return blank(code)
        item = end
        while following := re.compile(r"\s*#\s*\[").match(code, item):
            item = closing(code, following.end() - 1)
        is_item = re.compile(
            r"\s*(?:pub(?:\s*\([^)]*\))?\s+)?"
            r"(?:fn|mod|impl|struct|enum|trait|use|static|const|type|unsafe|async|extern|let|macro_rules)\b"
        ).match(code, item)
        stop = end_of_item(code, item, comma_ends=not is_item)
        code = code[: match.start()] + blank(code[match.start() : stop]) + code[stop:]
        position = stop
    return code


def address_parameters(parameters):
    """Parameters that could carry an address: integers, or untyped in closures."""
    return [
        name
        for name, kind in re.findall(r"\b([a-z_]\w*)\s*(?::(?!:)\s*([^,]+))?(?=,|:(?!:)|$)", parameters.strip())
        if name not in ("self", "mut", "_") and kind.strip() in ("", "u32", "usize", "u64", "UserVa")
    ]


def definitions(code):
    """(name, is_public, is_method, parameters, body start, body end) of fns and closures."""
    for match in re.finditer(r"fn\s+(\w+)\s*(?:<[^(]*>)?\s*\(", code):
        parameters_end = closing(code, match.end() - 1)
        body = re.compile(r"[{;]").search(code, parameters_end)
        if not body or body.group() == ";":
            continue
        before = code[max(0, match.start() - 40) : match.start()]
        public = bool(re.search(r"\bpub(?:\s*\([^)]*\))?\s+(?:const\s+)?$", before))
        parameters = code[match.end() : parameters_end - 1]
        method = bool(re.match(r"\s*(?:&\s*(?:'\w+\s+)?)?(?:mut\s+)?self\b", parameters))
        yield match.group(1), public, method, address_parameters(parameters), body.start(), closing(code, body.start())
    for match in re.finditer(r"let\s+(?:mut\s+)?(\w+)\s*=\s*(?:move\s*)?\|([^|]*)\|", code):
        end = end_of_item(code, match.end(), comma_ends=False)
        yield match.group(1), False, False, address_parameters(match.group(2)), match.end(), end


def calls(code, name, method=False):
    """Calls of a helper by name (not its definition). Only a method is called
    with a dot: `cells.word(..)` is not a call of a function named `word`."""
    if name not in code:
        return
    # The name leads the pattern so that the search can skip to it quickly.
    for match in re.finditer(rf"{name}\s*(?:::\s*<[^>]*>\s*)?\(", code):
        before = code[max(0, match.start() - 3) : match.start()]
        if before != "fn " and not re.search(r"\w$" if method else r"[\w.]$", before):
            yield match


def helpers(code):
    """Local fns and closures whose own parameter becomes a read's address."""
    found = {}
    candidates = list(definitions(code))
    while True:
        # A read method takes the address first. A helper that wraps one, and
        # may be wrapped in turn, often takes the image before it.
        readers = [r"\.\s*(?:at|f32_at|file_offset|located_family)\s*\(\s*"]
        readers += [
            rf"{'' if method else '(?<![.])'}(?<!fn )\b{name}\s*\(\s*(?:&?\s*[\w.]+\s*,\s*)??"
            for name, (_, method) in found.items()
        ]
        reader = "|".join(readers)
        added = False
        for name, public, method, parameters, start, end in candidates:
            if name in found or not parameters:
                continue
            # An offset may be added to the address, but it must begin with the
            # parameter itself: an index scaled onto a fixed base is not new.
            forwarded = rf"(?:{reader})(?:{'|'.join(parameters)})\b(?!\s*[(.:*])"
            if re.search(forwarded, code[start:end]):
                found[name] = (public, method)
                added = True
        if not added:
            return found


def is_test_file(path):
    *folders, name = path.split("/")
    return any(f in ("tests", "benches", "examples") or f.endswith("_tests") for f in folders) or bool(
        re.search(r"(?:^|_)(?:tests?|test_support|testing)\.rs$", name)
    )


def scan(sources):
    """{path: sorted line numbers of its reads} for {path: source text}."""
    codes = {
        path: without_tests(text)
        for path, text in sources.items()
        if not path.startswith(LAYER) and not is_test_file(path)
    }
    local = {path: helpers(code) for path, code in codes.items()}
    # A public helper is also counted where another file names it through its
    # module, by path or by import.
    shared = []
    for path, found in local.items():
        parts = path.removesuffix(".rs").split("/")
        module = parts[-2] if parts[-1] == "mod" else parts[-1]
        shared += [(path, module, name) for name, (public, method) in found.items() if public and not method]
    result = {}
    for path, code in codes.items():
        offsets = {m.start() for m in READ.finditer(code)}
        for name, (_, method) in local[path].items():
            offsets |= {m.start() for m in calls(code, name, method)}
        for home, module, name in shared:
            if home == path:
                continue
            imported = re.search(rf"\buse\b[^;]*\b{module}\s*::\s*(?:{name}\b|\{{[^;]*\b{name}\b)", code)
            for match in calls(code, name):
                if imported or re.search(rf"\b{module}\s*::\s*$", code[: match.start()]):
                    offsets.add(match.start())
        if offsets:
            result[path] = sorted(code.count("\n", 0, offset) + 1 for offset in offsets)
    return result


def read_tree(root):
    paths = []
    for top in ROOTS:
        if (root / top).is_file():
            paths.append(root / top)
        for folder, directories, files in os.walk(root / top):
            directories[:] = [d for d in directories if d != "target"]
            paths += [Path(folder, name) for name in files if name.endswith(".rs")]
    return {p.relative_to(root).as_posix(): p.read_text(encoding="utf-8") for p in sorted(paths)}


def read_baseline(path):
    entries = {}
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                count, name = line.split(maxsplit=1)
                entries[name] = int(count)
    return entries


def write_baseline(path, entries):
    lines = [
        "# Fixed-address reads of the executable outside the named game-data layer,",
        "# counted per file by tools/check_exe_reads.py (docs/game-data-layers.md).",
        "# Entries only shrink: do not add or raise one to make a change pass.",
    ]
    lines += [f"{count} {name}" for name, count in sorted(entries.items())]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def git(root, *arguments):
    run = subprocess.run(["git", "-C", str(root), *arguments], capture_output=True, text=True, encoding="utf-8")
    return run.stdout if run.returncode == 0 else None


def new_lines(root, base, path, source, lines):
    """The reads whose source line the base revision did not have."""
    before = git(root, "show", f"{base}:{path}") if base else None
    if before is None:
        return lines
    old_lines = before.split("\n")
    unmatched = Counter(old_lines[n - 1].strip() for n in scan({path: before}).get(path, []))
    text = source.split("\n")
    added = []
    for number in lines:
        line = text[number - 1].strip()
        if unmatched[line]:
            unmatched[line] -= 1
        else:
            added.append(number)
    # A helper shared from another file is invisible in one file's old copy.
    return added or lines


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--base", help="revision used to point at the new lines")
    parser.add_argument("--update", action="store_true", help="lower the baseline; never raises it")
    options = parser.parse_args(arguments)
    root = options.root.resolve()
    sources = read_tree(root)
    if not sources:
        print(f"no Rust sources under {root}", file=sys.stderr)
        return 2
    found = scan(sources)
    baseline_path = root / BASELINE
    baseline = read_baseline(baseline_path)

    if options.update:
        kept = {name: min(count, len(found[name])) for name, count in baseline.items() if name in found}
        if not baseline_path.exists():
            kept = {name: len(lines) for name, lines in found.items()}
        write_baseline(baseline_path, kept)
        baseline = kept

    grown = {p: lines for p, lines in found.items() if len(lines) > baseline.get(p, 0)}
    stale = {p: count for p, count in baseline.items() if len(found.get(p, [])) < count}
    annotate = os.environ.get("GITHUB_ACTIONS") == "true"

    def report(path, line, message, level="error"):
        if annotate:
            print(f"::{level} file={path},line={line}::{message}")
        print(f"{path}:{line}: {message}")

    base = options.base
    if grown and not base:
        # A pull request's merge commit has the target branch as first parent.
        merge = git(root, "rev-parse", "--verify", "-q", "HEAD^2")
        base = "HEAD^1" if merge else (git(root, "merge-base", "HEAD", "origin/main") or "HEAD^1").strip()
    for path, lines in sorted(grown.items()):
        count = f"{len(lines)} here, baseline allows {baseline.get(path, 0)}"
        for line in new_lines(root, base, path, sources[path], lines):
            report(path, line, f"fixed-address read of the executable outside the game-data layer ({count})")
    for path, count in sorted(stale.items()):
        now = len(found.get(path, []))
        message = f"stale entry: {path} is listed with {count} reads but has {now}"
        report(BASELINE, 1, message, "warning")

    if grown:
        print(
            "\nDo not read the executable by address where the value is used: another game\n"
            "version keeps it somewhere else. Add a named item to the game-data layer\n"
            "(src/game_data/ for the type, src/executable/ for the extractor that locates\n"
            "it by structure) and ask for it by key. See docs/game-data-layers.md, and\n"
            f"do not raise {BASELINE}. If reads only moved between files, move their\n"
            "baseline count with them and say so in the pull request."
        )
    if stale:
        print("\nReads were removed. Record that: python3 tools/check_exe_reads.py --update")
    if grown:
        return 1
    print(f"no new fixed-address executable reads ({sum(baseline.values())} left in {len(baseline)} files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
