# Known issues

Last checked for `v0.1.0` (2026-12-12).

Confirmed alpha issues and workarounds. If you hit something not listed here, [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose).

Jump to: [Setup and first run](#setup-and-first-run) · [Game versions 1.0, 1.2, and 1.3](#game-versions-10-12-and-13) · [Multiplayer](#multiplayer) · [Platform specific](#platform-specific)

## Setup and first run

- **Auto-detection only checks common folders.** Setup scans standard install paths, mounted discs, and disc images in Downloads/Desktop/Documents. If your game lives elsewhere (or is a copied disc folder), browse to it manually.
- **Windows setup dialogs use Yes / No / Cancel buttons.** Native Windows message boxes don't support custom button text, so each prompt explains what Yes, No, and Cancel map to.

## Game versions 1.0, 1.2, and 1.3

All four recognized versions run on the 1.4 rule set.

- **Older copies have fewer maps and rule sets.** OpenMT2001 only shows the scenarios and maps present in your files (for example, 1.0–1.3 lack the 1.4 Skirmish map picker). See [docs/ALPHA.md](ALPHA.md#modes-and-current-limits).

## Multiplayer

- **Experimental:** LAN discovery, direct-IP join, salted passwords, spectators, mid-game reconnect, chat, and host migration all work on OpenMT2001's own TCP protocol, but it cannot connect to the original 2001 game and traffic isn't encrypted. Play on a trusted LAN or private VPN. Full multiplayer parity is still under test — see [docs/MULTIPLAYER.md](MULTIPLAYER.md).

## Platform specific

### Windows

- **SmartScreen says "Windows protected your PC."** Nightly builds aren't code-signed yet. Click **More info → Run anyway** (see the [README](../README.md#get-it)).
- **Audio on real Windows hardware:** Build `59ed78a` (6 Dec 2026) fixed a rare audio-device startup crash, but menu audio on physical Windows machines is still lightly verified. If you get no sound at the main menu, please open an issue.

### Linux

- **Requires glibc 2.35+ and Vulkan.** Ubuntu 22.04, Debian 12, Fedora 36, and newer work; older distros won't launch.
- **Setup dialogs need `zenity` (or `kdialog`).** The `.deb` and `.rpm` pull it in automatically; the `.AppImage` and `.tar.gz` don't. Without it, OpenMT2001 displays a small fallback window telling you what to install. *Workaround:* install `zenity` (`sudo apt install zenity` / `sudo dnf install zenity` / `sudo pacman -S zenity`), or set up from a terminal with `--setup --source`.
- **AppImage needs FUSE.** Minimal installs may fail with `"Cannot mount AppImage, please check your FUSE setup."` *Workaround:* install `libfuse2` (Ubuntu 24.04: `libfuse2t64`; Fedora: `fuse-libs`), run with `--appimage-extract-and-run` (note: may leave an unpacked folder in `/tmp`), or use the `.tar.gz`. The AppImage also relies on host ALSA (`libasound2`).
- **No automatic log file on Linux.** Launch from a terminal to see logs.

### macOS

- **Apple Silicon only.** Intel Macs aren't supported.
