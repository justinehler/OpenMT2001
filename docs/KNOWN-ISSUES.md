# Known issues

Last checked against the nightly of 2026-12-06 (built from main 6ee10f1).

This is a plain list of the problems we have confirmed in the alpha, and a way around each one when we know one. Issue numbers link to GitHub; you need no account to read them. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose).

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Interface](#interface) | [Graphics](#graphics) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific)

## Setup and first run

- **If setup does not find your game by itself, browse to it.** Setup first looks for an installed game, a mounted disc and a disc image in the usual places and offers what it finds. If you have a copied disc folder or the game somewhere unusual, choose it yourself.
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.

## Gameplay

- **Tutorial 13 can show a red banner saying that automatic saving failed** if you leave its prompt open past midnight. The tutorial still finishes. Seen on 1.2; not checked on the others. Use **Save Game** yourself. Issue [#1499](https://github.com/justinehler/OpenMT2001/issues/1499).
- **Options can still fail to open if you press it just as an auction window opens.** The game stays paused with no menu; press Options again (it can take about half a minute to appear). Part of this was fixed ([#1502](https://github.com/justinehler/OpenMT2001/issues/1502)); another case is open ([#1520](https://github.com/justinehler/OpenMT2001/issues/1520)).
- **A short hitch (about 0.2 to 0.8 seconds) remains when a building is started, appears or is finished, or a business changes; the hourly hitch is gone.** On a heavily loaded computer it can last up to about a second. It carries on by itself ([#1505](https://github.com/justinehler/OpenMT2001/issues/1505) and the later hourly-hitch fix).
- **The dates in the save list are shown in UTC** (a world time standard), not your local time. No issue yet.
- **Hotels in a game you loaded can spoil later saves.** If you build a Hotel in a game you loaded from a save, saves made afterwards cannot be loaded. *Workaround:* avoid building hotels in loaded games until the next build. A fix is being tested ([#1540](https://github.com/justinehler/OpenMT2001/issues/1540)).
- **Loading a save may not restore the exact view you were in when you saved.** The city comes back, but you may land in a different view than the one you saved in. Issue [#20](https://github.com/justinehler/OpenMT2001/issues/20).
- **New games start with lower business rents and building values than the original** (about half). Games loaded from saves made by the original are not affected. A fix is in progress. No issue yet.

## Game versions 1.0, 1.2 and 1.3

All four versions play by the 1.4 rules. Choosing an older source does **not** give you the old rules. 

- **Fewer cities and rule sets are available on older versions.** You only see what your copy's own files provide. *Affects:* 1.0, 1.2, 1.3. See [docs/ALPHA.md](ALPHA.md#modes-and-current-limits).

## Graphics

Known differences from the original:

- **Railway bridge girders look darker and sharper than the original's.** *Affects:* all versions we compared (1.4). Issue [#501](https://github.com/justinehler/OpenMT2001/issues/501).

## Multiplayer

- **Multiplayer is experimental.** Players using the same OpenMT2001 build can find games on the local network, join by IP address, chat and start a game. It cannot connect to the original game. The connection is neither authenticated nor encrypted, so use it on a private network only. Not every kind of game action is supported yet. Issue [#30](https://github.com/justinehler/OpenMT2001/issues/30).
- **The host and join screens are the engine's own layout, not the original's,** with English labels, and the difficulty of computer players is shown as chat lines. Issue [#190](https://github.com/justinehler/OpenMT2001/issues/190).

## Platform specific

### Windows

- **"Windows protected your PC" appears when you start the installer or the game.** The build is not code-signed. Click **More info**, then **Run anyway**. See the [README](../README.md#get-it) for why.
- **The game window can open larger than a small (1024x768) screen, and its title bar shows developer text.** Maximise it with the Windows key and the up arrow. *Affects:* Windows. No issue yet.

### Linux

- **Needs glibc 2.35 or newer** (glibc is the system's basic library; Ubuntu 22.04, Debian 12 and newer have it). Older systems cannot start it. It also needs a graphics driver with Vulkan.
- **The setup windows need `zenity` (or `kdialog`).** The `.deb` and `.rpm` packages ask your package manager to install it; the `.AppImage` and `.tar.gz` do not bring it. Without it OpenMT2001 opens one small window of its own that says what to install (and prints the same text if you started it from a terminal). *Workaround:* install `zenity` (`sudo apt install zenity`, `sudo dnf install zenity`, `sudo pacman -S zenity`) and start again, or set up from a terminal with `--setup --source`.
- **The AppImage needs FUSE, which some systems lack** (a bare Ubuntu 22.04 or Fedora install, for example). You then see "Cannot mount AppImage, please check your FUSE setup". *Workaround:* install `libfuse2` (Ubuntu 24.04: `libfuse2t64`; Fedora: `fuse-libs`), or start it from a terminal with `--appimage-extract-and-run`, or use the `.tar.gz`. Started that way, the AppImage can leave an unpacked folder in `/tmp`. The AppImage also needs the system sound library (ALSA, `libasound2`); without it you see "error while loading shared libraries: libasound.so.2".
- **There is no automatic log file on Linux.** Start the game from a terminal to see messages.

### macOS

- **Apple silicon only.** Intel Macs are not supported.
