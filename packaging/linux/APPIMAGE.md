# Linux AppImage packaging

The recommended single-file download is `openmt2001-linux-x86_64.AppImage`.
The `.tar.gz` remains the portable folder distribution. Downloaded AppImages
may need **Properties → Permissions → Allow executing file as program** before
opening them in a file manager.

`build-appimage.py` consumes the staged portable Linux folder, preserves its
licences and corresponding FFmpeg source under `usr/share/doc/openmt2001`, and
copies only the engine and FFmpeg into `usr/bin`. It does not bundle zenity,
GTK, Vulkan, ALSA, X11 or Wayland libraries. Desktop services, display/graphics
drivers and audio support come from the host.

Local CLI smoke tests passed in rootless `ubuntu:22.04`, `ubuntu:24.04`,
`debian:12` and `fedora:40` containers with only the ALSA package added
(`libasound2`, `libasound2t64` on Ubuntu 24.04, or `alsa-lib` on Fedora).
Both extraction commands below successfully printed the engine version.
`ldd` showed these direct host requirements: the engine needs `libasound.so.2`,
`libm.so.6`, `libgcc_s.so.1`, `libc.so.6` and `ld-linux-x86-64.so.2`; FFmpeg
needs `libm.so.6`, `libc.so.6` and the same loader. Both payload binaries were
checked against the GLIBC 2.35 ceiling. No container had `/dev/fuse`; normal
launch failed with status 127, while the explicit extraction paths worked.

The build uses versioned upstream assets and verifies both SHA-256 hashes in
`build-appimage.py` before executing appimagetool:

- [appimagetool 1.9.1](https://github.com/AppImage/appimagetool/releases/tag/1.9.1)
- [type2-runtime 20251108](https://github.com/AppImage/type2-runtime/releases/tag/20251108)

The runtime is supplied with `--runtime-file`, avoiding appimagetool's default
download of the latest runtime. Both appimagetool itself and the resulting
image are run with `--appimage-extract-and-run` in CI, which needs no FUSE.

The selected runtime is static (`ldd` reports `not a dynamic executable`) and
does not require the host's libfuse2. It can select `fusermount3`, as verified
on the build host. Normal launching still requires a usable kernel FUSE device
and mount permissions. In a restricted environment the observed result was
`/usr/bin/fusermount3: mount failed: Permission denied`, followed by
`Cannot mount AppImage, please check your FUSE setup.` There is **no automatic
extraction fallback** in this pinned runtime. Explicit extraction works with:

```sh
./openmt2001-linux-x86_64.AppImage --appimage-extract-and-run --version
# Or extract once, then run the AppDir:
./openmt2001-linux-x86_64.AppImage --appimage-extract
./squashfs-root/AppRun --version
```

A desktop double-click and window launch have not been verified. Command-line
smoke tests establish loading and argument forwarding, not graphics, sound,
desktop integration or game-data setup.
