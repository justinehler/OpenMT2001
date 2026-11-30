# Releasing OpenMT2001

`.github/workflows/package.yml` builds the game on Linux x86-64, Windows
x86-64 and Apple Silicon. Both `alpha.yml` and `release.yml` call it. Only
redistributable engine files are staged; users supply their own game files.

The archive names stay `openmt2001-linux-x86_64.tar.gz`,
`openmt2001-windows-x86_64.zip` and `openmt2001-macos-arm64.tar.gz`.
`SHA256SUMS` covers those three archives. Linux and Windows contain a
`openmt2001-<target>/` folder with the executable, documentation, `COMMIT`
and `licenses/`. macOS contains `OpenMT2001.app`, with executables in
`Contents/MacOS` and documentation/licenses in `Contents/Resources`.

## Testing and publishing

1. Open a PR changing `package.yml`, either caller, or `packaging/`. The
   alpha PR path trigger runs all packaging jobs and uploads archives and
   `SHA256SUMS`; the nightly publish job is skipped. Download the workflow
   artifacts and inspect their file lists (also printed by the archive step).
2. After review and merge, manually dispatch **Versioned release** against
   the desired branch for an artifact-only rehearsal. A dispatch against a
   tag also cannot publish. Verify `sha256sum --check SHA256SUMS` after
   downloading and extracting the workflow artifacts into one directory.
3. When a release is approved, push its existing reviewed commit as a new
   `v<version>` tag. Only a **push event on a `v*` tag** can create a versioned
   GitHub Release. The publish job verifies the checksums and requires the
   tag to exist; it does not create or replace tags or overwrite releases.

The scheduled alpha (and an alpha dispatch on `main`) keeps replacing the
`nightly` pre-release exactly as before. Never dispatch alpha on `main` as
a packaging test. Branch alpha dispatches produce artifacts only.

Tagged builds use the tag without its leading `v` as their version; other
builds use `crates/game/Cargo.toml`'s package version. `OPENMT_VERSION` and
`OPENMT_COMMIT` are embedded at build time. Local builds use the package
version and Git HEAD (or `unknown` when built without Git metadata).
The **startup stderr log** shows the version and full commit; the **native
OS window title bar** shows the version and short commit through menu,
intro and city title changes. No labels are drawn onto original screens.

## Package integration hooks

The shared workflow reserves these hooks, owned by the separate macOS and
FFmpeg packaging changes. Until those changes land, the FFmpeg executable
and macOS app metadata are not supplied by this workflow alone.

- `bash packaging/build-ffmpeg.sh TARGET OUTPUT_DIR` builds the pinned LGPL
  FFmpeg into `OUTPUT_DIR/ffmpeg[.exe]` and its notices into
  `OUTPUT_DIR/licenses/`. Staging copies it beside `openmt2001[.exe]` (inside
  `Contents/MacOS` on macOS). A supplied binary without notices fails staging.
- `bash packaging/macos-app.sh APP_PATH VERSION COMMIT` completes metadata
  and icons in the staged `.app`. Its engine and FFmpeg executables are
  already in place. Signing and archiving happen after this hook; it must
  not sign or archive separately. The hook must provide `Contents/Info.plist`
  before signing can run.

## Optional signing

Unsigned builds succeed without secrets. macOS signing and notarization
are skipped on every PR and whenever **any** required secret is missing.
To enable both on a non-PR build, configure these repository secrets:

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE_P12_BASE64` | Base64-encoded Developer ID Application certificate and private key (.p12) |
| `MACOS_CERTIFICATE_PASSWORD` | Password protecting that .p12 |
| `MACOS_SIGNING_IDENTITY` | Developer ID Application signing identity |
| `MACOS_NOTARY_APPLE_ID` | Apple ID authorized for notarization |
| `MACOS_NOTARY_PASSWORD` | App-specific password for that Apple ID |
| `MACOS_NOTARY_TEAM_ID` | Apple Developer team ID |

`packaging/sign-macos.sh` imports the certificate into a temporary keychain,
signs **every Mach-O file** (including bundled FFmpeg and libraries) with
hardened runtime and a secure timestamp, then signs nested bundles and the
outer `.app`. It verifies the signatures, submits a ZIP with `notarytool`,
requires an Accepted response, and staples and validates the ticket before
the final archive/checksums are generated. Its exit trap deletes the
keychain, certificate and notarization scratch; credentials are never
printed. Incomplete credentials skip signing; failures with complete
credentials fail the job instead of silently publishing an unsigned build.
See Apple's [notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow).

The Windows signing step is an explicit disabled Authenticode placeholder.
It currently uses no credentials and always ships unsigned. No certificate
installation, repository settings changes or secret creation is automated.
