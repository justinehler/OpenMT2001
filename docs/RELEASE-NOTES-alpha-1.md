# OpenMT2001 alpha 1

**[DRAFT: not yet published]**

This is a draft of the release notes for the first alpha. Details such as the build commit and the date are filled in when it is published. The lists below follow [docs/KNOWN-ISSUES.md](KNOWN-ISSUES.md) as checked against the nightly of 2026-12-06 (build 4512610); recheck them before publishing.

## What this is

OpenMT2001 is a free, open-source engine that lets you play your own copy of *Monopoly Tycoon* (2001) on a modern computer. You buy city blocks, build businesses, set prices and compete with rival tycoons.

It is free. Its own code is under the MIT licence, and it contains none of the original game's code, text, art, sound or video; setup reads those from your own copy. We cannot give legal advice about your copy of the game.

This is an **alpha**. You can start a city and play, but it is not finished. Some parts differ from the original game, and some parts are missing. We would like your help finding the rough edges.

## What you need

- **Your own copy of Monopoly Tycoon.** OpenMT2001 does not include the game and does not download it, and the project cannot help you find a copy. Versions **1.0, 1.2, 1.3 and 1.4** are recognised. **1.4 is preferred.** All versions play by the 1.4 rules, so an older copy does not give you the old rules.
- Your game as an installed folder, a disc (or a copy of its folders) or an ISO image. For 1.2, 1.3 or 1.4 from a disc you can give setup your own patch file. You do not need to make an ISO from a disc first. A physical disc drive and digital-store copies are not yet tested.
- **Disk space:** each download is about 20 to 35 MB. When you set up from a disc or an ISO, setup copies game files into a private folder and tells you how much space it needs before it starts. We have not published a figure. Memory needs are not yet measured.
- **Windows:** 64-bit Windows with a graphics driver. Only tried on Windows 11 in a virtual machine so far.
- **Linux:** 64-bit Intel/AMD, glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and newer), a desktop with a graphics driver that supports Vulkan, working sound (ALSA), and `zenity` (a small helper program) for the setup window. The `.deb` and `.rpm` packages install it for you.
- **Mac:** Apple silicon only. Intel Macs are not supported.

OpenMT2001 reads your copy as data. It never runs the original program and never changes your original files.

## Download

A "nightly" is a build made automatically from the newest code; the file names stay the same each time. All files are on the [nightly pre-release page](https://github.com/justinehler/OpenMT2001/releases/tag/nightly). That page shows which build it contains. A nightly is the latest build, not a tested release: it is published whatever state the code is in, and it can contain mistakes that were not there in an earlier one.

| Your computer | Recommended file | Other files |
| --- | --- | --- |
| Windows | `openmt2001-windows-x86_64-setup.exe` | `openmt2001-windows-x86_64.zip` (extract the whole zip first) |
| Linux | `openmt2001-linux-x86_64.AppImage` | `.deb` (Ubuntu, Debian, Mint), `.rpm` (Fedora, openSUSE), `.tar.gz` |
| Mac (Apple silicon) | `openmt2001-macos-arm64.dmg` | `openmt2001-macos-arm64.tar.gz` |

**Windows:** the download is not code-signed, so Windows shows "Windows protected your PC". Click **More info**, then **Run anyway**. The warning means Windows does not recognise the publisher. The Linux downloads are not signed either.

**Mac:** when the build's signing step succeeded, the build system reports that the app is signed and notarized by the developer; otherwise the file is unsigned. Opening it on a real Mac as a new user has not yet been verified. If macOS blocks it, open System Settings, Privacy & Security, and click **Open Anyway**.

**Check your download.** Download `SHA256SUMS` from the same page. Compute the SHA-256 of your file and compare it with the matching line in `SHA256SUMS` (all 64 characters must match). If they differ, download both files again.

- Linux: `sha256sum openmt2001-linux-x86_64.AppImage`
- macOS: `shasum -a 256 openmt2001-macos-arm64.dmg`
- Windows PowerShell: `Get-FileHash .\openmt2001-windows-x86_64-setup.exe -Algorithm SHA256`

These checks catch damaged or mixed-up downloads. They are not signatures. [docs/ALPHA.md](ALPHA.md#check-your-download) has the full steps.

## First start

1. Start OpenMT2001 (Windows: Start menu; Linux: double-click the AppImage or use the app menu; Mac: Applications).
2. A setup window looks for your game in the usual places and offers what it finds ("Use this one" or "Choose another"). If it finds nothing, choose **Folder or disc** (an installed game folder, a disc or a copy of its folders) or **ISO file**, and browse to it yourself. An installed game folder is the one that contains `mc.exe`. On Windows the buttons are Yes, No and Cancel; the question says what each means.
3. If setup asks, choose a language.
4. If you want, give setup your own patch file for 1.2, 1.3 or 1.4, or choose **Skip patch**.
5. Read the summary. It tells you which version will be used and lists any missing game files. Then start the game.

Setup copies what it needs into a private folder and never changes your original files. An installed game folder is used where it is, so do not move or uninstall it. To choose a different game later, start OpenMT2001 with `--setup` (see [docs/ALPHA.md](ALPHA.md)).

## What works

- Setup from an installed folder, a disc folder or an ISO, with an optional patch, for 1.0, 1.2, 1.3 and 1.4. An unpatched 1.0 disc copy works too.
- Intro, player profiles, and new cities in Sandbox, Campaign and Skirmish.
- The tutorials (see below for the ones with problems).
- Building, buying, auctions, rival players, winning and losing.
- Saving and loading. Saves from the original 1.0, 1.2, 1.3 and 1.4 load (the 1.0 case was tested without a game window so far). Saves written by a current build of OpenMT2001 loaded in the original 1.4 in one test under Wine; this is not widely tested.
- Sound, movies and compressed music through the decoder that comes with the download.

These were checked by the project's own testing. Not every feature was tried on every game version (see below), and few outside players and computers have tried it.

## What does not work yet

- Tutorials on 1.0, 1.2 and 1.3 are not fully tested. All 13 finished on 1.2 and 1.4 in our tests, 9 of 13 on 1.0, and the 1.3 tutorials have not been played through.
- Some interface panels are not wired up yet, and a few look different from the original (some building details and bridges).
- The picture differs from the original in places (some building details, trees, bridges).
- New games start with lower business rents and building values than the original (about half). A fix is in progress.
- Multiplayer is experimental. It works only between OpenMT2001 players with the same build, is not encrypted, and cannot connect to the original game. Use it on a private network.
- No Intel Macs.
- Windows and Linux downloads are not code-signed.
- Real disc drives, digital-store copies, Wayland on Linux and a real Mac are not yet tested.

## What is not proven

We would rather say this plainly than let you find out. All of it is about what was **not** checked, not about things known to be broken.

- **No real Mac.** The build system shows that the Mac app is signed, notarized and accepted by Gatekeeper. Nobody has double-clicked it on a physical Mac. Intel Macs are not built at all.
- **Windows only in a virtual machine.** Every Windows test ran in a Windows 11 virtual machine with software graphics, not on a real graphics card. The installer (current user and all users), the uninstaller, setup from a disc and an ISO, saving and loading all worked there. Performance and graphics on real hardware are unknown.
- **Linux only in tests, not on a real desktop.** Setup, a game, a save and a load were tested on a real graphics card with the portable `.tar.gz`. The AppImage, `.deb` and `.rpm` were tested in containers and by installing, not by double-clicking them in a file manager or opening them from an application menu. Wayland and a Linux machine without `zenity` on a full desktop are untested.
- **No physical disc drive, no 1.4 disc, no digital-store copy.** A 1.0 disc and ISO were tested. Other copies are recognised from their files but have not been run.
- **Multiplayer is experimental.** It is for OpenMT2001 players on the same build on a private network, is not encrypted and was only lightly tested.
- **New games start with lower business rents and building values than the original** (about half) until a fix is in a nightly (see above).
- **Few outside players.** Everything here was checked by the project itself.

## Known issues

Examples you may meet: the game can freeze for a few seconds when a building starts or finishes; the objective box of some Campaign and Skirmish levels can show a code like `%c3000` instead of a money amount; Options can fail to open if you press it just as an auction window opens (press it again); while paused, a click on a block does nothing; tutorial 13 can show an autosave failure banner past midnight; save-list dates are in UTC.

The full list, with issue numbers and workarounds, is in [docs/KNOWN-ISSUES.md](KNOWN-ISSUES.md).

## Uninstall

Windows installer: Settings, Apps, OpenMT2001. Your saves and settings are kept unless you tick the delete box (an installer from a nightly built on 2026-12-06 or later; older ones ignore the box). Zip, AppImage and `.tar.gz`: delete the folder or file. `.deb` and `.rpm`: remove the package `openmt2001`. Mac: drag the app to the Bin. Saves and settings stay in the folders listed below until you delete them. Your original game is never touched.

## Reporting bugs

Please use the [bug report form](https://github.com/justinehler/OpenMT2001/issues/new/choose). You need a free GitHub account. The form asks for your system, the file you downloaded, your game version, the build shown in the window title (or in `--version`) and the last 50 lines of the log. The project cannot promise an answer or a fix.

- Logs: Windows `%LOCALAPPDATA%\OpenMT2001\openmt2001.log`; macOS `~/Library/Logs/OpenMT2001/openmt2001.log`; Linux has no automatic log file, so start from a terminal.
- Saves: Windows `%LOCALAPPDATA%\OpenMT2001\`; Linux `~/.local/share/openmt2001/`; macOS `~/Library/Application Support/OpenMT2001/`.

Screenshots of OpenMT2001's own windows and error messages are welcome; describe anything that shows the game's own art or text in words instead. **Never attach your game files, installers, patches or saves.** Logs contain folder paths from your computer (your user name, where the game is installed): look through them and replace personal names and paths before you post.

## Thanks / credits

OpenMT2001 is made by Justin Ehler. It uses third-party components that keep their own licences; see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). *Monopoly Tycoon* is the work of its original makers. OpenMT2001 is an independent project and is not affiliated with or endorsed by them.

Thank you to everyone who tries this alpha and tells us what they found.

## Checksums

Verify with `SHA256SUMS` as described under [Download](#download). The published list covers every file on the release page.
