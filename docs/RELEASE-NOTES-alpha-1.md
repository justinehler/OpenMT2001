# OpenMT2001 alpha 1

**[DRAFT: not yet published]**

This is a draft of the release notes for the first alpha. Details such as the build commit and the date are filled in when it is published.

## What this is

OpenMT2001 is a free, open-source engine that lets you play your own copy of *Monopoly Tycoon* (2001) on a modern computer. You buy city blocks, build businesses, set prices and compete with rival tycoons.

This is an **alpha**. You can start a city and play, but it is not finished. Some parts differ from the original game, and some parts are missing. We would like your help finding the rough edges.

## What you need

- **Your own copy of Monopoly Tycoon.** OpenMT2001 does not include the game and does not download it. Versions **1.0, 1.2, 1.3 and 1.4** are recognised. **1.4 is preferred.** All versions play by the 1.4 rules.
- Your game as an installed folder, a disc (or a copy of its folders) or an ISO image. For 1.2, 1.3 or 1.4 from a disc you can give setup your own patch file.
- **Windows:** 64-bit Windows with a graphics driver.
- **Linux:** 64-bit Intel/AMD, glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and newer), a desktop with a Vulkan-capable graphics driver, and `zenity` for the setup window.
- **Mac:** Apple silicon only. Intel Macs are not supported.

OpenMT2001 reads your copy as data. It never runs the original program and never changes your original files.

## Download

All files are on the [nightly pre-release page](https://github.com/justinehler/OpenMT2001/releases/tag/nightly). That page shows which build it contains.

| Your computer | Recommended file | Other files |
| --- | --- | --- |
| Windows | `openmt2001-windows-x86_64-setup.exe` | `openmt2001-windows-x86_64.zip` (extract the whole zip first) |
| Linux | `openmt2001-linux-x86_64.AppImage` | `.deb` (Ubuntu, Debian, Mint), `.rpm` (Fedora, openSUSE), `.tar.gz` |
| Mac (Apple silicon) | `openmt2001-macos-arm64.dmg` | `openmt2001-macos-arm64.tar.gz` |

**Windows:** the download is not code-signed, so Windows shows "Windows protected your PC". Click **More info**, then **Run anyway**. The warning means Windows does not recognise the publisher. The Linux downloads are not signed either.

**Mac:** the app is signed and notarized by the developer. This has been checked by the build system. Opening it on a real Mac as a new user has not yet been verified.

**Check your download.** Download `SHA256SUMS` from the same page. Compute the SHA-256 of your file and compare it with the matching line in `SHA256SUMS` (all 64 characters must match). If they differ, download both files again.

- Linux: `sha256sum openmt2001-linux-x86_64.AppImage`
- macOS: `shasum -a 256 openmt2001-macos-arm64.dmg`
- Windows PowerShell: `Get-FileHash .\openmt2001-windows-x86_64-setup.exe -Algorithm SHA256`

These checks catch damaged or mixed-up downloads. They are not signatures.

## First start

1. Start OpenMT2001 (Windows: Start menu; Linux: double-click the AppImage or use the app menu; Mac: Applications).
2. A setup window asks where your game is: an installed folder, a disc or its folders, or an ISO image. You browse to it yourself.
3. If you want, give setup your own patch file for 1.2, 1.3 or 1.4. You can skip this.
4. Read the summary. It tells you which version will be used. Then start the game.

Setup copies what it needs into a private folder and never changes your original files. An installed game folder is used where it is, so keep it available.

## What works

- Setup from an installed folder, a disc folder or an ISO, with an optional patch, for 1.0, 1.2, 1.3 and 1.4.
- Intro, player profiles, and new cities in Sandbox, Campaign and Skirmish.
- The tutorials (see below for the ones with problems).
- Building, buying, auctions, rival players, winning and losing.
- Saving and loading.
- Sound, movies and compressed music through the decoder that comes with the download.

These were checked by the project's own testing on all four game versions. Not yet verified by many outside players and computers.

## What does not work yet

- Some tutorials on 1.0, 1.2 and 1.3 are not complete or skip steps. Some show an empty information panel.
- Some interface panels are not wired up yet, and a few look different from the original.
- The picture differs from the original in places (some building details, trees, bridges).
- Multiplayer is experimental. It works only between OpenMT2001 players with the same build, is not encrypted, and cannot connect to the original game.
- Saves made by OpenMT2001 are not expected to load in the original game.
- No Intel Macs.
- Windows and Linux downloads are not code-signed.

## Known issues

The full list is in [docs/KNOWN-ISSUES.md](KNOWN-ISSUES.md).

## Reporting bugs

Please use the [bug report form](https://github.com/justinehler/OpenMT2001/issues/new/choose). It asks for your system, the file you downloaded, your game version, the build shown in the window title (or in `--version`) and the last 50 lines of the log.

- Logs: Windows `%LOCALAPPDATA%\OpenMT2001\openmt2001.log`; macOS `~/Library/Logs/OpenMT2001/openmt2001.log`; Linux has no automatic log file, so start from a terminal.
- Saves: Windows `%LOCALAPPDATA%\OpenMT2001\`; Linux `~/.local/share/openmt2001/`; macOS `~/Library/Application Support/OpenMT2001/`.

Screenshots of OpenMT2001's own windows and error messages are welcome; describe anything that shows the game's own art or text in words instead. **Never attach your game files, installers, patches or saves.** Remove personal names and folder paths from anything you paste.

## Thanks / credits

OpenMT2001 is made by Justin Ehler. It uses third-party components that keep their own licences; see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). *Monopoly Tycoon* is the work of its original makers. OpenMT2001 is an independent project and is not affiliated with or endorsed by them.

Thank you to everyone who tries this alpha and tells us what they found.

## Checksums

Verify with `SHA256SUMS` as described under [Download](#download). The published list covers every file on the release page.
