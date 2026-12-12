# Known issues

Last checked against the nightly of 2026-12-12 (built from main 8d2193d).

This is a plain list of the problems we have confirmed in the alpha, and a way around each one when we know one. Issue numbers link to GitHub; you need no account to read them. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose).

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific)

## Setup and first run

- **If setup does not find your game by itself, browse to it.** Setup first looks for an installed game, a mounted disc and a disc image in the usual places and offers what it finds. If you have a copied disc folder or the game somewhere unusual, choose it yourself.
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.

## Gameplay

- **The dates in the save list are shown in UTC** (a world time standard), not your local time. No issue yet.

## Game versions 1.0, 1.2 and 1.3

All four versions play by the 1.4 rules. Choosing an older source does **not** give you the old rules. 

- **Fewer cities and rule sets are available on older versions.** You only see what your copy's own files provide. *Affects:* 1.0, 1.2, 1.3. See [docs/ALPHA.md](ALPHA.md#modes-and-current-limits).

## Multiplayer

- **Multiplayer is experimental.** Players using the same OpenMT2001 build can find games on the local network, join by IP address, chat, start a game and recover from host disconnects. It uses an OpenMT2001 protocol and cannot connect to the original game. The connection is neither authenticated nor encrypted, so use it on a private network only. Full multiplayer equivalence remains under verification. See [docs/MULTIPLAYER.md](MULTIPLAYER.md) for setup and current limits.

## Platform specific

### Windows

- **"Windows protected your PC" appears when you start the installer or the game.** The build is not code-signed. Click **More info**, then **Run anyway**. See the [README](../README.md#get-it) for why.
- **Windows: if there is no sound at the menu on the nightly of 6 December 2026 (build 59ed78a) or later, please report it.** A fix for a rare crash in how the game opens its sound devices went into that build; nobody has yet confirmed by ear that sound plays on real Windows hardware.

### Linux

- **Needs glibc 2.35 or newer** (glibc is the system's basic library; Ubuntu 22.04, Debian 12 and newer have it). Older systems cannot start it. It also needs a graphics driver with Vulkan.
- **The setup windows need `zenity` (or `kdialog`).** The `.deb` and `.rpm` packages ask your package manager to install it; the `.AppImage` and `.tar.gz` do not bring it. Without it OpenMT2001 opens one small window of its own that says what to install (and prints the same text if you started it from a terminal). *Workaround:* install `zenity` (`sudo apt install zenity`, `sudo dnf install zenity`, `sudo pacman -S zenity`) and start again, or set up from a terminal with `--setup --source`.
- **The AppImage needs FUSE, which some systems lack** (a bare Ubuntu 22.04 or Fedora install, for example). You then see "Cannot mount AppImage, please check your FUSE setup". *Workaround:* install `libfuse2` (Ubuntu 24.04: `libfuse2t64`; Fedora: `fuse-libs`), or start it from a terminal with `--appimage-extract-and-run`, or use the `.tar.gz`. Started that way, the AppImage can leave an unpacked folder in `/tmp`. The AppImage also needs the system sound library (ALSA, `libasound2`); without it you see "error while loading shared libraries: libasound.so.2".
- **There is no automatic log file on Linux.** Start the game from a terminal to see messages.

### macOS

- **Apple silicon only.** Intel Macs are not supported.
