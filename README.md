<p align="center">
  <h1 align="center">OpenMT2001</h1>
</p>

<h3 align="center">An open-source re-implementation of <em>Monopoly Tycoon</em> (2001), a business simulation game about building and managing a city-scale commercial empire.</h3>

---

# 1. Introduction

**OpenMT2001** is an open-source re-implementation of *Monopoly Tycoon* (2001). The gameplay revolves around buying city blocks, constructing businesses and apartments, setting prices, managing utilities and inventory, and competing against rival tycoons for control of the city. Players build their fortunes by balancing rent, customer demand, property ownership, auctions, and monopolies across a living urban economy.

*Monopoly Tycoon* was developed by Deep Red Games and published by Infogrames. OpenMT2001 aims to preserve and extend the original game by providing a modern, portable engine, documented file formats, improved tooling, and support for current platforms while remaining compatible with legally owned copies of the original game data.

The Rust engine source is available here. It is an incomplete reimplementation:
rendering, menus, business management, opponents, audio and save continuation
are implemented, but complete campaign, tutorial and audiovisual fidelity are
still being verified. There is no finished release or guarantee of whole-game
equivalence.

---

# 2. Playing the game

OpenMT2001 requires player-supplied Monopoly Tycoon files, preferably v1.4.
No original executable, assets, scenarios or saves are distributed here. The engine reads the supplied executable as data; it does
not launch it.

## Nightly alpha builds

Untested alpha downloads of `main` for macOS (Apple Silicon), Windows x86_64
and Linux x86_64 are published at the
[`nightly` pre-release](https://github.com/justinehler/OpenMT2001/releases/tag/nightly).
They include the engine and a minimal LGPL FFmpeg decoder. You need your own
installed game folder, disc/copy or ISO; an optional patch must also be yours.
Versions 1.0, 1.2, 1.3 and 1.4 use the engine's 1.4 rules; 1.4 is preferred.

### Which file should I download?

| Platform | Recommended file | Portable alternative | First launch |
| --- | --- | --- | --- |
| Linux x86_64 | `openmt2001-linux-x86_64.AppImage` | `openmt2001-linux-x86_64.tar.gz` | No install: make executable if the file manager asks, then double-click. |
| Windows x86_64 | `openmt2001-windows-x86_64-setup.exe` | `openmt2001-windows-x86_64.zip` | Per-user installer, no admin. Unsigned: SmartScreen **More info > Run anyway** for a download you trust. |
| macOS Apple Silicon | `openmt2001-macos-arm64.dmg` (when available) | `openmt2001-macos-arm64.tar.gz` | Open DMG, drag to Applications. Signed and notarized when signing secrets were present; otherwise unsigned: **Open Anyway**. |

Linux packages: `openmt2001-linux-x86_64.deb` for Ubuntu/Debian/Mint, or
`openmt2001-linux-x86_64.rpm` for Fedora/openSUSE. Download `SHA256SUMS` too;
it covers every release file. The macOS DMG is optional and may be absent;
use the macOS tarball when no DMG is listed.

macOS apps are signed and notarized by the developer's Apple account when built
by the nightly workflow with its signing secrets present. Builds from forks are
ad-hoc sealed only unless configured with their own Apple signing credentials.
Without those credentials, use **System Settings > Privacy & Security > Open
Anyway** for a download you trust. Windows downloads are unsigned.

Read the included `START HERE.txt`. The first desktop launch opens setup.
For a portable archive, extract the whole download and keep
FFmpeg with the engine. A first terminal launch on Linux needs
`./openmt2001 --setup`. Linux needs ALSA, xkbcommon, an XDG Desktop Portal
backend and zenity.

The first desktop launch asks for your game source and optional patch. Saved
paths are reused; missing saved files reopen setup. See the
[alpha tester guide](docs/ALPHA.md) for checksum verification, macOS damaged-app
recovery, Linux requirements, data locations, command-line options and safe bug
reports. Fresh-download launches of the published Windows and Mac archives
have not yet been verified on a stranger's machine.

### macOS application

Open the DMG and drag `OpenMT2001.app` to Applications, then double-click it
in Finder. For the portable tarball, extract the app and move it to a location
of your choice (such as `~/Applications`). No Terminal window is
needed. The app runs natively on Apple Silicon; its metadata records the
minimum macOS version required by the packaged engine and decoder.

Finder starts the app without a shell and with a minimal PATH. Startup errors,
native messages and panic output are saved to
`~/Library/Logs/OpenMT2001/openmt2001.log`. In Finder, choose **Go → Go to
Folder** and paste `~/Library/Logs/OpenMT2001` to find it. Logs append across
launches; on a launch after 8 MiB, the old log becomes `openmt2001.previous.log`.
Fatal startup errors from Finder also show a dialog; the same error is written
to the log first. Terminal and explicit-path launches use their output stream
without dialogs. Profiles, saves and engine settings use `~/Library/Application Support/OpenMT2001`; Alt+F5 screenshots
are saved in its `screenshots` folder. The app never needs to write inside
its bundle. Allow local-network access when using multiplayer; it is used
to discover and connect to other players.

## Engine preferences

Open Settings from the main menu or Options during play, then press **F10**.
Use Up/Down and Left/Right, or click a row. F10 or Esc saves changed preferences;
restart the game to apply them. Original remains the default. Window size and
windowed/borderless mode are separate from the render preset; borderless uses
the desktop size. The original game's options screens remain unchanged.

For normal launches, engine precedence is **command line > engine fields in
per-user config.json > profile-root engine.ini > Original defaults**. A preset
chooses a render baseline before that layer's individual fields apply. A changed
F10 visit saves a complete engine snapshot in the shared JSON file, preserving
legacy engine.ini, game paths and unknown JSON fields. An explicit Original reset
saves defaults so legacy Enhanced preferences do not return. Unchanged visits
write nothing; command-line overrides are temporary and never copied by F10.

An explicit `--profile-dir`, or a complete set of all five game-path flags
(`--assets`, `--scene-root`, `--executable`, `--intro-map`, `--language`), isolates
engine settings: **command line > that profile's engine.ini > Original defaults**.
These runs never locate, read or write per-user JSON for engine preferences;
F10 saves only the selected profile's engine.ini, as before. A complete set of
path flags also bypasses saved game paths, following the setup rules above.

Bad, future-version or unreadable engine JSON, or an unavailable config directory,
produces a warning on stderr and falls back to engine.ini/Original without
blocking engine startup. F10 refuses to overwrite an invalid shared file and
keeps edits available for retry. `--window-size WIDTHxHEIGHT` and
`--window-mode windowed|borderless` override the saved window choices for one run.

## Running a source build

Build the native game and run it with explicit paths:

```sh
cargo build --locked --release --features native --bin game
cargo run --locked --release --features native --bin game -- \
  --menu \
  --assets "/path/to/extracted/installer" \
  --scene-root "/path/to/game/max" \
  --executable "/path/to/v1.4/mc.exe" \
  --intro-map "/path/to/v1.4/scripts/MAPS/intromap.lua" \
  --language "/path/to/v1.4/language/usa" \
  --save-dir "/path/to/original/save/imports" \
  --profile-dir "/path/to/writable/openmt2001-data"
```

These paths refer to separate parts of the supplied game data. The assets
directory contains Standard/, scripts/ and parameters/; the scene directory
contains archive.DIR, archive.bin and BuildEditorModels/BuildFile.dat.
Preserve original files and use a separate writable profile directory.
Modern saves include engine-specific runtime extensions; compatibility with
loading those saves in the original executable is not established.

For source builds, place FFmpeg beside the game, install it on PATH, or
specify --ffmpeg /path/to/ffmpeg for original
movie and compressed audio decoding. --menu skips the opening presentation.
The intro backdrop follows the original script and live process performance by
default. `--intro-quality low|medium|high` optionally caps that performance at
0, 1 or 2; the script still chooses the hour and camera track.
Run the game with --help for the complete argument list.
Restart the game after connecting or configuring an audio output if it started
without sound. Settings are available from the main menu and in-game Options,
and are stored separately for each engine profile.

Offline Skirmish has a separate map selector. Supply both the v1.4
`scripts/MAPS/multiplayer/` directory and its matching `scripts/MAPS/` launch
files. The selected layout is applied when starting a new game; loading a save
restores its materialized city without applying the layout again. Existing
standard-layout saves remain supported. New selected-layout saves require a
build with this feature; see [compatibility notes](COMPATIBILITY.md).
In a connected game, a joining player without the host's map downloads it at
start, and one with a different copy is asked before it is replaced. The
downloaded map is written to both `scripts/MAPS/multiplayer/` and
`scripts/MAPS/` of that player's own scripts folder.

## Local texture upscaling

Build the optional tool without the window/audio stack and point it at your own files:

```sh
cargo run --locked --features texture-upscale --bin openmt-texture-upscale -- \
  --assets "/path/to/extracted/installer" \
  --scene-root "/path/to/game/max" --executable "/path/to/v1.4/mc.exe" \
  --profile-dir "/path/to/writable/openmt2001-data" --scaler mmpx
```

The tool writes 2× MMPX PNGs and a source manifest under
`<profile-dir>/texture-overrides/`. Use `--scaler lanczos --factor 2` (or `4`)
for resampling, `--dump` for originals, or
`--external 'your-upscaler -i {in} -o {out}' --factor 2` for a locally installed
command. Leave the placeholders unquoted; the tool quotes their paths. No model
weights are included or downloaded. Alpha is preserved; cutouts remain binary.
Restart the game with the same profile directory and
`--render texture_overrides=true` to load the cache. Larger outputs must fit the
GPU's texture limits. The output derives from your own copy, for local use only;
never redistribute it.

Windows, Linux and macOS are the target native platforms. Fresh platform
verification is in progress; this source import is not a tested binary release.
Browser execution is not currently supported.

Documented original blockers are fixed by default. Use `--strict-v14` to retain
the original behavior; see [compatibility modes](COMPATIBILITY.md) for the
intentional differences. All original tutorial entries are now available;
connected original-input checks cover their supported flows.
Passing initialization or selected tutorial flows does not establish complete
campaign playability.

---

# 3. Building the project

Use Rust 1.99 or later and a C compiler for the optional Lua runtime. The
native frontend uses wgpu, winit and the platform audio system. On Debian/Ubuntu,
install the native development dependencies:

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libxkbcommon-dev
```

The core and Lua tests need no original game files:

```sh
cargo test --locked --lib
cargo test --locked --features lua4 --lib
```

Original-input comparisons and GPU checks are explicitly ignored by default.
A passing synthetic test suite does not establish complete game fidelity.
Native builds need graphics, audio and window-system support. The core library
keeps simulation and asset decoding independent of the native host.

---

# 4. Maintainer model

OpenMT2001 is a public, MIT-licensed project maintained as a personal development effort.

The source is published so that others can study, build, modify, and fork it under the terms of the MIT License. However, this repository is not operated as a community-led open-source project. Pull requests, design proposals, roadmap requests, and general support requests should not be expected to receive review or acceptance.

Issues and Discussions are open for bug reports, compatibility notes, research findings, and useful project context. Reports may be reviewed and acted on at the maintainer's discretion, but there is no guarantee of response, fix, release timeline, or ongoing support.

Development direction, scope, and release timing are decided by the maintainer.

---

# 5. Contributing

OpenMT2001 is not currently accepting outside code contributions. You are welcome to fork the project, modify it, and distribute your own work under the terms of the MIT License.

Please see [CONTRIBUTING.md](CONTRIBUTING.md) for the repository contribution policy.

---

# 6. Licence

OpenMT2001’s project-owned implementation is licensed under the MIT License. See [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md), including the separate Lua 4.0 terms.

---

# 7. Disclaimer

OpenMT2001 is an independent open-source project. It is not affiliated with, endorsed by, or sponsored by Hasbro, Deep Red Games, Infogrames, Atari, or any other rights holder.
