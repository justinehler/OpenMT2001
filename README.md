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
No original executable, assets, scenarios, saves, compiler or decoder is
distributed here. The engine reads the supplied executable as data; it does
not launch it.

## Nightly alpha builds

Untested alpha builds of `main` for macOS (Apple Silicon), Windows and Linux
are published every night as the
[`nightly` pre-release](https://github.com/justinehler/OpenMT2001/releases/tag/nightly).
They contain the engine and a minimal LGPL FFmpeg decoder; you still need your own game files.

1. Download and extract the archive for your platform.
2. The builds are unsigned. On macOS, clear the download quarantine on the
   extracted app first: `xattr -dr com.apple.quarantine "/path/to/OpenMT2001.app"`.
   Only do this for a build you trust. On Windows,
   choose "More info", then "Run anyway" if SmartScreen warns. On Linux,
   install the ALSA and xkbcommon runtime libraries (`libasound2`,
   `libxkbcommon0`) if they are missing.
3. Double-click `OpenMT2001.app` on macOS, or open `openmt2001`
   (`openmt2001.exe` on Windows), and select one source: an installed Monopoly
   Tycoon folder, a mounted/physical disc root, a copied disc folder, or an ISO
   file. Choose **Folder or disc** or **ISO file** in setup, then pick the source.
   Installed folders contain `mc.exe`, `gamedata/`, `max/`, `scripts/` and
   `language/`. Disc sources are read directly without running the installer.
   Setup previews the exact expanded byte count and destination, checks free
   space, copies/extracts with a progress bar, verifies files, and saves the paths.
   Escape or closing the progress window cancels; config is saved only after
   successful verification. Interrupted extractions are detected and redone in
   a fresh directory. The source is never modified.

   The known base disc supplies version 1.0. Setup extracts and saves it, then
   explains that this engine cannot yet load its executable tables. Playing that
   copy needs the separate version-support update. Reading your own patch file
   inside setup is a later task. Installed older or unrecognized copies retain
   the existing advisory notice and best-effort behavior. On Linux, the picker
   uses XDG Desktop Portal (GTK/GNOME/KDE backend), with `zenity` required for
   message dialogs and fallback picking.
4. Setup stores the five paths in `OpenMT2001/config.json` under the user config
   directory: `$XDG_CONFIG_HOME` or `~/.config` on Linux,
   `~/Library/Application Support` on macOS, `%APPDATA%` on Windows. It creates
   small directory aliases there for the installed asset layout. Disc extraction
   instead uses the per-user data location: `$XDG_DATA_HOME` or `~/.local/share`
   on Linux, `~/Library/Application Support` on macOS, `%LOCALAPPDATA%` on Windows,
   under `OpenMT2001/game-data/`. Original files stay untouched. Run with `--setup` to choose again. Moving/removing the saved
   game files brings setup back automatically on the next double-click launch.
   Existing path flags override saved paths for that run and use stderr for
   notices/errors, without dialogs or config writes. Supplying all five path
   flags bypasses config entirely. Partial flags may read saved paths. An explicit
   `--setup` opens the picker only when no path flags are supplied. Without saved
   paths, complete relative defaults still work: `assets/`, `max/`, `mc.exe`,
   `scripts/MAPS/intromap.lua` and `language/usa/`. Otherwise a double-click launch
   opens setup; terminal/script launches report the missing paths on stderr and
   explain how to run `--setup`. On Windows, a no-argument launch with its own
   console (or no console) opens setup; a shared terminal does not. `CI` and test
   harnesses disable interactive setup, including an explicit `--setup`.

FFmpeg is included beside the game (inside `Contents/MacOS` on macOS). To
override it, pass `--ffmpeg /path/to/ffmpeg` or set `OPENMT2001_FFMPEG`. Movies
and compressed audio require a decoder, including when using `--menu`.

### macOS application

Extract `OpenMT2001.app`, move it to a location of your choice (such
as `~/Applications`), and double-click it in Finder. No Terminal window is
needed. The app runs natively on Apple Silicon; its metadata records the
minimum macOS version required by the packaged engine and decoder.

On first launch, select your installed game folder, disc root, copied disc
folder or ISO in the native picker. Setup saves the paths for later launches; moving or removing those
files brings setup back automatically. To choose another folder manually, run
`open "/path/to/OpenMT2001.app" --args --setup`. The same setup and path-override
rules above apply on every platform.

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
