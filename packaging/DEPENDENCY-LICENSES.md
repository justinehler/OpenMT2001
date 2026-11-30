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
name the affected crates/files, apart from the single source-pinned exception below.
Do not broaden that exception or the allowlist without a licence review.
Staging refuses missing notices or notices for a different target/lockfile;
archive inspection independently requires the dependency notice file.

## Narrow Plasma exception accepted by the project owner

With the current lockfile, all three target graphs declare permissive Cargo
licences. However, Linux's `wayland-protocols-plasma 0.3.12` declares MIT while
17 of its vendored `plasma-wayland-protocols/src/protocols/*.xml` files declare
`LGPL-2.1-or-later`, including `appmenu.xml`, `blur.xml`, `server-decoration.xml`
and `shadow.xml`. They are inputs to the crate's binding generator. Its vendored
`COPYING.LIB` contains LGPL 2.1. These inputs were already in shipped binaries;
the project owner accepted this exception on 2026-11-29, pending any later
review, on the basis that the engine is fully open source and can be rebuilt
with a modified copy. This is a distribution exception, not a conclusion
that the manifest relicenses generated bindings. LGPL has not been added to the
general allowlist. Windows and macOS do not depend on this crate.

`plasma-license-exception.json` pins this one crate's name, version `0.3.12`,
registry source and declared MIT licence, the complete 30-file XML input list,
SHA256s of exactly the 17 LGPL XML inputs, and the exact `COPYING.LIB` SHA256.
A version, source, file-list, licence-text or copyright change fails packaging
again. The bypass applies only to those exact source files; another crate, a
new copyleft file or another SPDX identifier remains subject to the normal gate.

The Linux dependency notice includes the complete LGPL 2.1 grant from
`COPYING.LIB`, each of the 17 XML files' own copyright/licence notices (including
identical notices in distinct files), and these corresponding-source locations:
https://crates.io/crates/wayland-protocols-plasma/0.3.12 for the unmodified crate
source, plus https://github.com/justinehler/OpenMT2001 for its integration.
The package's `COMMIT` identifies the integration revision.

### winit feature investigation

The locked `winit 0.30.13` makes `wayland-protocols-plasma` an unconditional member
of its `wayland` feature. `wayland-dlopen` only changes library loading;
disabling any `wayland-csd-adwaita*` decoration feature does not remove Plasma.
Its Wayland backend imports Plasma's blur bindings. There is no feature-only
configuration that retains winit's Wayland support without that crate. An X11-only
configuration can omit both Wayland and Plasma by disabling default features and
selecting `rwh_06,x11`; that would remove Wayland support. No winit or Cargo
feature settings were changed here.

Synthetic tests run with `python -m unittest discover -s packaging -p 'test_*.py'`.
To reproduce the real audit without compiling or launching the game:

```
python packaging/dependency_licenses.py --target linux-x86_64 --rust-toolchain 1.99.0
python packaging/dependency_licenses.py --target windows-x86_64 --rust-toolchain 1.99.0
python packaging/dependency_licenses.py --target macos-arm64 --rust-toolchain 1.99.0
```
