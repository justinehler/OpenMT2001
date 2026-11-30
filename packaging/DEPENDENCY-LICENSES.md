# Dependency notices

The reusable package workflow runs `dependency_licenses.py` with the same Rust
toolchain, `native` features and locked dependencies as its release build. It
filters Cargo metadata for the package target triple, starts at `openmt-game`,
and follows normal and build edges (including proc macros). Dev dependencies and
unrelated workspace packages are excluded. Build dependencies are retained
conservatively because generated code can contribute to the executable.

Each archive contains `licenses/dependencies-<target>.txt`; macOS places this
under `OpenMT2001.app/Contents/Resources`. The file records the target, lockfile
SHA256, crate names, versions, SPDX expressions, repositories, declared authors,
actual nested licence/copyright/notice/author files, and copyright-bearing
source comments and XML copyright elements. If a published crate omits licence
files, pinned standard SPDX texts accompany its declared authors and source
notices. An absent author field is reported explicitly rather than invented.
`Rust-runtime.html` preserves the complete standard library attribution document
distributed with the exact build toolchain, covering precompiled Rust runtime
code outside Cargo.lock. This upstream document also lists other target and
test dependencies; retaining it whole avoids losing any runtime attribution.
Lua's actual copyright grant remains in `Lua4.txt`. The separately distributed
FFmpeg executable retains its existing LGPL notices and source archive.

The allowlist is deliberately limited to 0BSD, Apache-2.0 (optionally with the
LLVM exception), BSD-2-Clause, BSD-3-Clause, CC0-1.0, ISC, MIT, MIT-CMU,
Unicode-3.0, Unlicense and Zlib. Both Cargo expressions and embedded SPDX
identifiers must pass; even a disallowed alternative in an OR expression fails.
Malformed, missing, custom and copyleft expressions fail the packaging job and
name the affected crates/files. Do not add an exception without a licence review.
Staging refuses missing notices or notices for a different target/lockfile;
archive inspection independently requires the dependency notice file.

## Source finding requiring review

With the current lockfile, all three target graphs declare permissive Cargo
licences. However, Linux's `wayland-protocols-plasma 0.3.12` declares MIT while
17 of its vendored `plasma-wayland-protocols/src/protocols/*.xml` files declare
`LGPL-2.1-or-later`, including `appmenu.xml`, `blur.xml`, `server-decoration.xml`
and `shadow.xml`. They are inputs to the crate's binding generator. Its vendored
`COPYING.LIB` contains LGPL 2.1. The source scan therefore **blocks Linux
packaging** pending review or a dependency change; LGPL has not been allowlisted.
Windows and macOS do not depend on this crate. This check intentionally makes
the source/manifest discrepancy visible instead of assuming the manifest
relicenses generated bindings.

Synthetic tests run with `python -m unittest discover -s packaging -p 'test_*.py'`.
To reproduce the real audit without compiling or launching the game:

```
python packaging/dependency_licenses.py --target linux-x86_64 --rust-toolchain 1.99.0
python packaging/dependency_licenses.py --target windows-x86_64 --rust-toolchain 1.99.0
python packaging/dependency_licenses.py --target macos-arm64 --rust-toolchain 1.99.0
```
