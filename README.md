<h1 align="center">OpenMT2001</h1>

<p align="center"><em>An open-source engine for playing your copy of Monopoly Tycoon (2001) on modern Windows, Linux, and Apple Silicon Macs.</em></p>

OpenMT2001 is an independent, MIT-licensed reimplementation of the 2001 city-building game *Monopoly Tycoon*. Buy blocks, build businesses, set prices, and outmaneuver rival tycoons at native widescreen resolutions and high frame rates.

**Early alpha:** Things will break. If you run into a bug, [let us know](#report-a-bug).

**Bring your own copy of the game.** OpenMT2001 ships zero original assets, code, text, audio, or video — it reads your own copy of *Monopoly Tycoon* as read-only data (never executing the original binary or installer). Versions **1.0, 1.2, 1.3, and 1.4** are recognized, with **1.4 recommended**. Every copy runs on the 1.4 rule set. You can point setup at an installed folder, a physical/mounted CD, or a `.iso` disc image — and optionally supply your own patch file (`1.2`, `1.3`, or `1.4`) to patch a 1.0 copy in place inside private storage.

## What's in `v0.1.1`

- **Widescreen & HiDPI:** True Hor+ widescreen 3D (`frame_layout = widescreen`, default in the `Enhanced` preset) with a centered 4:3 UI canvas, crisp HiDPI/Retina scaling, MSAA, anisotropic filtering, MMPX 2x UI scaling, Smooth Animations (`60`/`120Hz` interpolation), and live `Alt+Enter` / `F11` fullscreen toggle.
- **Native Controller / Gamepad support:** Plug-and-play Xbox, PlayStation, and Steam Deck controllers over Bluetooth or USB on **macOS** (`GameController.framework`), **Windows** (XInput), and **Linux** (`evdev`) — seamless mouse/keyboard auto-switching, dual-stick camera (`RS` pan, `LB/RB` orbit, `LT/RT` zoom), magnetic virtual cursor (up to 300% speed), context shortcuts for live auctions (`A`/`X`/`Y` bid, `B` pass) and Build Planner (`D-Pad` 7×7 lot snapping & style, `Hold A` footprint drag, `X` build, `LB/RB` floors), a context-aware button hint bar (`First Use` / `Brief` / `Always` / `Off`, peek/dismiss anytime with `R3`), and a built-in **Controller** settings tab with live device status and a full controls reference card.
- **In-game Engine Settings (`Cmd+,` / `Ctrl+,` / `F10` / `View`) & FPS HUD (`F3`):** Open anywhere (or from the **Engine Settings** button in the main menu and in-game Options) for tabbed **Display**, **Controls & Sim**, **Audio**, and **Controller** settings — all display, audio, simulation, and controller options apply live without restarting, alongside `F8` / `Alt+Shift+M` quick-mute, splash screen skip (`Esc`/`Space`/`Enter`/click or permanent toggle), and an optional `F3` FPS/frame-time counter.
- **Quick-Save & rolling autosave:** `F5` Quick-Save and `F9` Quick-Load alongside a 5-slot rolling midnight autosave ring.
- **Modern controls (opt-in):** `8x` / `16x` Turbo Speed (`Shift+4`), Modern Camera (`Alt+M` for WASD pan, middle-drag orbit, wheel zoom, and edge scroll), and `F12` / `Alt+F5` PNG screenshots with an on-screen toast.
- **Custom maps & HD texture overrides:** Drop custom Skirmish `.lua` maps in `<user_data>/maps/` and local HD PNG texture overrides in `<user_data>/texture-overrides/`. Validate maps and benchmark simulation speed with `headless` — see [docs/MODDING.md](docs/MODDING.md).
- **Multiplayer & dedicated server (experimental):** TCP multiplayer with LAN discovery, direct-IP join, salted password protection, read-only spectators, mid-game reconnect, and automatic host migration ([docs/MULTIPLAYER.md](docs/MULTIPLAYER.md)), plus a headless dedicated server with an admin console and Docker/systemd configs ([docs/DEDICATED-SERVER.md](docs/DEDICATED-SERVER.md)).

---

# Get it

Grab the latest build from the [**nightly pre-release**](https://github.com/justinehler/OpenMT2001/releases/tag/nightly) (no GitHub account required). Nightlies are built automatically from `main` and reuse the same filenames; check the release page for the build date and commit, and grab `SHA256SUMS` if you want to [verify your download](docs/ALPHA.md#check-your-download).

| Platform | Download | Setup |
| --- | --- | --- |
| **Windows** (64-bit) | `openmt2001-windows-x86_64-setup.exe`<br>(or portable `openmt2001-windows-x86_64.zip`) | 1. Run the installer (per-user, no admin needed).<br>2. Official releases and nightlies are Authenticode-signed (for unsigned builds, click **More info → Run anyway** if SmartScreen prompts).<br>3. Launch **OpenMT2001** from the Start menu.<br>*Portable zip:* extract the whole zip first, then run `openmt2001.exe`. |
| **Linux** (x86_64) | `openmt2001-linux-x86_64.AppImage`<br>(or `.deb`, `.rpm`, `.tar.gz`) | 1. Make the AppImage executable (`chmod +x openmt2001-linux-x86_64.AppImage` or via file Properties) and run it.<br>2. If it says `"Cannot mount AppImage"`, install FUSE (`libfuse2` on Ubuntu 22.04/Debian, `libfuse2t64` on Ubuntu 24.04, `fuse-libs` on Fedora), or run with `--appimage-extract-and-run`.<br>*Packages:* install `.deb` (Ubuntu/Debian/Mint) or `.rpm` (Fedora/openSUSE) with your package manager, or extract `.tar.gz` anywhere. |
| **macOS** (Apple Silicon) | `openmt2001-macos-arm64.dmg`<br>(or `openmt2001-macos-arm64.tar.gz`) | 1. Open the `.dmg` and drag **OpenMT2001** to **Applications**, then launch it.<br>2. Official nightlies are signed and notarized when signing secrets are present; unsigned builds can be approved under **System Settings → Privacy & Security → Open Anyway**. macOS builds are still lightly tested on real hardware — if macOS reports the app as damaged, see [the alpha guide](docs/ALPHA.md#first-launch) and open an issue.<br>*Intel Macs aren't supported.* |

<details>
<summary>All files on the nightly release page</summary>

| File | Description |
| --- | --- |
| `openmt2001-windows-x86_64-setup.exe` | Windows per-user installer |
| `openmt2001-windows-x86_64.zip` | Windows portable archive |
| `openmt2001-linux-x86_64.AppImage` | Linux single-file AppImage |
| `openmt2001-linux-x86_64.deb` | Debian / Ubuntu / Mint package |
| `openmt2001-linux-x86_64.rpm` | Fedora / openSUSE package |
| `openmt2001-linux-x86_64.tar.gz` | Linux portable archive |
| `openmt2001-macos-arm64.dmg` | macOS Apple Silicon disk image |
| `openmt2001-macos-arm64.tar.gz` | macOS Apple Silicon portable archive |
| `SHA256SUMS` | SHA-256 checksums for all release files |

</details>

**System requirements:** 64-bit Windows 10+, 64-bit Linux (glibc 2.35+ — Ubuntu 22.04 / Debian 12 or newer, Vulkan driver, ALSA, xkbcommon, an XDG Desktop Portal, and `zenity` for setup dialogs), or an Apple Silicon Mac (M1+).

# First start

On first launch, OpenMT2001 scans common locations (installed folders, Wine/CrossOver prefixes, mounted discs, and `.iso` files in Downloads/Desktop/Documents) and offers the first complete copy it finds. If nothing turns up automatically, browse to your copy:

- **Installed game:** pick the folder containing `mc.exe`, `max/`, `scripts/`, and `language/`.
- **CD / mounted disc:** insert the disc and pick the drive or disc folder directly.
- **ISO image:** pick the `.iso` file directly (no mounting needed).

If your copy includes multiple languages, pick the one you want: setup starts in English when the copy has it, and **Change language** in the setup window switches in place. You can also apply your own `1.2`, `1.3`, or `1.4` patch `.exe` (or choose **Skip patch**). A disc whose own game program is a build OpenMT2001 doesn't recognize is brought up to date with the patch that disc carries, if it carries one and you choose no other. On Windows, dialog buttons are labeled **Yes**, **No**, and **Cancel**, and the prompt explains what each does.

Setup leaves your original files untouched. Installed folders are referenced in place, so don't move or uninstall them; discs and patches are extracted into OpenMT2001's private data folder. Run with `--setup` anytime to switch game sources.

More guides:
- [docs/ALPHA.md](docs/ALPHA.md) — full alpha setup, verification, and CLI flags
- [docs/KNOWN-ISSUES.md](docs/KNOWN-ISSUES.md) — confirmed alpha bugs and workarounds
- [docs/MULTIPLAYER.md](docs/MULTIPLAYER.md) — LAN / direct-IP multiplayer, spectators, passwords, and host migration
- [docs/DEDICATED-SERVER.md](docs/DEDICATED-SERVER.md) — running a headless dedicated server
- [docs/MODDING.md](docs/MODDING.md) — custom Skirmish maps, HD texture overrides, and benchmarks

# Where your saves and logs live

| Platform | Profiles & saves | Config | Log file |
| --- | --- | --- | --- |
| **Windows** | `%LOCALAPPDATA%\OpenMT2001\` | `%APPDATA%\OpenMT2001\config.json` | `%LOCALAPPDATA%\OpenMT2001\openmt2001.log` |
| **Linux** | `~/.local/share/openmt2001/` | `~/.config/OpenMT2001/config.json` | Run from a terminal (setup errors go to `~/.local/share/OpenMT2001/setup.log`) |
| **macOS** | `~/Library/Application Support/OpenMT2001/` | `~/Library/Application Support/OpenMT2001/config.json` | `~/Library/Logs/OpenMT2001/openmt2001.log` |

*Tip:* Paste Windows paths straight into File Explorer's address bar; on macOS, use Finder's **Go → Go to Folder**. Linux paths are case-sensitive.

# Uninstall

Uninstalling OpenMT2001 leaves your original game files intact.

- **Windows:** **Settings → Apps → OpenMT2001 → Uninstall** (or **Uninstall OpenMT2001** in the Start menu). Saves and config are kept unless you check the opt-in box. For the portable zip, delete the folder.
- **Linux:** Delete the AppImage or `.tar.gz` folder, or uninstall the `openmt2001` package.
- **macOS:** Drag **OpenMT2001** from Applications to the Trash.

# Report a bug

Check [docs/KNOWN-ISSUES.md](docs/KNOWN-ISSUES.md) first, then use the [**bug report form**](https://github.com/justinehler/OpenMT2001/issues/new/choose) (requires a free GitHub account). Include your OS, download type, game version, the output of `openmt2001 --version`, and what happened.

**Please keep reports clean of original assets:**
- Never attach game files, installers, patches, saves, or screenshots/video/audio showing original game art or text. (Screenshots of OpenMT2001's own dialogs or error messages are fine.)
- Review logs (`openmt2001.log`, `setup.log`) before pasting and redact your username or personal folder paths.

See [SUPPORT.md](SUPPORT.md) for what to expect on issue responses.

---

# For developers

## Engine preferences

Press **`Cmd+,`** (macOS), **`Ctrl+,`** (Windows/Linux), **`F10`**, or **`View`** (controller) anywhere — or click **Engine Settings** from the main menu or in-game Options — to open **Engine Settings** (**Display**, **Controls & Sim**, **Audio**, **Controller**). Every display, simulation, audio, and controller option applies live without restarting (custom texture override packs apply on the next scene load). The default preset is **Original**; **Enhanced** enables true Hor+ `widescreen` 3D, MSAA 4x, 16x anisotropy, sharp-bilinear presentation, MMPX 2x UI scaling, and Smooth Animations.

Settings precedence: **CLI flags → `config.json` → profile `engine.ini` → Original defaults.** Passing `--profile-dir` or all five game-path flags isolates that launch to its own `engine.ini` instead of reading shared `config.json`. See [docs/ALPHA.md](docs/ALPHA.md) for all flags and data paths.

## Running a source build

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

- `--assets` holds `Standard/`, `scripts/`, and `parameters/`; `--scene-root` holds `archive.DIR`, `archive.bin`, and `BuildEditorModels/BuildFile.dat`.
- Put `ffmpeg` next to the binary, on `PATH`, or pass `--ffmpeg /path/to/ffmpeg` for original movies and WMA audio.
- `--menu` skips the opening splash and intro. `--intro-quality low|medium|high` caps the 3D intro backdrop quality instead of scaling with live performance.
- Run `game --help` for the complete flag list.
- Engine saves carry V2 runtime extensions and aren't meant to be loaded back in the original 2001 executable.
- Documented original v1.4 bugs are fixed by default; pass `--strict-v14` to match original behavior (see [COMPATIBILITY.md](COMPATIBILITY.md)).
- Offline Skirmish map selection needs both `scripts/MAPS/multiplayer/` and matching `scripts/MAPS/` launch files.

## Local texture upscaling

Build the optional upscaler without native window/audio dependencies to generate local overrides under `<profile-dir>/texture-overrides/`:

```sh
cargo run --locked --features texture-upscale --bin openmt-texture-upscale -- \
  --assets "/path/to/extracted/installer" \
  --scene-root "/path/to/game/max" --executable "/path/to/v1.4/mc.exe" \
  --profile-dir "/path/to/writable/openmt2001-data" --scaler mmpx
```

Supports `--scaler mmpx` (2×), `--scaler lanczos --factor 2|4`, `--dump` (1× originals), and `--external 'your-upscaler -i {in} -o {out}' --factor 2` (leave `{in}`/`{out}` unquoted; no model weights are bundled or downloaded). Enable with **Engine Settings** → **Texture Overrides** or `--render texture_overrides=true` (takes effect on the next scene load). Outputs are derived from your own copy — keep them local and never redistribute them.

## Building from source

Requires Rust 1.99+ and a C compiler (for the optional Lua 4.0 runtime). On Debian/Ubuntu:

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libxkbcommon-dev
```

Core and Lua tests run without original game files or a GPU/audio stack:

```sh
cargo test --locked -p openmt2001 --lib
cargo test --locked -p openmt2001 --features lua4 --lib
```

Original-input comparisons and GPU checks are `#[ignore]` by default. See [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for the rendering architecture and opt-in frame-timing profiler (`OPENMT2001_PROFILE_PACE=1`).

## Maintainer model & contributing

OpenMT2001 is a personal open-source project released under the MIT License. You're welcome to study, build, modify, and fork it under those terms, but the repository isn't accepting outside pull requests or design proposals right now (see [CONTRIBUTING.md](CONTRIBUTING.md)).

Issues and Discussions are open for bug reports, compatibility notes, and research findings, acted on at the maintainer's discretion.

## Licence

Project-owned code is licensed under the MIT License. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (including Lua 4.0's terms).

## Disclaimer

OpenMT2001 is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Hasbro, Deep Red Games, Infogrames, Atari, or any other rights holder.
