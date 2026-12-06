# Known issues

Last checked against nightly of 2026-12-05 (built from main f5b0c43).

This is the list of problems we know about in the alpha, in plain words. It is built from the project's open issues and from the project's own test runs. If you hit something that is not here, please [open a bug report](https://github.com/justinehler/OpenMT2001/issues/new/choose). For what works, see the [README](../README.md#what-works-and-what-does-not-yet). For setup and data folders, see the [alpha tester guide](ALPHA.md).

Every entry shows what you see, which versions or systems it affects, a workaround if we know one, and the issue number. "No issue yet" means we saw it in testing but have not filed it.

Contents: [Setup and first run](#setup-and-first-run) | [Gameplay](#gameplay) | [Game versions 1.0, 1.2 and 1.3](#game-versions-10-12-and-13) | [Interface](#interface) | [Graphics](#graphics) | [Multiplayer](#multiplayer) | [Windows, Linux and macOS](#platform-specific)

## Setup and first run

- **Linux: the last setup window can be too tall for a small screen.** The summary window at the end of setup grows with the text. On a 1024x768 screen the **Start game** and **Cancel setup** buttons can be pushed below the bottom edge, most often with a 1.2 or 1.3 copy and also with 1.4 plus a patch. *Affects:* Linux, 1.2 and 1.3 (some 1.4 with patch). *Workaround:* in our tests pressing **Return** chose **Start game**. A screen taller than 768 pixels shows all buttons. Issue [#1421](https://github.com/justinehler/OpenMT2001/issues/1421).
- **Linux: pressing Cancel in setup can show a wrong "install zenity" message.** On systems without a desktop message bus (minimal desktops, remote sessions) a normal Cancel is treated as a failure, and the message tells you to install `zenity` even though it is already installed. *Affects:* Linux. *Workaround:* ignore the message and start OpenMT2001 again. Issue [#1422](https://github.com/justinehler/OpenMT2001/issues/1422).
- **Setup does not look for your game.** You browse to your installed folder, disc or ISO yourself. On Linux the file chooser starts in an empty "Recent" list instead of your Downloads or home folder ([#1437](https://github.com/justinehler/OpenMT2001/issues/1437)), and a mounted disc is not found automatically. *Workaround:* browse to the folder, disc or `.iso` file. No issue yet.
- **Windows: the setup questions use Yes, No and Cancel buttons.** The question text says what each button means (for example "Yes: Folder or disc. No: ISO file."). *Affects:* Windows. No issue yet.
- **Windows: file paths in setup windows can look odd** (a `\\?\` at the start, or a mix of `\` and `/`). This is cosmetic. *Affects:* Windows. No issue yet.
- **Setup is easy to get wrong when you choose the wrong thing.** If you pick a folder or file that is not a usable copy of the game, or a patch file that does not fit, the message is written for developers and does not say what to pick instead ([#1428](https://github.com/justinehler/OpenMT2001/issues/1428), [#1429](https://github.com/justinehler/OpenMT2001/issues/1429), [#1433](https://github.com/justinehler/OpenMT2001/issues/1433)). A game folder with files missing can be announced as found, and setup can offer **Start game** without a warning ([#1430](https://github.com/justinehler/OpenMT2001/issues/1430), [#1431](https://github.com/justinehler/OpenMT2001/issues/1431)). *Workaround:* choose the top folder of your installed game or the `.iso` file itself, and use your own complete copy.
- **Setup wording is rough in places.** The patch question names only "1.4" without saying why a patch helps ([#1432](https://github.com/justinehler/OpenMT2001/issues/1432)); on Linux the copy window shows its words only in the title bar ([#1436](https://github.com/justinehler/OpenMT2001/issues/1436)), error windows are cut in the middle of words ([#1434](https://github.com/justinehler/OpenMT2001/issues/1434)), most setup windows are tall and narrow on a small screen ([#1438](https://github.com/justinehler/OpenMT2001/issues/1438)), and running setup a second time does not say that a game is already set up ([#1435](https://github.com/justinehler/OpenMT2001/issues/1435)).
- **Setup with an ISO and a patch shows five windows in a row.** Each one is a real step, but it is a lot of clicking. No issue yet.

## Gameplay

- **A tutorial step that asks you to pick a block on the minimap may not react.** Seen on 1.0 in the first tutorial. The block is not selected and the tutorial cannot continue. In our tests a plain click sometimes worked on a quiet computer and sometimes did not, so we have not pinned down whether ordinary mouse use is affected. *Affects:* 1.0 (first tutorial). *Workaround:* press and hold on the minimap square for about a second; otherwise skip to another tutorial or start a city. Issue [#1402](https://github.com/justinehler/OpenMT2001/issues/1402).
- **In tutorials 1, 2 and 11 the information panel at the top left can be empty** while a block or building is selected, and in tutorial 11 one instruction can be skipped. Normal games show the panel as usual. Some cases were fixed; others may remain. *Affects:* all versions we tried (seen on 1.4 and 1.0). Issue [#1395](https://github.com/justinehler/OpenMT2001/issues/1395).
- **Turning the camera by holding the right mouse button may do nothing in the tutorial that teaches it.** Our testers could rotate the camera in normal play, but the tutorial exercise could not be confirmed. The tutorial finishes either way. *Workaround:* the arrow keys pan the camera and Page Down changes its height. Issue [#1407](https://github.com/justinehler/OpenMT2001/issues/1407).
- **Loading a save may not restore the exact view you were in when you saved.** The engine restores the city, but part of how the original switched views when loading is not reproduced yet. Issue [#20](https://github.com/justinehler/OpenMT2001/issues/20).
- **Saves from this engine contain extra data.** Loading them in the original game has not been tested and is not expected to work. *Workaround:* keep your original saves backed up and use OpenMT2001 profiles for engine saves. No issue yet (see [docs/ALPHA.md](ALPHA.md)).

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
- **A closed shop front shows plain glass** instead of the original's sign, shutters and paving, and the selection marks differ slightly. Issue [#424](https://github.com/justinehler/OpenMT2001/issues/424).
- **Some buildings and trees are missing or look different in one of the beginner cities** (a few empty lots, and trees that look fewer, smaller and paler). Issue [#356](https://github.com/justinehler/OpenMT2001/issues/356).
- **Optional picture improvements** (smoother edges, sharper textures, render scale) are planned and partly available through the F10 settings page. The default look aims to match the original. This is a wish list, not a bug. Issue [#653](https://github.com/justinehler/OpenMT2001/issues/653).

## Multiplayer

- **Multiplayer is experimental.** Players using the same OpenMT2001 build can find games on the local network, join by IP address, chat and start a game. It cannot connect to the original game. The connection is neither authenticated nor encrypted, so use it on a private network only. Not every kind of game action is supported yet. Issue [#30](https://github.com/justinehler/OpenMT2001/issues/30).
- **The host and join screens are the engine's own layout, not the original's,** with English labels, and the difficulty of computer players is shown as chat lines. Issue [#190](https://github.com/justinehler/OpenMT2001/issues/190).

## Platform specific

### Windows

- **"Windows protected your PC" appears when you start the installer or the game.** The build is not code-signed. Click **More info**, then **Run anyway**. See the [README](../README.md#get-it) for why.
- **Tested only on a virtual machine so far** (Windows 11, software graphics) and in the project's automatic tests, not on a real graphics card. Please tell us what you see. No issue yet.
- **Not tested:** installing for all users, upgrading over an older install, and the option to delete saves when uninstalling. By default uninstalling keeps your saves and settings. No issue yet.

### Linux

- **Needs glibc 2.35 or newer** (Ubuntu 22.04, Debian 12 and newer). Older systems cannot start it.
- **The setup windows need `zenity`, and without it a double-click shows nothing.** The `.deb` and `.rpm` packages ask your package manager to install it; the `.AppImage` and `.tar.gz` do not bring it. If you start OpenMT2001 from a terminal it prints what to install. *Workaround:* install `zenity` (`sudo apt install zenity`, `sudo dnf install zenity`) and start again. Issue [#1427](https://github.com/justinehler/OpenMT2001/issues/1427).
- **Not tested on a real desktop:** double-clicking the AppImage in a file manager, and the menu entry after installing the `.deb` or `.rpm`. Wayland has not been tested. No issue yet.
- **There is no automatic log file on Linux.** Start the game from a terminal to see messages.

### macOS

- **Apple silicon only.** Intel Macs are not supported.
- **Not yet opened on a real Mac by a tester.** The build system checked that the app is signed, notarized and accepted by Gatekeeper, but nobody has double-clicked it on a physical Mac. If macOS says the app is damaged, see the [alpha tester guide](ALPHA.md#first-launch) and tell us. No issue yet.

---

## How to add an entry

Keep one entry per problem. Say what the player sees, which versions or systems it affects, a workaround if there is one, and the issue number. Put it under the closest heading. Do not paste text, names or pictures from the game. Update the "Last checked" line at the top when you re-check the list against a new nightly.
