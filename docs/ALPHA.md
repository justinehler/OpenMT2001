# Alpha tester guide (`v0.1.0`)

OpenMT2001 is an independent engine for player-owned Monopoly Tycoon files.
This alpha is for testing versions **1.0, 1.2, 1.3 and 1.4**, with **1.4
preferred**. All copies use the engine's 1.4 rules; selecting an older source
does not select older rules. Setup recognition is not a guarantee that every
edition, city or feature works. Campaign, tutorial and audiovisual fidelity
remain under verification, including visuals against the original throughout
the game. Signing status varies by platform; nightly CI does not establish full
playability.

The engine never includes the original executable, installers, patches, scripts,
maps, text, art, sound, movies, profiles or saves. It reads your executable as
data and never runs it or an installer. It does not download game files or
remove copy protection. The project's licence covers its implementation;
third-party components retain their accompanying notices.

## Before you start

Keep your originals and existing saves backed up. You need a supported platform
(Linux x86_64, Windows x86_64 or macOS Apple Silicon), working graphics drivers,
and your own complete game source. Keep the extracted engine and bundled FFmpeg
together. Linux also needs ALSA, xkbcommon, a working XDG Desktop Portal backend
for file pickers, and **zenity** for setup messages; install these through your
distribution's package manager before first launch.

Setup accepts these inputs:

- **Installed folder:** select the game root containing `mc.exe`, `gamedata/`,
  `max/`, `parameters/`, `scripts/` and `language/`. A parent containing that
  installation in its game subfolder is also recognized. Unpatched installations
  can be selected and optionally repaired with a supplied patch.
- **Physical/mounted disc or copied disc folder:** select its root or the game
  directory holding the InstallShield `data1.hdr` and `data*.cab` set, loose
  `mc.exe` and `max/` tree. Setup reads the cabinets directly into private storage.
- **ISO image:** select a 2048-byte-sector ISO 9660/Joliet image containing the
  same disc layout. No mounting or installer execution is needed. Other image
  formats and arbitrary installer downloads are not supported source choices.
- **Optional patch:** supply your own self-extracting `.exe` with the supported
  embedded Microsoft CAB (stored/MSZip) and inner InstallShield payload. This is
  a data reader, not a general patch runner; other patch formats can be refused.
  A patch alone is insufficient. Setup copies the selected base inputs and
  overlays runtime files for the selected language in a new private directory.

Manually extracted installer/patch folders are not automatically assembled by
the picker. Advanced users can supply their separate components with the five
path flags below. Keep complete directories; a few files sufficient for one
screen do not supply the rest of the game.

## Download and check the nightly

Open the [nightly pre-release](https://github.com/justinehler/OpenMT2001/releases/tag/nightly).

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

### Check your download

1. Download your chosen file and `SHA256SUMS` from the same nightly.
2. In the download directory, compute your download's SHA-256:

   ```sh
   # Linux
   sha256sum openmt2001-linux-x86_64.AppImage
   # macOS
   shasum -a 256 openmt2001-macos-arm64.tar.gz
   ```

   ```powershell
   # Windows PowerShell
   Get-FileHash .\openmt2001-windows-x86_64-setup.exe -Algorithm SHA256
   ```

   Compare all 64 hexadecimal digits with the matching filename in `SHA256SUMS`
   (letter case does not matter). If they differ, stop and download both again.
   Nightly assets are replaced on subsequent builds; keep a matching set.
   These hashes detect mismatched or damaged downloads; they are not signatures.
3. Open the recommended download, or extract the whole portable archive. Retain
   the installed/extracted `COMMIT` file to identify your build (macOS: inside
   `OpenMT2001.app/Contents/Resources/`).

## First launch

Read the included `START HERE.txt`. On macOS it is beside the app, with another
copy inside `Contents/Resources`.

- **macOS (Apple Silicon):** open the DMG and drag `OpenMT2001.app` to
  Applications, then double-click it there. For the portable tarball, extract
  the app and move it to a folder you choose. An unsigned app without Apple
  notarization may be blocked.
  If macOS cannot verify the developer or blocks it, open **System Settings >
  Privacy & Security**, scroll to the security section, choose **Open Anyway**
  for OpenMT2001, then open it again. Only approve a download you trust.
- **Windows:** run the setup EXE to install for your user, then launch
  OpenMT2001 from the Start menu. No administrator access is needed. For the
  portable ZIP, extract the **whole ZIP first** and double-click
  `openmt2001.exe`; do not run inside the ZIP. If SmartScreen says
  **Windows protected your PC**,
  use **More info > Run anyway** for a download you trust. The static C runtime
  does not need the Microsoft Visual C++ Redistributable.
- **Linux:** download the AppImage, allow execution in file properties if
  asked, then double-click it; no installation is needed. Alternatively, install
  the DEB/RPM with your package manager and launch OpenMT2001 from your app menu.
  For the portable tarball, extract it and keep its files together. Use a recent
  distribution with the dependencies listed above. A no-argument desktop/file
  manager launch (without a terminal) opens first-run setup. File managers vary
  in whether they run executables. In a terminal, use `./openmt2001 --setup`
  for first setup. Without `--setup`, missing paths produce text explaining how
  to request setup; after setup, `./openmt2001` uses saved paths.

If it does not start:

- **macOS:** if it says the app is damaged, remove the quarantine mark once in
  Terminal: `xattr -dr com.apple.quarantine "/path/to/OpenMT2001.app"` (use its
  actual path), then open it again. Report that warning; it is not expected.
  For other startup failures, review `~/Library/Logs/OpenMT2001/openmt2001.log`.
- **Windows:** confirm the ZIP is fully extracted and `ffmpeg.exe` remains beside
  `openmt2001.exe`. Run `.\openmt2001.exe --setup` in PowerShell to see errors.
- **Linux:** confirm the dependencies above are installed and `ffmpeg` remains
  beside `openmt2001`. Run `./openmt2001 --setup` in a terminal to see errors.

Before it asks you to choose a source, setup looks for your game in the usual
places (program folders, Wine and CrossOver prefixes, mounted discs, and disc
images in Downloads, Desktop, Documents and your home folder) and, if it finds
one that passes the same checks, offers it: **Use this one** continues as if
you had chosen it, **Choose another** opens the normal choice below. The search
only reads, stays within a few seconds, skips network drives and links, and is
skipped with `--source`, `--non-interactive` and the path
options (`--assets` and the like). Closing its small status window skips it.

Choose a folder/disc source or the ISO-file choice. Confirm the extraction space
request when shown. Select a detected language if offered, then choose your own
patch or skip it to test the supplied version. Review the final report: it
records source, effective executable version, language, patch results and
script/map/language differences from 1.4. Only validated setup paths are saved.
This checks files, not complete gameplay compatibility. Escape or closing the
progress window cancels extraction and preserves the previous configuration.

Installed files are used in place through aliases; keep that source accessible.
Disc imports and patch overlays use private copies. Setup does not modify the
source or patch. To choose again, launch with `--setup`; on macOS use
`open "$HOME/Applications/OpenMT2001.app" --args --setup`.
Missing configured files prompt repair on a desktop launch. Completed older
imports remain on disk when a new source is selected.

Create/select an engine profile, start a city, try saving and loading (including
`F5` quick-save / `F9` quick-load and the 5-slot rolling autosave ring), and
check continued play across midnight. Use separate profiles when comparing
versions. Engine saves contain extensions; loading them in the original game is
not established. Keep backups before trying another nightly.

## Engine hotkeys and quality-of-life controls

| Hotkey | Action |
| --- | --- |
| `F10` | Open or close the tabbed **Engine Settings** overlay (**Display**, **Controls & Sim**, **Audio**) anywhere in menus or live play. |
| `F3` | Toggle the live FPS and frame-time HUD. |
| `F5` / `F9` | Quick-Save / Quick-Load (`quicksave.sav`) during single-player play (alongside the 5-slot rolling autosave ring). |
| `F8` or `Alt+Shift+M` | Global quick-mute toggle (mutes or unmutes all audio anywhere). |
| `Alt+Enter` or `F11` | Toggle borderless fullscreen / windowed mode. |
| `Alt+M` | Toggle Modern Camera controls (WASD pan, middle-drag orbit, wheel zoom, edge scroll). |
| `Shift+4` | Cycle opt-in `8x`/`16x` Turbo Speed (enable Turbo Speed in `F10` → **Controls & Sim**; disabled in multiplayer). |
| `Alt+F5` or `F12` | Capture a PNG screenshot with an on-screen HUD confirmation toast. |

Audio mixer, camera feel, FPS cap, FPS HUD, and turbo speed apply live; display
and GPU pipeline changes (such as switching presets or `frame_layout = widescreen`,
the `Enhanced` preset default for true Hor+ 3D over a centred 4:3 UI canvas)
apply on restart.

For custom `<user_data>/maps/` Skirmish `.lua` maps, player-local HD PNG texture
overrides, and headless benchmarking, see [docs/MODDING.md](MODDING.md).

## Modes and current limits

| Supplied content | Offline Skirmish |
| --- | --- |
| 1.0, 1.2, 1.3 | Available when the supplied scripts register its levels; each level chooses its own map, with no separate map picker. |
| 1.4 | Available when its levels are present; map selection requires both `scripts/MAPS/multiplayer/` entries and matching `scripts/MAPS/` launch files. Missing launch files are omitted; an empty picker cannot start. |

Availability follows the actual content, including any patch overlay, rather
than the executable's version label alone. Missing modes/data are not supplied
by the engine.

Multiplayer is experimental; see [docs/MULTIPLAYER.md](MULTIPLAYER.md) for the
full setup, hosting, joining and disconnect guide, and
[docs/DEDICATED-SERVER.md](DEDICATED-SERVER.md) for running an always-on
headless dedicated server (with interactive admin console and Docker/systemd
deployment files). Engine peers (up to 6 players,
humans and AI combined) can discover sessions on a local network (UDP port 2311),
host or join by direct IP (TCP port 2310 by default, or `-port`), protect
lobbies with an optional salted server password, join as read-only spectators,
reconnect mid-game after a drop, chat in the
lobby and start connected cities. If the host quits or closes during play, the
remaining human players migrate automatically to the next human in lobby
admission order (reconnecting and reconciling committed commands in 3+ human
games). Unresponsive peers trigger a waiting notice after 5 seconds and are
dropped after 60 seconds of silence, with explicit `Dropped` notices and
split-authority protection so dropped or stalled peers return to the menu with a
**Connection lost** notice instead of continuing alone.

Implemented command families include construction, business changes, property
transfers/offers, cards, auctions, player messages and player
status/results/removal; other command kinds/schemas remain unsupported, and full
multiplayer equivalence is unverified. Multiplayer uses OpenMT2001's own TCP
protocol, so it cannot connect to the original 2001 game. Use the same engine
build and matching original game version, files and maps on a trusted private
network: connections are neither authenticated nor encrypted, and supplied game
directories are treated as read-only so players need a matching local copy of
the selected map.

## Your data and settings

These are the default roots; absolute XDG overrides take precedence for setup.
Linux capitalization is significant.

| Platform | Setup config and normal engine preferences | Profiles, saves and per-profile settings | Imported data/patch copies |
| --- | --- | --- | --- |
| Linux | `${XDG_CONFIG_HOME:-~/.config}/OpenMT2001/config.json` | `${XDG_DATA_HOME:-~/.local/share}/openmt2001/` | `${XDG_DATA_HOME:-~/.local/share}/OpenMT2001/game-data/` |
| macOS | `~/Library/Application Support/OpenMT2001/config.json` | `~/Library/Application Support/OpenMT2001/` | `~/Library/Application Support/OpenMT2001/game-data/` |
| Windows | `%APPDATA%\OpenMT2001\config.json` | `%LOCALAPPDATA%\OpenMT2001\` | `%LOCALAPPDATA%\OpenMT2001\game-data\` |

Under the profile root, `profiles.txt` stores selection/names, `campaign/` stores
progress, `options/` stores per-player preferences, and
`profiles/<encoded-profile-key>/saves/` stores that player's saves and autosave.
An explicit `--profile-dir` changes this root. `--save-dir` adds a load source;
new saves still go under the selected engine profile.

Press **F10** anywhere in menus or live play to open the tabbed **Engine
Settings** overlay; Audio, Camera, FPS cap, FPS HUD, and Turbo Speed changes
apply live, while Display/GPU changes take effect on restart. Normal precedence
is command line, shared
`config.json` engine fields, profile-root `engine.ini`, then defaults.
With `--profile-dir` or all five path flags, engine preferences use that
profile's `engine.ini` instead of shared JSON. Command-line preferences are
temporary. Changing profile storage alone does not isolate saved game-source
paths; use all five path flags for that as well.

## Useful command-line options

Use `openmt2001.exe` on Windows or the app's `Contents/MacOS/openmt2001` on
macOS where examples use `openmt2001`. `--help` lists all options.

- `--version` (or `-V`): print the engine name, crate version and build commit,
  then exit without opening the game or reading game files.
- `--help`: print the full list of command-line options and exit.
- `--install-desktop-entry` / `--uninstall-desktop-entry`: on Linux, add or
  remove the per-user applications menu entry and icon, then exit.
- `--setup`: select source/patch again, or save unattended preparation.
- `--source PATH --non-interactive --setup`: prepare/validate and exit, saving
  setup; omit `--setup` to leave saved config unchanged. Optional `--patch PATH`,
  `--locale CODE` and `--data-dir PATH` select patch, detected locale and private
  extraction destination. Progress goes to stderr and a JSON result to stdout.
- `--assets PATH --scene-root PATH --executable PATH --intro-map PATH --language PATH`:
  override the five game paths. Path-only launches avoid setup dialogs/writes;
  supplying all five also bypasses saved path config. See the
  [source-build example](../README.md#running-a-source-build) for their layout.
- `--profile-dir PATH`: choose a separate writable engine data root.
- `--save-dir PATH`: read existing saves from a separate directory.
- `--menu`: skip the opening presentation and go straight to the main menu.
  `--skip-splash` skips only the opening splash/movie into the 3D intro.
  `--intro-quality low|medium|high` caps the intro backdrop quality (0, 1 or 2)
  instead of following live process performance.
- `--ffmpeg PATH` (or `OPENMT2001_FFMPEG`): override the bundled decoder, which
  is still required for original movies and compressed audio.
- `--no-3d`: use the fallback non-3D sound presentation.
- `--seed VALUE`: set a deterministic decimal or `0x` hexadecimal `u32` seed for
  offline fresh starts (network hosts choose their shared seed).
- `--window-size 1280x720 --window-mode windowed`: temporary window choices;
  `borderless` is also supported.
- `--preset original|enhanced` and repeatable `--render key=value`: override
  rendering settings for one run (applied after `--preset`, in order). Supported
  keys include `frame_layout=stretch|pillarbox|aspect|widescreen|integer` (`widescreen`
  renders true Hor+ 3D at the window's aspect with a centred whole-pixel 4:3 UI
  canvas and is the `enhanced` preset default; `integer` enables
  pixel-aligned integer UI scaling), `render_scale=native|fixed|0.5..=2.0`,
  `msaa=1|2|4|8`, `post_aa=off|fxaa`, `anisotropy=1|2|4|8|16`,
  `present_filter=linear|nearest|sharp-bilinear`, `ui_filter=original|mmpx2x`,
  `draw_distance_scale=1.0..=2.0`, `texture_overrides=true|false`,
  `fog=true|false` and `smooth_animations=true|false` (shows the 25 Hz
  pedestrian, trains and aircraft, selection-corner and ownership-arrow animation
  at the display rate; presentation only, never the simulation; on in
  `enhanced`, off in `original`, also **Smooth Animations** in F10 Display).
- `--strict-v14`: disable the intentional fixes described in
  [compatibility notes](../COMPATIBILITY.md); it does not select an input version.
- `--exit-after SECONDS`: exit automatically after the given duration (for smoke
  checks). `--source-options STRING` passes original native option switches to
  the source parser.
- `-host`, `-join IP`, `-port 1..65535`, `-sessionname NAME`: single-dash
  network launch choices (case-insensitive; `-port` defaults to `2310`, and
  `-host` / `-join` skip the opening presentation). For example, use an invented
  session name such as `Cedar Test`. See [docs/MULTIPLAYER.md](MULTIPLAYER.md).

CI/test launches suppress setup dialogs even with `--setup`. Use the source
options for unattended preparation.

## Report a bug safely

Open an [issue](https://github.com/justinehler/OpenMT2001/issues) with the nightly
date and the complete line from `openmt2001 --version` (engine name, version
and commit), OS/version/architecture, GPU/driver, detected game version,
language, source type, whether a patch was applied, relevant flags, reproducible
steps, and expected versus actual behavior. For multiplayer, include each
peer's build/content version and whether the problem occurs offline too.

Describe symptoms in your own words. Include only reviewed engine diagnostics;
redact personal paths, addresses, names and any recovered game text or payloads.
Do not attach original game files, installers, patches, saves, extracted data,
local data packs, or screenshots/video/audio captures containing original
assets. Do not paste original dialogue, descriptions or interface wording.

Windows desktop launches (without an attached console) log automatically to
`%LOCALAPPDATA%\OpenMT2001\openmt2001.log` (previous log:
`openmt2001.previous.log`, rotated at 8 MiB); running from PowerShell or Command
Prompt attaches to that console instead. macOS Finder launches log to
`~/Library/Logs/OpenMT2001/openmt2001.log` (previous log:
`openmt2001.previous.log`). Linux has no automatic launcher log file; start from
a terminal to retain stderr and the startup build line (if setup cannot open, its
details are written to `${XDG_DATA_HOME:-~/.local/share}/OpenMT2001/setup.log`).
Review logs before sharing any excerpt.
