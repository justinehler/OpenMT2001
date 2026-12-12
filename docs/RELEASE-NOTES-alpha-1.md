# OpenMT2001 alpha 1

**[DRAFT: not yet published]**

This is a draft of the release notes for the first alpha. The build commit and the date are filled in when it is published.

## What this is

OpenMT2001 is a free, open-source engine that lets you play your own copy of *Monopoly Tycoon* (2001) on Windows, Linux and Apple Silicon Macs. You buy city blocks, build businesses, set prices and compete with rival tycoons. It is free, its own code is under the MIT licence, and it contains none of the original game's code, text, art, sound or video; setup reads those from your own copy. The project is not affiliated with the game's rights holders.

**This is an early alpha, and things will break.** If something does, please tell us (see Reporting bugs below).

## What you need

- **Your own copy of Monopoly Tycoon.** OpenMT2001 does not include the game and does not download it, and the project cannot help you find a copy. Versions **1.0, 1.2, 1.3 and 1.4** are recognised; **1.4 is preferred**. All versions play by the 1.4 rules.
- Your game as an installed folder, a disc (or a copy of its folders) or an ISO image. For 1.2, 1.3 or 1.4 from a 1.0 disc you can give setup your own patch file.
- **Windows:** 64-bit Windows. **Linux:** 64-bit Intel/AMD, glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and newer), a Vulkan graphics driver, ALSA sound, and `zenity` for the setup windows (the `.deb` and `.rpm` install it). **Mac:** Apple silicon only; Intel Macs are not supported.

OpenMT2001 reads your copy as data. It never runs the original program and never changes your original files.

## Download

A "nightly" is the latest build, made automatically from the newest code; it is not a tested release, and the file names stay the same each time. All files are on the [nightly pre-release page](https://github.com/justinehler/OpenMT2001/releases/tag/nightly), which shows which build it contains.

| Your computer | Recommended file | Other files |
| --- | --- | --- |
| Windows | `openmt2001-windows-x86_64-setup.exe` | `openmt2001-windows-x86_64.zip` (extract the whole zip first) |
| Linux | `openmt2001-linux-x86_64.AppImage` | `.deb` (Ubuntu, Debian, Mint), `.rpm` (Fedora, openSUSE), `.tar.gz` |
| Mac (Apple silicon) | `openmt2001-macos-arm64.dmg` | `openmt2001-macos-arm64.tar.gz` |

**Windows:** the download is not code-signed, so Windows shows "Windows protected your PC". Click **More info**, then **Run anyway**. **Mac:** if macOS blocks the app, open System Settings, Privacy & Security, and click **Open Anyway**. **Check your download:** download `SHA256SUMS` from the same page, compute the SHA-256 of your file and compare it with the matching line (all 64 characters must match). [docs/ALPHA.md](ALPHA.md#check-your-download) has the full steps.

## First start

1. **Point setup at your game.** Setup first looks in the usual places (program folders, mounted discs, and disc images in your Downloads, Desktop, Documents and home folders). If it finds a game, choose **Use this one** (or **Choose another**). If it finds nothing, browse to it yourself:
   - **Installed game:** choose **Folder or disc** and pick the game's own folder, the one that contains `mc.exe` and folders named `max`, `scripts` and `language`.
   - **Disc:** put the disc in the drive; setup reads it directly, so you do not need an ISO. Choose **Folder or disc** and pick the drive if setup did not offer it.
   - **ISO image:** choose **ISO file** and pick the `.iso` file.

   On Windows the buttons are labelled **Yes**, **No** and **Cancel**; the question says what each one means.
2. **Language.** If your copy has more than one language, setup asks which one.
3. **Patch (optional).** You can give setup your own patch file to bring a 1.0 copy up to 1.2, 1.3 or 1.4; choose **Skip patch** if you do not have one.
4. Setup copies what it needs and shows a summary with the version it will use. Then start the game.

Setup never changes your original files. An installed game folder is used where it is, so do not move or uninstall it. For experimental LAN and direct-IP multiplayer, see [docs/MULTIPLAYER.md](MULTIPLAYER.md).

## Known issues

The problems we have confirmed, with ways around them, are in [docs/KNOWN-ISSUES.md](KNOWN-ISSUES.md).

## Uninstall

Windows installer: Settings, Apps, OpenMT2001. Your saves and settings are kept unless you tick the delete box. Zip, AppImage and `.tar.gz`: delete the folder or file. `.deb` and `.rpm`: remove the package `openmt2001`. Mac: drag the app to the Bin. Your original game is never touched.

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
