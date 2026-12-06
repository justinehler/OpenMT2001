# Known issues

Last checked against the nightly of 2026-12-06 (built from main b3fc217).

This is the list of problems we know about in the alpha, in plain words. It is built from the project's open issues and from the project's own test runs. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose). For what works, see the [README](../README.md#what-works-and-what-does-not-yet). For setup and data folders, see the [alpha tester guide](ALPHA.md).

Every entry shows what you see, which versions or systems it affects, a workaround if we know one, and the issue number. "No issue yet" means we saw it in testing but have not filed it.

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Interface](#interface) | [Graphics](#graphics) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific) | [Fixed recently](#fixed-recently-nightlies-of-2026-12-06)

## Setup and first run

- **If setup does not find your game by itself, you browse to it.** This nightly first looks for an installed game and for a mounted disc and offers what it finds; if you have an ISO, a copied disc folder or the game somewhere unusual, choose it yourself. The new search has had little testing on other computers.
- **Windows: the setup search may not offer a game disc that is in the drive** ([#1493](https://github.com/justinehler/OpenMT2001/issues/1493)). *Workaround:* when setup asks, choose **Folder or disc** and pick the disc drive (for example D:\).
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.

## Gameplay

- **Saved games from the original game: 1.4 saves load, 1.0 saves cannot be loaded yet.** Saves from the original 1.4 load in OpenMT2001 (well tested). A save written by the original 1.0 is missing a section the engine needs, so it does not load yet (a fix is in progress). Saves from the original 1.2 and 1.3 are expected to load but have not been tested with real files. *Workaround:* start a new game, or use a save written by OpenMT2001.
- **In tutorials 1, 2 and 11 the information panel at the top left can be empty** while a block or building is selected, and in tutorial 11 one instruction can be skipped. Normal games show the panel as usual. Some cases were fixed; others may remain. *Affects:* all versions we tried (seen on 1.4 and 1.0). Issue [#1395](https://github.com/justinehler/OpenMT2001/issues/1395).
- **The game can freeze for a few seconds when a building is started, appears or is completed.** It carries on by itself. Being fixed; no issue number yet.
- **The dates in the save list are shown in UTC,** not your local time. No issue yet.
- **Loading a save may not restore the exact view you were in when you saved.** The engine restores the city, but part of how the original switched views when loading is not reproduced yet. Issue [#20](https://github.com/justinehler/OpenMT2001/issues/20).

- **The economy of a new game is easier than the original's.** In a new game started in OpenMT2001, business rents and building values start lower than in the original game (about half). Games loaded from saves made by the original are not affected. A fix is in progress.

## Game versions 1.0, 1.2 and 1.3

All four versions play by the 1.4 rules. Choosing an older source does **not** give you the old rules.

- **Some tutorials on older versions are not fully tested.** In our tests: all 13 tutorials finished on 1.2 and 1.4, but only 9 of 13 on 1.0 (four were not played), and the 1.3 tutorials have not been played through. On 1.2 the last tutorial showed a warning about an unsupported tutorial autosave. *Affects:* 1.0, 1.2, 1.3. No issue yet (see also #1402 and #1395 above).
- **Fewer cities and rule sets are available on older versions.** You only see what your copy's own files provide. *Affects:* 1.0, 1.2, 1.3. See [docs/ALPHA.md](ALPHA.md#modes-and-current-limits).
- **Some save and load cases were not tested on older versions.** Starting a city, playing a day, saving, quitting and loading worked in our tests on all four versions. Not yet tested: loading a save in a fresh start on 1.3, and saving during an active auction on 1.0, 1.2 and 1.3. No issue yet.

## Interface

- **City locator and commission poll maps are incomplete.** Civic icons, block names and moving dots are missing, some city buildings are drawn white instead of grey, the highlight of what you are locating does not flash as in the original, and the commission poll map shows no building shapes. The page titles and some text are aligned differently. Issue [#474](https://github.com/justinehler/OpenMT2001/issues/474).
- **Some hover highlights, captions and status text update less than in the original.** The original updates parts of the interface on a regular timer; the engine does not do all of that yet, so some highlights or status lines may be missing or late. Issues [#44](https://github.com/justinehler/OpenMT2001/issues/44) and [#43](https://github.com/justinehler/OpenMT2001/issues/43).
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
- **Tested only on a virtual machine so far** (Windows 11, software graphics) and in the project's automatic tests, not on a real graphics card. Please tell us what you see. No issue yet.
- **Not tested:** installing for all users, upgrading over an older install, and the option to delete saves when uninstalling. By default uninstalling keeps your saves and settings. No issue yet.

### Linux

- **Needs glibc 2.35 or newer** (Ubuntu 22.04, Debian 12 and newer). Older systems cannot start it.
- **The setup windows need `zenity` (or `kdialog`).** The `.deb` and `.rpm` packages ask your package manager to install it; the `.AppImage` and `.tar.gz` do not bring it. Without it OpenMT2001 opens one small window of its own that says what to install (and prints the same text if you started it from a terminal). *Workaround:* install `zenity` (`sudo apt install zenity`, `sudo dnf install zenity`, `sudo pacman -S zenity`) and start again, or set up from a terminal with `--setup --source`.
- **Not tested on a real desktop:** double-clicking the AppImage in a file manager, and the menu entry after installing the `.deb` or `.rpm`. Wayland has not been tested. No issue yet.
- **There is no automatic log file on Linux.** Start the game from a terminal to see messages.

### macOS

- **Apple silicon only.** Intel Macs are not supported.
- **Not yet opened on a real Mac by a tester.** The build system checked that the app is signed, notarized and accepted by Gatekeeper, but nobody has double-clicked it on a physical Mac. If macOS says the app is damaged, see the [alpha tester guide](ALPHA.md#first-launch) and tell us. No issue yet.

## Fixed recently (nightlies of 2026-12-06)

These were reported earlier and are fixed in the nightlies of 6 December (main cca96c8, 1f7f77c, 860059d and b3fc217). If you still see one, please [report it](https://github.com/justinehler/OpenMT2001/issues/new/choose).

- An auction room opening while you were in Strategic View ended the game ([#1454](https://github.com/justinehler/OpenMT2001/issues/1454)), and a save made while an auction room was open did not load.
- The game ending when its window was minimised, resized or lost its surface (#1448). *Not provoked on Linux; please tell us if you see it on your computer.*
- A failed save or autosave ended the game, and a save to a read-only or full folder showed nothing (#1440).
- A loaded game could end a minute later with a "retained surface layout changed" message ([#1452](https://github.com/justinehler/OpenMT2001/issues/1452), fixed; please report if you see it).
- The tutorial that teaches the camera (tutorial 7) could not be completed, and the right-button camera drag did nothing there ([#1407](https://github.com/justinehler/OpenMT2001/issues/1407)).
- A Skirmish map that had been deleted from disk ended the game on Start (#1453).
- The first panel of a new city said "Version 1.4" on 1.0, 1.2 and 1.3 copies; it now names the version you are running ([#1393](https://github.com/justinehler/OpenMT2001/issues/1393)).
- Pressing Escape (or Space, Enter or a click) while the 3D intro was still loading could close the game; it now opens the menu ([#1456](https://github.com/justinehler/OpenMT2001/issues/1456)).
- Starting a second copy of the game on a profile that another copy already holds gave no warning and let saves overwrite each other; the second copy now refuses to start (#1486).
- Older game versions showed false "check your files" banners; Load Game errors now name the file (#1468, #1450).
- Setup wording and errors: wrong folder, file or patch choices now give a plain message that says what to pick instead; an incomplete game folder is reported before the patch question and with a warning; the copy window has its words in its body; setup windows are shorter and the file chooser opens somewhere useful; running setup again says a game is already set up (#1428 to #1438, #1455, #1469).
- Setup now looks for an installed game and for a game disc or ISO in the usual places and offers what it finds (#1442).
- Linux without `zenity`: a double-click showed nothing; the game now opens one small window of its own with the install commands (#1427).
- A damaged save or profile file gave no reason on screen; it is now kept and reported (#1460, #1461).
- Saves written by OpenMT2001 are now accepted by the original 1.4 (#1441). Saves from the original already loaded in OpenMT2001.
- Trees in the beginner cities looked smaller and paler than the original's (#356, #1481).
- On Linux the last setup window was too tall for a small screen, and Cancel was read as a failure (#1421, #1422).
- Choosing the wrong folder, file or patch in setup showed text written for developers and no way forward; an incomplete game folder was announced as found and offered **Start game**; setup left every earlier prepared copy on disk; the copy window had no words in its body; file choosers opened on an empty "Recent" list; several setup windows were too tall for a small screen (#1428, #1429, #1430, #1431, #1433, #1435, #1436, #1437, #1438). Setup now says in plain words what is wrong and what to do, offers the disc image or game folder it finds beside your pick, lists missing game files before **Start game**, and removes the earlier copies it made.
- A game folder missing `scripts/GAMESTART/hub.lua` told you setup would open next time and then never opened it (#1445).

---

## How to add an entry

Keep one entry per problem. Say what the player sees, which versions or systems it affects, a workaround if there is one, and the issue number. Put it under the closest heading. Do not paste text, names or pictures from the game. Update the "Last checked" line at the top when you re-check the list against a new nightly.
