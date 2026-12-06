# Known issues

Last checked against the nightly of 2026-12-06 (built from main 6ee10f1).

This is the list of problems we know about in the alpha, in plain words. It is built from the project's open issues and from the project's own test runs. Issue numbers link to GitHub; you need no account to read them. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose). For what works, see the [README](../README.md#what-works-and-what-does-not-yet). For setup and data folders, see the [alpha tester guide](ALPHA.md).

Every entry shows what you see, which versions or systems it affects, a workaround if we know one, and the issue number. "No issue yet" means we saw it in testing but have not filed it.

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Interface](#interface) | [Graphics](#graphics) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific) | [Fixed recently](#fixed-recently-nightlies-of-2026-12-06)

## Setup and first run

- **If setup does not find your game by itself, you browse to it.** Setup first looks for an installed game, a mounted disc and a disc image in the usual places and offers what it finds. If you have a copied disc folder or the game somewhere unusual, choose it yourself. The search has had little testing on other computers.
- **Real disc drives and digital copies are not tested.** We tried a 1.0 disc image and a disc copy in a virtual machine. We have not tried a physical disc in a drive on any system, a 1.4 disc, or any digital-store copy of the game.
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.

## Gameplay

- **Saved games from the original game:** saves from the original 1.0, 1.2, 1.3 and 1.4 all load. Real saves from each of these versions were loaded in tests; the 1.0 case was tested without a game window so far (a check in a window is still to do).
- **Tutorial 13 can show a red banner saying that automatic saving failed** if you leave its prompt open past midnight. The tutorial still finishes. Seen on 1.2; not checked on the others. Use **Save Game** yourself. Issue [#1499](https://github.com/justinehler/OpenMT2001/issues/1499).
- **Options can still fail to open if you press it just as an auction window opens.** The game stays paused with no menu; press Options again (it can take about half a minute to appear). Part of this was fixed ([#1502](https://github.com/justinehler/OpenMT2001/issues/1502)); another case is open ([#1520](https://github.com/justinehler/OpenMT2001/issues/1520)).
- **A short hitch (about 0.2 to 0.8 seconds) remains when a building is started, appears or is finished, or a business changes; the hourly hitch is gone.** On a heavily loaded computer it can last up to about a second. It carries on by itself ([#1505](https://github.com/justinehler/OpenMT2001/issues/1505) and the later hourly-hitch fix).
- **The dates in the save list are shown in UTC** (a world time standard), not your local time. No issue yet.
- **Hotels in a game you loaded can spoil later saves.** If you build a Hotel in a game you loaded from a save, saves made afterwards cannot be loaded. *Workaround:* avoid building hotels in loaded games until the next build. A fix is being tested ([#1540](https://github.com/justinehler/OpenMT2001/issues/1540)).
- **Loading a save may not restore the exact view you were in when you saved.** The city comes back, but you may land in a different view than the one you saved in. Issue [#20](https://github.com/justinehler/OpenMT2001/issues/20).
- **New games start with lower business rents and building values than the original** (about half). Games loaded from saves made by the original are not affected. A fix is in progress. No issue yet.

## Game versions 1.0, 1.2 and 1.3

All four versions play by the 1.4 rules. Choosing an older source does **not** give you the old rules. We make no claim about how the engine's difficulty or the computer players' pace compares with the original's.

- **Some tutorials on older versions are not fully tested.** In our tests: all 13 tutorials finished on 1.2 and 1.4, but only 9 of 13 on 1.0 (four were not played), and the 1.3 tutorials have not been played through. On 1.2 the last tutorial showed the autosave banner described above. *Affects:* 1.0, 1.2, 1.3. No issue yet.
- **Fewer cities and rule sets are available on older versions.** You only see what your copy's own files provide. *Affects:* 1.0, 1.2, 1.3. See [docs/ALPHA.md](ALPHA.md#modes-and-current-limits).
- **Some save and load cases were not tested on older versions.** Starting a city, playing a day, saving, quitting and loading worked in our tests on all four versions. Not yet tested: loading a save right after a fresh start on 1.3, and saving during an active auction on 1.0, 1.2 and 1.3. No issue yet.

## Interface

- **Some hover highlights, captions and status text may still differ from the original.** The original updates parts of the interface on a regular timer. Hover captions and the cursor on the timer rows now follow it; one part is still being checked against the original. Issues [#44](https://github.com/justinehler/OpenMT2001/issues/44) and [#43](https://github.com/justinehler/OpenMT2001/issues/43).
- **Some interface panels may not be wired up yet,** and we have no complete list. If a button does nothing, please report it with the name of the screen.

## Graphics

Rendering is close to the original but not identical. Known differences:

- **Railway bridge girders look darker and sharper than the original's.** *Affects:* all versions we compared (1.4). Issue [#501](https://github.com/justinehler/OpenMT2001/issues/501).
- **Optional picture improvements** (smoother edges, sharper textures, render scale) are planned and partly available through the F10 settings page. The default look aims to match the original. This is a wish list, not a bug. Issue [#653](https://github.com/justinehler/OpenMT2001/issues/653).

## Multiplayer

- **Multiplayer is experimental.** Players using the same OpenMT2001 build can find games on the local network, join by IP address, chat and start a game. It cannot connect to the original game. The connection is neither authenticated nor encrypted, so use it on a private network only. Not every kind of game action is supported yet. Issue [#30](https://github.com/justinehler/OpenMT2001/issues/30).
- **The host and join screens are the engine's own layout, not the original's,** with English labels, and the difficulty of computer players is shown as chat lines. Issue [#190](https://github.com/justinehler/OpenMT2001/issues/190).

## Platform specific

### Windows

- **"Windows protected your PC" appears when you start the installer or the game.** The build is not code-signed. Click **More info**, then **Run anyway**. See the [README](../README.md#get-it) for why.
- **The game window can open larger than a small (1024x768) screen, and its title bar shows developer text.** Maximise it with the Windows key and the up arrow. *Affects:* Windows. No issue yet.
- **Tested only on a virtual machine so far** (Windows 11, software graphics, so no real graphics card) and in the project's automatic tests. Please tell us what you see. No issue yet.
- **The installer was tested in a virtual machine:** a clean install, an upgrade over an older install, an install for all users, and the uninstaller with and without the "delete my saves" box. By default uninstalling keeps your saves and settings. The "delete my saves" box only works in an installer from a nightly built on 2026-12-06 or later; older installs ignore it. Installing from another Windows account than your own is untested.

### Linux

- **Needs glibc 2.35 or newer** (glibc is the system's basic library; Ubuntu 22.04, Debian 12 and newer have it). Older systems cannot start it. It also needs a graphics driver with Vulkan.
- **The setup windows need `zenity` (or `kdialog`).** The `.deb` and `.rpm` packages ask your package manager to install it; the `.AppImage` and `.tar.gz` do not bring it. Without it OpenMT2001 opens one small window of its own that says what to install (and prints the same text if you started it from a terminal). *Workaround:* install `zenity` (`sudo apt install zenity`, `sudo dnf install zenity`, `sudo pacman -S zenity`) and start again, or set up from a terminal with `--setup --source`.
- **The AppImage needs FUSE, which some systems lack** (a bare Ubuntu 22.04 or Fedora install, for example). You then see "Cannot mount AppImage, please check your FUSE setup". *Workaround:* install `libfuse2` (Ubuntu 24.04: `libfuse2t64`; Fedora: `fuse-libs`), or start it from a terminal with `--appimage-extract-and-run`, or use the `.tar.gz`. Started that way, the AppImage can leave an unpacked folder in `/tmp`. The AppImage also needs the system sound library (ALSA, `libasound2`); without it you see "error while loading shared libraries: libasound.so.2".
- **Not tested on a real desktop:** double-clicking the AppImage in a file manager, and the menu entry after installing the `.deb` or `.rpm`. Wayland has not been tested. No issue yet.
- **There is no automatic log file on Linux.** Start the game from a terminal to see messages.

### macOS

- **Apple silicon only.** Intel Macs are not supported.
- **Not yet opened on a real Mac by a tester.** The build system checked that the app is signed, notarized and accepted by Gatekeeper (macOS's download check), but nobody has double-clicked it on a physical Mac. If macOS blocks it, use **System Settings, Privacy & Security, Open Anyway**. If it says the app is damaged, see the [alpha tester guide](ALPHA.md#first-launch) and tell us. No issue yet.

## Fixed recently (nightlies of 2026-12-06)

These were reported earlier and are fixed in the nightlies of 6 December (main cca96c8, 1f7f77c, 860059d, b3fc217 and dff7000). If you still see one, please [report it](https://github.com/justinehler/OpenMT2001/issues/new/choose).

- The game ended when an auction window opened while you were in Strategic View, and a save made while an auction window was open did not load ([#1454](https://github.com/justinehler/OpenMT2001/issues/1454)).
- The game ended when its window was minimised, resized or lost its drawing surface (#1448). *Not provoked on Linux; please tell us if you see it on your computer.*
- A failed save or autosave ended the game, and a save to a read-only or full folder showed nothing (#1440).
- A game that was started by loading a save could end a minute or so later with a "retained surface layout changed" message ([#1452](https://github.com/justinehler/OpenMT2001/issues/1452)). A fix is in; the issue stays open until a player confirms it on a real window. Please report it if you see it.
- The tutorial that teaches the camera (tutorial 7) could not be completed, and the right-button camera drag did nothing there ([#1407](https://github.com/justinehler/OpenMT2001/issues/1407)).
- A Skirmish map that had been deleted from disk ended the game on Start (#1453).
- The first panel of a new city said "Version 1.4" on 1.0, 1.2 and 1.3 copies; it now names the version you are running ([#1393](https://github.com/justinehler/OpenMT2001/issues/1393)).
- On Windows the setup search did not offer a game disc in the drive, and a disc image in Downloads was not offered either; both are now offered with "Use this one" ([#1493](https://github.com/justinehler/OpenMT2001/issues/1493)). Tested with a 1.0 disc and ISO in a virtual machine; a physical drive and a 1.4 disc are not tested.
- In tutorials 1, 2 and 11 the information panel at the top left could be empty while a block or building was selected. We could not reproduce it when replaying those tutorials on 1.0, 1.2, 1.3 and 1.4 ([#1395](https://github.com/justinehler/OpenMT2001/issues/1395), closed). If you still see an empty panel, please tell us.
- Saved games from the original 1.0 did not load ("Load failed"); they now load ([#1504](https://github.com/justinehler/OpenMT2001/pull/1504)).
- The City View Locator and the Commission Poll maps lacked civic icons, block names, moving dots and building shapes, drew some buildings white, and did not flash the located block; all six differences are fixed ([#474](https://github.com/justinehler/OpenMT2001/issues/474), closed).
- While the game was paused, a click on a block did nothing ([#1509](https://github.com/justinehler/OpenMT2001/issues/1509)); it now selects the block.
- A money amount in the objective box of some levels showed as a raw code instead of the amount ([#1503](https://github.com/justinehler/OpenMT2001/issues/1503), [#1511](https://github.com/justinehler/OpenMT2001/issues/1511)).
- The Welcome panel header showed more than the original's icon, and its version caption did not name the version you run on some copies ([#1495](https://github.com/justinehler/OpenMT2001/pull/1495), [#1539](https://github.com/justinehler/OpenMT2001/pull/1539)).
- Pressing Escape (or Space, Enter or a click) while the 3D intro was still loading could close the game; it now opens the menu ([#1456](https://github.com/justinehler/OpenMT2001/issues/1456)).
- Starting a second copy of the game on a profile that another copy already holds let saves overwrite each other; the second copy now refuses to start (#1486).
- Older game versions showed false "check your files" banners; Load Game errors now name the file (#1468, #1450).
- Setup now gives plain messages: a wrong folder, file or patch choice says what to pick instead; an incomplete game folder is reported (with the missing files listed) before **Start game** and before the patch question; setup windows are shorter and file choosers open somewhere useful; running setup again says a game is already set up; setup removes the earlier copies it made. These cover #1428 to #1438, #1445, #1455 and #1469.
- Setup now looks for an installed game and for a game disc or ISO in the usual places and offers what it finds (#1442).
- Linux without `zenity`: a double-click showed nothing; the game now opens one small window of its own with the install commands (#1427). Also on Linux, the last setup window was too tall for a small screen, and Cancel was read as a failure (#1421, #1422).
- A damaged save or profile file gave no reason on screen; it is now kept and reported (#1460, #1461).
- Saves written by OpenMT2001 now load in the original 1.4. This was checked once under Wine (the original ran about five game years from such a save). Saves written by older builds still load in OpenMT2001 but the original will refuse them until you save them again with a newer build (#1441). Saves from the original already loaded in OpenMT2001. We have not tested this widely, so keep backups.
- Trees in the beginner cities looked smaller and paler than the original's (#356, #1481).

---

## How to add an entry

Keep one entry per problem. Say what the player sees, which versions or systems it affects, a workaround if there is one, and the issue number. Put it under the closest heading. Do not paste text, names or pictures from the game. Update the "Last checked" line at the top when you re-check the list against a new nightly.
