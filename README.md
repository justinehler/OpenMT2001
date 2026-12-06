<h1 align="center">OpenMT2001</h1>

<p align="center"><em>Play your own copy of Monopoly Tycoon (2001) on a modern computer.</em></p>

**OpenMT2001 is a free, open-source engine that runs the 2001 business game *Monopoly Tycoon* on Windows, Linux and Apple Silicon Macs.** You buy city blocks, build businesses, set prices and compete with rival tycoons.

**This is an alpha.** It is playable, but it is not finished, and some things differ from the original game. Please read [what works and what does not](#what-works-and-what-does-not-yet) before you start.

**You need your own copy of Monopoly Tycoon.** OpenMT2001 does not include the game and does not download it. The project cannot help you find or get a copy. It recognises versions **1.0, 1.2, 1.3 and 1.4**. Version **1.4 is preferred**. Every version plays by the 1.4 rules, so picking an older copy does not give you the old rules. You can use an installed game folder, your game disc (or a copy of its folders) or an ISO image of the disc. If you want 1.2, 1.3 or 1.4 from a 1.0 disc, you can also give setup your own patch file.

OpenMT2001 reads your copy as data. It never runs the original program, never changes your original files, and never sends your game anywhere.

**Cost and legal.** OpenMT2001 is free. Its own code is under the MIT licence. It contains none of the original game's code, text, art, sound or video; setup reads those from your own copy. We cannot give legal advice about your copy of the game; that is between you and its rights holders. The project is not affiliated with them.

---

# Get it

Download from the [**nightly pre-release**](https://github.com/justinehler/OpenMT2001/releases/tag/nightly). A "nightly" is a build made automatically from the newest code, and the same file names are reused each time it is rebuilt. The release page shows the date and the commit (build number) it was built from. It is the latest build, not a tested release: it is published whatever state the code is in, so it can contain new mistakes. A fix that was just made may not be in it yet. You do not need a GitHub account to download. Download `SHA256SUMS` from the same page if you want to [check your download](docs/ALPHA.md#check-your-download).

The files are about 20 to 35 MB each at the time of writing. We have not measured how much memory the game needs; "not yet tested" is the honest answer.

| Your computer | Download this | Then |
| --- | --- | --- |
| **Windows** (64-bit) | `openmt2001-windows-x86_64-setup.exe`<br>(or the portable `openmt2001-windows-x86_64.zip`) | 1. Double-click the setup file. It installs for your user only; you do not need an administrator password.<br>2. Windows may show **"Windows protected your PC"**. This is expected. See the note below. Click **More info**, then **Run anyway**.<br>3. Finish the installer and start **OpenMT2001** from the Start menu.<br>4. The first-run setup window asks for your game. See [First start](#first-start).<br>*Zip instead:* extract the whole zip first (right-click, Extract All), then double-click `openmt2001.exe` inside the folder. |
| **Linux** (64-bit Intel/AMD) | `openmt2001-linux-x86_64.AppImage`<br>(or `.deb`, `.rpm`, `.tar.gz`) | 1. Save the AppImage. If your file manager asks, allow it to run as a program (file Properties, Permissions). Or in a terminal: `chmod +x openmt2001-linux-x86_64.AppImage`.<br>2. Double-click it, or run `./openmt2001-linux-x86_64.AppImage`. If it does not start, or says "Cannot mount AppImage, please check your FUSE setup", your system lacks FUSE. Install it (`sudo apt install libfuse2` on Ubuntu 22.04 and Debian, `sudo apt install libfuse2t64` on Ubuntu 24.04, `sudo dnf install fuse-libs` on Fedora), or start it from a terminal with `./openmt2001-linux-x86_64.AppImage --appimage-extract-and-run`, or use the `.tar.gz`.<br>3. The first-run setup window asks for your game. See [First start](#first-start).<br>*Other formats:* `.deb` for Ubuntu, Debian and Mint, `.rpm` for Fedora and openSUSE (install with your package manager, then start OpenMT2001 from the app menu), `.tar.gz` to extract anywhere and keep its files together. |
| **Mac with Apple silicon** (M1 or newer) | `openmt2001-macos-arm64.dmg`<br>(or `openmt2001-macos-arm64.tar.gz`) | 1. Open the `.dmg` and drag **OpenMT2001** into **Applications**.<br>2. Open it from Applications. When the build's signing step succeeded, the build system reports that the app is signed and notarized (checked by Apple's automatic scan); otherwise the file is unsigned and macOS asks you to use **Open Anyway**. Nobody has opened it on a real Mac yet, so it may not work the first time. If macOS blocks it, open **System Settings**, then **Privacy & Security**, scroll to the security section and click **Open Anyway** for OpenMT2001. If macOS says the app is damaged, see [the alpha guide](docs/ALPHA.md#first-launch) and tell us.<br>3. The first-run setup window asks for your game. See [First start](#first-start).<br>*Intel Macs are not supported.* |

**Every file on the release page**

| File | What it is |
| --- | --- |
| `openmt2001-windows-x86_64-setup.exe` | Windows installer (per user) |
| `openmt2001-windows-x86_64.zip` | Windows portable folder |
| `openmt2001-linux-x86_64.AppImage` | Linux, no install needed |
| `openmt2001-linux-x86_64.deb` | Linux package for Ubuntu, Debian and Mint |
| `openmt2001-linux-x86_64.rpm` | Linux package for Fedora and openSUSE |
| `openmt2001-linux-x86_64.tar.gz` | Linux portable folder |
| `openmt2001-macos-arm64.dmg` | Mac disk image (Apple silicon) |
| `openmt2001-macos-arm64.tar.gz` | Mac app in an archive (Apple silicon) |
| `SHA256SUMS` | Checksums for all of the above |

**Why Windows warns you.** The Windows download is not code-signed yet. Code signing costs money and the project does not have a Windows certificate. So Windows SmartScreen does not know the file and shows "Windows protected your PC". The warning is about the missing signature, not about a problem found in the file. Check your download against `SHA256SUMS` if you want to be sure it is the one we published (the guide shows how for each system). The Linux downloads are not signed either.

**What your computer needs**

- **Windows:** 64-bit Windows with a working graphics driver. Nothing else needs to be installed. We have only tried it on Windows 11 in a virtual machine so far.
- **Linux:** 64-bit Intel/AMD with glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and anything newer), a desktop with a graphics driver that supports Vulkan, working sound (ALSA, the standard Linux sound system), and xkbcommon and a file-chooser portal (xdg-desktop-portal) for the file pickers; most desktops have them. The setup windows are drawn by a small helper program called `zenity`. Most desktops have it, and the `.deb` and `.rpm` packages ask your package manager to install it. **If zenity (and `kdialog`) is missing, OpenMT2001 opens a small window of its own that says so**: install zenity (`sudo apt install zenity` on Ubuntu, Debian and Mint, `sudo dnf install zenity` on Fedora, `sudo pacman -S zenity` on Arch) and start OpenMT2001 again.
- **Mac:** Apple silicon only.
- **Disk space:** the download is small, but setup copies parts of your game into a private folder of its own when you use a disc or an ISO. Setup tells you how much free space it needs before it copies anything. We have not published a figure yet.
- Your own copy of the game.

# First start

The first time you start OpenMT2001, a setup window opens. On Linux this needs `zenity` (see above).

1. **Point setup at your game.** Setup first looks in the usual places (program folders, mounted discs, and disc images in your Downloads, Desktop, Documents and home folders). This search has had little testing on other computers. If it finds a game, it offers it: choose **Use this one**, or **Choose another**. If it finds nothing, or you want a different copy, you browse to it yourself:
   - **Installed game:** choose **Folder or disc** and pick the game's own folder, the one that contains `mc.exe` and folders named `max`, `scripts` and `language`. On Windows, right-click your Monopoly Tycoon shortcut and choose **Open file location** to find it. A digital copy that installs such a folder may work; we have not tested any particular store's version.
   - **Disc:** put the disc in the drive. Setup reads the files straight off the disc; you do not need to make an ISO first. Choose **Folder or disc** and pick the disc drive if setup did not offer it. We tested a 1.0 disc image and disc copy in a virtual machine; a real disc drive is not yet tested on any system.
   - **ISO image:** choose **ISO file** and pick the `.iso` file. Other image types are not supported.

   On Windows the two buttons are labelled **Yes** and **No** (and **Cancel**); the question says what each one means.
2. **Language.** If your copy has more than one language, setup asks which one.
3. **Patch (optional).** Setup may ask for your own patch file to bring a 1.0 disc up to 1.2, 1.3 or 1.4. This must be a patch you already have; the project cannot supply one. Choose **Skip patch** if you do not have one. An unpatched 1.0 copy still works.
4. Setup copies what it needs and shows a summary. Read it. It tells you which version will be used and lists any missing game files. Then start the game.

Setup copies what it needs into a private folder of its own and **never changes your original files**. An installed game folder is used where it is, so keep it where it is (do not move or uninstall it). To pick a different game later, start OpenMT2001 with `--setup` (see [docs/ALPHA.md](docs/ALPHA.md)). If you started it from the Start menu or a desktop icon and you need `--setup`, run it from a terminal or PowerShell instead.

If setup does not appear or something fails, see [docs/ALPHA.md](docs/ALPHA.md) and [docs/KNOWN-ISSUES.md](docs/KNOWN-ISSUES.md).

# What works and what does not yet

**What works** (checked by the project's own testing; not yet by many outside players):

- Setup from an installed folder, a disc folder or an ISO, with an optional patch, for 1.0, 1.2, 1.3 and 1.4. An unpatched 1.0 disc copy works too: it reaches the main menu and runs a city.
- Intro, player profiles, and starting a city: Sandbox, Campaign, Skirmish and the tutorials.
- Building, buying, auctions, rival players, winning and losing, saving and loading. Saves from the original 1.2, 1.3 and 1.4 load. Saves from the original 1.0 also load (tested without a game window so far).
- Sound, and movies and compressed music through the decoder that comes with the download. If the decoder cannot run, the game still starts but skips them.

**What does not work yet, or differs from the original**

- Tutorials on the older versions (1.0, 1.2, 1.3) are not fully tested: not every tutorial was played to the end on those versions.
- Some interface panels are not wired up yet, and a few look different from the original (for example some building details and bridges).
- The picture is not identical to the original in places (for example some building details, trees and rail bridges).
- New games start with lower business rents and building values than the original (about half). This is a known difference being fixed.
- Multiplayer is **experimental**. It can only connect to other OpenMT2001 players with the same build, not to the original game, and it is not encrypted. Use it on a private network.
- Only 64-bit Windows, 64-bit Intel/AMD Linux and Apple silicon Macs. **No Intel Macs.**
- Windows and Linux downloads are **not code-signed**.
- Nothing has been tested by a large number of players on many computers. Expect rough edges.

**A tip for your first game.** The computer players play to win, and on a short race objective (for example a low empire-value or sales target on Easy) the computer can win on the first game day. If you are new, start with the Campaign or with the Mayor objective in Skirmish.

**Good to know while you play.** Just after you load a saved game, the cash at the top right counts up to the real amount over a few seconds, as in the original. If you pause during that moment it stays partway until you resume. While the game is paused (P), clicks on buttons and side panels are ignored.

The full list is in [**docs/KNOWN-ISSUES.md**](docs/KNOWN-ISSUES.md). The alpha tester guide is [docs/ALPHA.md](docs/ALPHA.md).

# Where your saves and logs are

| | Saves and profiles | Settings | Log file |
| --- | --- | --- | --- |
| **Windows** | `%LOCALAPPDATA%\OpenMT2001\` | `%APPDATA%\OpenMT2001\config.json` | `%LOCALAPPDATA%\OpenMT2001\openmt2001.log` |
| **Linux** | `~/.local/share/openmt2001/` | `~/.config/OpenMT2001/config.json` | none; start from a terminal to see messages. If setup could not open, it saves its help text to `~/.local/share/OpenMT2001/setup.log` |
| **macOS** | `~/Library/Application Support/OpenMT2001/` | `~/Library/Application Support/OpenMT2001/config.json` | `~/Library/Logs/OpenMT2001/openmt2001.log` |

To open a Windows path, paste it into the File Explorer address bar. On macOS, use **Go > Go to Folder** in Finder. On Linux the folder names are case-sensitive, and the paths follow `XDG_DATA_HOME` and `XDG_CONFIG_HOME` if you set them. The private copy that setup makes from a disc or ISO is in a `game-data` folder beside your saves (on Linux the folder is `~/.local/share/OpenMT2001/game-data/`, with a capital `O`). Keep a backup of your saves before you try a newer nightly.

# Uninstall

OpenMT2001 never touched your original game, so removing it does not affect your game.

- **Windows (installer):** open Settings, Apps, find OpenMT2001 and uninstall (or use **Uninstall OpenMT2001** in the Start menu folder). By default your saves, settings and the private game copy are kept. Tick the box in the uninstall window (an installer from a nightly built on 2026-12-06 or later; older ones ignore the box) if you want them deleted. The zip version: delete the folder.
- **Linux:** AppImage or `.tar.gz`: delete the file or folder. `.deb` or `.rpm`: remove the package named `openmt2001` with your package manager. Uninstalling on Linux and macOS has not been tested by us.
- **Mac:** drag OpenMT2001 from Applications to the Bin.
- **Your saves and settings stay** in the folders in the table above on every system, except Windows when you tick the delete box. Delete those folders by hand if you want them gone.

# Report a bug

You need a free GitHub account. Please use the [**bug report form**](https://github.com/justinehler/OpenMT2001/issues/new/choose). It asks what you did, what you expected, what happened, your system, which download you used, which game version you have and the build number (shown in the game window's title bar, or printed by `openmt2001 --version` in a terminal). Look at [docs/KNOWN-ISSUES.md](docs/KNOWN-ISSUES.md) first; your problem may already be listed.

Show the problem in your own words. A screenshot of OpenMT2001's own windows or error messages is fine; please describe anything that shows the game's own art or text instead of attaching it. **Never attach your game files, installers, patches or saves.** The log files (`openmt2001.log`, `setup.log`) contain folder paths from your computer, such as your user name and where the game is installed: look through a log before you post it, and replace personal names and paths with something neutral such as `<user>`. The project has no help desk and cannot promise an answer or a fix. See [SUPPORT.md](SUPPORT.md) for what the project can and cannot offer.

---

# For developers

Everything above is for players. The rest of this page is for people who build or study the engine.

## Engine preferences

Open Settings from the main menu or Options during play, then press **F10**. Use the arrow keys or click a row. F10 or Esc saves changed preferences; restart the game to apply them. The default preset is **Original**. Window size and windowed/borderless mode are separate from the preset (`--window-size WIDTHxHEIGHT` and `--window-mode windowed|borderless` override them for one run).

Precedence for a normal launch: **command line, then the engine fields in the per-user `config.json`, then the profile's `engine.ini`, then the Original defaults.** An explicit `--profile-dir`, or all five game-path flags (`--assets`, `--scene-root`, `--executable`, `--intro-map`, `--language`), isolates a run from the per-user `config.json`: only that profile's `engine.ini` applies. A bad or unreadable `config.json` produces a warning on stderr and falls back to `engine.ini` or the defaults. See [docs/ALPHA.md](docs/ALPHA.md) for the data locations and command-line options.

## Running a source build

Build the native game (needs Rust, see below) and run it with explicit paths:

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

Windows, Linux and macOS (Apple silicon) are the target platforms. Browser execution is not supported.

Documented original blockers are fixed by default. Use `--strict-v14` to retain
the original behavior; see [compatibility modes](COMPATIBILITY.md) for the
intentional differences. All original tutorial entries are now available;
connected original-input checks cover their supported flows.
Passing initialization or selected tutorial flows does not establish complete
campaign playability.


## Building from source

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


## Maintainer model

OpenMT2001 is a public, MIT-licensed project maintained as a personal development effort.

The source is published so that others can study, build, modify, and fork it under the terms of the MIT License. However, this repository is not operated as a community-led open-source project. Pull requests, design proposals, roadmap requests, and general support requests should not be expected to receive review or acceptance.

Issues and Discussions are open for bug reports, compatibility notes, research findings, and useful project context. Reports may be reviewed and acted on at the maintainer's discretion, but there is no guarantee of response, fix, release timeline, or ongoing support.

Development direction, scope, and release timing are decided by the maintainer.


## Contributing

OpenMT2001 is not currently accepting outside code contributions. You are welcome to fork the project, modify it, and distribute your own work under the terms of the MIT License.

Please see [CONTRIBUTING.md](CONTRIBUTING.md) for the repository contribution policy.


## Licence

OpenMT2001’s project-owned implementation is licensed under the MIT License. See [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md), including the separate Lua 4.0 terms.


## Disclaimer

OpenMT2001 is an independent open-source project. It is not affiliated with, endorsed by, or sponsored by Hasbro, Deep Red Games, Infogrames, Atari, or any other rights holder.
