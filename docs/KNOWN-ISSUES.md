# Known issues

Last checked against the nightly of 2026-12-06 (built from main cca96c8).

This is the list of problems we know about in the alpha, in plain words. It is built from the project's open issues and from the project's own test runs. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose). For what works, see the [README](../README.md#what-works-and-what-does-not-yet). For setup and data folders, see the [alpha tester guide](ALPHA.md).

Every entry shows what you see, which versions or systems it affects, a workaround if we know one, and the issue number. "No issue yet" means we saw it in testing but have not filed it.

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Interface](#interface) | [Graphics](#graphics) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific) | [Fixed recently](#fixed-in-the-nightly-of-2026-12-06)

## Setup and first run

- **If setup does not find your game by itself, you browse to it.** This nightly first looks for an installed game and for a mounted disc and offers what it finds; if you have an ISO, a copied disc folder or the game somewhere unusual, choose it yourself. On Linux the file chooser starts in an empty "Recent" list instead of your Downloads or home folder ([#1437](https://github.com/justinehler/OpenMT2001/issues/1437)). The new search has had little testing on other computers.
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.
- **Setup is easy to get wrong when you choose the wrong thing.** If you pick a folder or file that is not a usable copy of the game, or a patch file that does not fit, the message is written for developers and does not say what to pick instead ([#1428](https://github.com/justinehler/OpenMT2001/issues/1428), [#1429](https://github.com/justinehler/OpenMT2001/issues/1429), [#1433](https://github.com/justinehler/OpenMT2001/issues/1433)). A game folder with files missing can be announced as found, and setup can offer **Start game** without a warning ([#1430](https://github.com/justinehler/OpenMT2001/issues/1430), [#1431](https://github.com/justinehler/OpenMT2001/issues/1431)). *Workaround:* choose the top folder of your installed game or the `.iso` file itself, and use your own complete copy.
- **Setup wording is rough in places.** The patch question names only "1.4" without saying why a patch helps ([#1432](https://github.com/justinehler/OpenMT2001/issues/1432)); on Linux the copy window shows its words only in the title bar ([#1436](https://github.com/justinehler/OpenMT2001/issues/1436)), error windows are cut in the middle of words ([#1434](https://github.com/justinehler/OpenMT2001/issues/1434)), most setup windows are tall and narrow on a small screen ([#1438](https://github.com/justinehler/OpenMT2001/issues/1438)), and running setup a second time does not say that a game is already set up ([#1435](https://github.com/justinehler/OpenMT2001/issues/1435)).

## Gameplay

- **In tutorials 1, 2 and 11 the information panel at the top left can be empty** while a block or building is selected, and in tutorial 11 one instruction can be skipped. Normal games show the panel as usual. Some cases were fixed; others may remain. *Affects:* all versions we tried (seen on 1.4 and 1.0). Issue [#1395](https://github.com/justinehler/OpenMT2001/issues/1395).
- **Pressing Escape while the 3D intro is still loading can close the game.** *Workaround:* wait for the intro to appear, then press Escape. Fixed on the development branch ([#1456](https://github.com/justinehler/OpenMT2001/issues/1456)); it will be in the next nightly.
- **The game can freeze for a few seconds when a building is started, appears or is completed.** It carries on by itself. Being fixed; no issue number yet.
- **After you load a save the cash figure can show a wrong value until a little game time has passed, and the left panel shows the Welcome text.** No issue yet.
- **The dates in the save list are shown in UTC,** not your local time. No issue yet.
- **A damaged save or profile file gives no reason on screen.** Choosing a damaged save in the Load Game list can do nothing visible, and damaged profile files give a vague message ([#1460](https://github.com/justinehler/OpenMT2001/issues/1460), [#1461](https://github.com/justinehler/OpenMT2001/issues/1461)). *Workaround:* keep backups of your saves.
- **Do not run two copies of the game on the same profile.** There is no warning, and their saves overwrite each other. No issue yet.
- **Loading a save may not restore the exact view you were in when you saved.** The engine restores the city, but part of how the original switched views when loading is not reproduced yet. Issue [#20](https://github.com/justinehler/OpenMT2001/issues/20).
- **Saves from this engine cannot be loaded by the original game.** Saves from the original game load in OpenMT2001, but not the other way round. *Workaround:* keep your original saves backed up and use OpenMT2001 profiles for engine saves. Issue [#1441](https://github.com/justinehler/OpenMT2001/issues/1441).

## Game versions 1.0, 1.2 and 1.3

All four versions play by the 1.4 rules. Choosing an older source does **not** give you the old rules.

- **The first panel of a new city can name version 1.4 on 1.0, 1.2 and 1.3.** We do not yet know whether the original shows the same text for those installs. *Affects:* 1.0, 1.2, 1.3. Issue [#1393](https://github.com/justinehler/OpenMT2001/issues/1393).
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
- **Some buildings and trees are missing or look different in one of the beginner cities** (a few empty lots, and trees that look fewer, smaller and paler). Issue [#356](https://github.com/justinehler/OpenMT2001/issues/356).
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

## Fixed in the nightly of 2026-12-06

These were reported earlier and are fixed in the nightly built from main cca96c8. If you still see one, please [report it](https://github.com/justinehler/OpenMT2001/issues/new/choose).

- An auction room opening while you were in Strategic View ended the game ([#1454](https://github.com/justinehler/OpenMT2001/issues/1454)), and a save made while an auction room was open did not load.
- The game ending when its window was minimised, resized or lost its surface (#1448). *Not provoked on Linux; please tell us if you see it on your computer.*
- A failed save or autosave ended the game, and a save to a read-only or full folder showed nothing (#1440).
- A loaded game could end a minute later with a "retained surface layout changed" message ([#1452](https://github.com/justinehler/OpenMT2001/issues/1452), fixed; please report if you see it).
- The tutorial that teaches the camera (tutorial 7) could not be completed, and the right-button camera drag did nothing there ([#1407](https://github.com/justinehler/OpenMT2001/issues/1407)).
- A Skirmish map that had been deleted from disk ended the game on Start (#1453).
- On Linux the last setup window was too tall for a small screen, and Cancel was read as a failure (#1421, #1422).

---

## How to add an entry

Keep one entry per problem. Say what the player sees, which versions or systems it affects, a workaround if there is one, and the issue number. Put it under the closest heading. Do not paste text, names or pictures from the game. Update the "Last checked" line at the top when you re-check the list against a new nightly.
