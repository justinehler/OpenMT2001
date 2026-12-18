# Alpha tester guide (`v0.1.0`)

OpenMT2001 is an independent engine for running your own copy of *Monopoly Tycoon* (2001). This alpha recognizes versions **1.0, 1.2, 1.3, and 1.4**, with **1.4 recommended**. Every version runs under the engine's 1.4 rule set.

This is an early alpha — campaign, tutorial, visual, and multiplayer parity are still actively being tested. OpenMT2001 ships zero original game files, reads your copy strictly as read-only data, and never executes the original game or installer.

## Before you start

Keep a backup of your original game files and saves. You'll need:

- **A supported OS:** Windows x86_64 (10+), Linux x86_64 (glibc 2.35+), or macOS Apple Silicon (M1+).
- **Working graphics drivers** (DirectX 12 on Windows, Vulkan on Linux, Metal on macOS).
- **Bundled FFmpeg kept alongside the engine** (for original movies and WMA audio).
- **Linux desktop packages:** ALSA, `xkbcommon`, an XDG Desktop Portal backend (for file pickers), and **`zenity`** (for setup dialogs).

### Supported game sources

- **Installed folder:** Pick the folder containing `mc.exe`, `gamedata/`, `max/`, `parameters/`, `scripts/`, and `language/` (or its parent folder).
- **CD / mounted disc / copied disc folder:** Pick the disc root or the game subfolder containing InstallShield `data1.hdr` + `data*.cab`, `mc.exe`, and `max/`. Setup extracts cabinets straight into private storage.
- **ISO disc image:** Pick any standard 2048-byte-sector ISO 9660/Joliet image of the disc — no mounting needed.
- **Discs in several languages:** A disc that holds more than one language is copied with all of them. Setup starts in English when the disc has it; switch with **Change language** in the setup window or `--locale CODE` (`gb`, `f`, `ger`, `hol`, `spa`, ...). If the disc's own game program is a build OpenMT2001 doesn't recognize and the disc carries a patch, setup applies that patch unless you choose another.
- **Optional patch `.exe`:** Supply a supported self-extracting patch (`1.2`, `1.3`, or `1.4`) to overlay onto a private copy of a 1.0 source. A patch alone isn't a full game; setup reads its embedded Microsoft CAB + InstallShield data without running the `.exe`.

Manually unpacked installer/patch folders aren't stitched together automatically — use the five explicit path flags below if you manage files yourself.

## Download and check the nightly

Grab the latest build from the [nightly pre-release](https://github.com/justinehler/OpenMT2001/releases/tag/nightly).

### Which file should I download?

| Platform | Recommended | Portable alternative | Notes |
| --- | --- | --- | --- |
| Linux x86_64 | `openmt2001-linux-x86_64.AppImage` | `openmt2001-linux-x86_64.tar.gz` | Make executable if asked, then double-click. |
| Windows x86_64 | `openmt2001-windows-x86_64-setup.exe` | `openmt2001-windows-x86_64.zip` | Per-user installer (no admin). Unsigned: SmartScreen **More info → Run anyway**. |
| macOS Apple Silicon | `openmt2001-macos-arm64.dmg` (when available) | `openmt2001-macos-arm64.tar.gz` | Drag to Applications. Signed & notarized on official nightlies; unsigned builds use **Open Anyway**. |

Linux distro packages are also published: `openmt2001-linux-x86_64.deb` (Ubuntu/Debian/Mint) and `openmt2001-linux-x86_64.rpm` (Fedora/openSUSE). If `openmt2001-macos-arm64.dmg` isn't listed on a build, grab the `.tar.gz` instead.

### Check your download

1. Download your file and `SHA256SUMS` from the same nightly (filenames are reused on every build, so keep them paired).
2. Hash your download:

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

3. Compare the 64-character hex digest against `SHA256SUMS` (case-insensitive). If it doesn't match, re-download both files.
4. Keep the bundled `COMMIT` file (on macOS, inside `OpenMT2001.app/Contents/Resources/`) so you know which build you tested.

## First launch

Each download includes `START HERE.txt` (on macOS, both beside the app and inside `Contents/Resources/`).

- **macOS (Apple Silicon):** Open the DMG and drag `OpenMT2001.app` to Applications (or extract the tarball anywhere), then double-click it. If macOS blocks an unsigned build, go to **System Settings → Privacy & Security → Open Anyway**, then launch again.
- **Windows:** Run the setup EXE and launch from the Start menu (no admin needed; uses the static C runtime so no VC++ Redistributable is required). For the portable ZIP, extract the whole archive first before running `openmt2001.exe`. Click **More info → Run anyway** on SmartScreen.
- **Linux:** Run the AppImage directly, install the `.deb` / `.rpm` and launch from your app menu, or extract the `.tar.gz` and keep its files together. Launching without a terminal opens first-run setup automatically; from a terminal, pass `./openmt2001 --setup` the first time (subsequent `./openmt2001` runs use your saved config).

### If it won't start

- **macOS:** If macOS reports the app as damaged, clear quarantine once in Terminal and report the bug:
  `xattr -dr com.apple.quarantine "/path/to/OpenMT2001.app"`
  For other launch errors, check `~/Library/Logs/OpenMT2001/openmt2001.log`.
- **Windows:** Make sure the ZIP is fully extracted and `ffmpeg.exe` sits beside `openmt2001.exe`. Run `.\openmt2001.exe --setup` in PowerShell to inspect errors.
- **Linux:** Verify the desktop dependencies above are installed and `ffmpeg` sits beside `openmt2001`. Run `./openmt2001 --setup` in a terminal to see stderr.

### First-run setup flow

Setup starts with a quick read-only scan of common locations (installed folders, Wine/CrossOver prefixes, mounted discs, and `.iso` files in Downloads, Desktop, Documents, and your home folder). If it finds a complete copy, click **Use this one** or **Choose another**. (Closing the scan window skips it; `--source`, `--non-interactive`, and explicit path flags skip it too.)

Otherwise pick **Folder or disc** or **ISO file**, confirm the extraction size if copying from a disc, choose a language if multiple are present, and optionally apply your own patch or click **Skip patch**. Review the summary report and start the game. Canceling during extraction leaves your previous setup untouched.

Installed folders are used in place (don't move or uninstall them). Discs and patches are copied into private storage. To switch sources later, launch with `--setup` (on macOS: `open -a OpenMT2001 --args --setup`).

Once in the menu, create a profile, start a city, test saving/loading (`F5` / `F9` quick-save and the 5-slot midnight autosave ring), and play across midnight. Use separate profiles when comparing game versions; engine saves include V2 extensions and aren't compatible with the original executable.

## Engine hotkeys

| Hotkey | Action |
| --- | --- |
| `Cmd+,` / `Ctrl+,` / `F10` | Toggle **Engine Settings** (**Display**, **Controls & Sim**, **Audio**, **Controller**) anywhere. |
| `F3` | Toggle the live FPS / frame-time HUD. |
| `F5` / `F9` | Quick-Save / Quick-Load (`quicksave.sav`, single-player only). |
| `F8` or `Alt+Shift+M` | Quick-mute / unmute all audio. |
| `Alt+Enter` or `F11` | Toggle borderless fullscreen / windowed mode. |
| `Alt+M` | Toggle Modern Camera (WASD pan, middle-drag orbit, wheel zoom, edge scroll). |
| `Shift+4` | Cycle `8x` / `16x` Turbo Speed (enable in `F10` → **Controls & Sim**; single-player only). |
| `F12` or `Alt+F5` | Save a PNG screenshot (shows a brief HUD toast). |

All display, audio, camera, simulation, and controller settings apply live without restarting (custom texture override packs take effect on the next scene load). Gamepads (Xbox, PlayStation, Steam Deck over Bluetooth or USB) work out of the box with auto-switching to/from mouse & keyboard; press `View` on the controller for **Engine Settings → Controller** to adjust cursor/camera speeds, magnetism, and button hints or view the controls card.

For custom `<user_data>/maps/` Skirmish `.lua` maps, HD PNG texture overrides, and headless benchmarks, see [docs/MODDING.md](MODDING.md).

## Modes and current limits

| Your game version | Offline Skirmish |
| --- | --- |
| 1.0, 1.2, 1.3 | Available when your scripts register Skirmish levels; each level picks its own map (no separate map picker). |
| 1.4 | Full map picker when both `scripts/MAPS/multiplayer/` and matching `scripts/MAPS/` launch files are present. |

Mode availability follows the actual files on disk (including any applied patch), not just the executable version.

**Multiplayer is experimental.** See [docs/MULTIPLAYER.md](MULTIPLAYER.md) for playing with friends and [docs/DEDICATED-SERVER.md](DEDICATED-SERVER.md) for running an always-on headless server. Quick summary:

- Up to 6 players (humans + AI) on OpenMT2001's own TCP protocol (cannot connect to the original 2001 game).
- LAN discovery (`2311/udp`), direct-IP (`2310/tcp` or `-port`), salted SHA-256 lobby passwords, read-only spectators, mid-game reconnect, and automatic host migration.
- Unresponsive peers trigger a waiting banner after 5s and drop after 60s, with split-authority protection so dropped/stalled peers return to the menu with a **Connection lost** notice instead of continuing solo.
- Connections aren't encrypted — play on a trusted LAN or private VPN, with matching engine builds, game versions, and maps. Core gameplay commands work, though full multiplayer parity is still under test.

## Your data and settings

Default paths (absolute `XDG_*` env vars override Linux defaults; Linux paths are case-sensitive):

| Platform | Setup config & engine prefs | Profiles, saves & per-profile options | Imported disc/patch copies |
| --- | --- | --- | --- |
| Linux | `${XDG_CONFIG_HOME:-~/.config}/OpenMT2001/config.json` | `${XDG_DATA_HOME:-~/.local/share}/openmt2001/` | `${XDG_DATA_HOME:-~/.local/share}/OpenMT2001/game-data/` |
| macOS | `~/Library/Application Support/OpenMT2001/config.json` | `~/Library/Application Support/OpenMT2001/` | `~/Library/Application Support/OpenMT2001/game-data/` |
| Windows | `%APPDATA%\OpenMT2001\config.json` | `%LOCALAPPDATA%\OpenMT2001\` | `%LOCALAPPDATA%\OpenMT2001\game-data\` |

Inside the profile root: `profiles.txt` (profile list), `campaign/` (progression), `options/` (in-game preferences), and `profiles/<encoded-key>/saves/` (saves + autosaves). `--profile-dir` moves this root; `--save-dir` adds an extra load folder while new saves still go to the active profile.

Settings precedence: **CLI flags → shared `config.json` → profile `engine.ini` → defaults.** Using `--profile-dir` or all five explicit path flags isolates that launch to its own `engine.ini`.

## Useful command-line options

Substitute `openmt2001.exe` (Windows) or `OpenMT2001.app/Contents/MacOS/openmt2001` (macOS) for `openmt2001` below. Run `--help` for the full list.

- `--version` / `-V`: Print engine name, version, and build commit, then exit.
- `--help`: Print all CLI options and exit.
- `--install-desktop-entry` / `--uninstall-desktop-entry`: Linux — add or remove the per-user app menu entry and icon.
- `--setup`: Re-open setup, or save unattended setup when paired with `--source`.
- `--source PATH --non-interactive --setup`: Prepare and validate game files without dialogs and save config (omit `--setup` for a dry run). Supports `--patch PATH`, `--locale CODE`, and `--data-dir PATH`; logs progress to stderr and JSON to stdout. A `--locale` the source lacks is refused before anything is copied, and the message lists the languages it has.
- `--assets PATH --scene-root PATH --executable PATH --intro-map PATH --language PATH`: Override game paths directly (bypasses setup dialogs and saved config when all five are given; see the [source-build example](../README.md#running-a-source-build)).
- `--profile-dir PATH` / `--save-dir PATH`: Use an alternate writable profile root or extra save-load folder.
- `--menu` / `--skip-splash`: Skip straight to the main menu, or skip only the splash movie.
- `--intro-quality low|medium|high`: Cap the 3D intro backdrop quality (0, 1, or 2).
- `--ffmpeg PATH` (or `OPENMT2001_FFMPEG`): Override the FFmpeg binary path.
- `--no-3d`: Use non-3D fallback audio.
- `--seed VALUE`: Deterministic `u32` (decimal or `0x` hex) RNG seed for offline fresh games.
- `--window-size WIDTHxHEIGHT` / `--window-mode windowed|borderless`: One-run window size and mode overrides.
- `--preset original|enhanced` and repeatable `--render key=value`: One-run rendering overrides applied after `--preset`. Keys include `frame_layout=stretch|pillarbox|aspect|widescreen|integer`, `render_scale=native|fixed|0.5..=2.0`, `msaa=1|2|4|8`, `post_aa=off|fxaa`, `anisotropy=1|2|4|8|16`, `present_filter=linear|nearest|sharp-bilinear`, `ui_filter=original|mmpx2x`, `smooth_animations=true|false`, `draw_distance_scale=1.0..=2.0`, `texture_overrides=true|false`, and `fog=true|false`.
- `--strict-v14`: Disable engine compatibility fixes (see [COMPATIBILITY.md](../COMPATIBILITY.md)).
- `--exit-after SECONDS`: Auto-exit after N seconds (useful for smoke tests).
- `--source-options STRING`: Pass native debug/test switches to the source parser.
- `-host`, `-join IP`, `-port 1..65535`, `-sessionname NAME`, `--spectate [IP]`, `--password PW`: Multiplayer launch shortcuts (`-port` defaults to `2310`; see [docs/MULTIPLAYER.md](MULTIPLAYER.md)).

CI/test environments suppress interactive setup dialogs; use `--source ... --non-interactive` there.

## Report a bug safely

Open an [issue](https://github.com/justinehler/OpenMT2001/issues) with:
- Nightly date and the full output of `openmt2001 --version`
- OS, CPU architecture, GPU and driver version
- Your game version, language, source type (installed / disc / ISO), and whether a patch was applied
- Steps to reproduce, what you expected, and what happened (for multiplayer, note each peer's build/version and whether it reproduces offline)

Describe symptoms in your own words. **Never attach original game files, installers, patches, saves, or screenshots/video/audio of original game art or text.**

Log locations:
- **Windows (desktop launch):** `%LOCALAPPDATA%\OpenMT2001\openmt2001.log` (rotated at 8 MiB to `openmt2001.previous.log`; terminal launches print to the console instead).
- **macOS (Finder launch):** `~/Library/Logs/OpenMT2001/openmt2001.log` (previous: `openmt2001.previous.log`).
- **Linux:** No automatic launcher log — run from a terminal to capture stderr (setup failures write to `${XDG_DATA_HOME:-~/.local/share}/OpenMT2001/setup.log`).

Review any log excerpt before posting and strip personal usernames, paths, or IPs.
