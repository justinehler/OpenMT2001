# Releasing OpenMT2001

`.github/workflows/package.yml` builds the game on Linux x86-64, Windows
x86-64 and Apple Silicon. Both `alpha.yml` and `release.yml` call it. Only
redistributable engine files are staged; users supply their own game files.

Every build produces seven downloads, and `SHA256SUMS` covers each one:

| Platform | Files |
| --- | --- |
| Linux x86-64 | `openmt2001-linux-x86_64.AppImage`, `.deb`, `.rpm` and `.tar.gz` |
| Windows x86-64 | `openmt2001-windows-x86_64-setup.exe` and `.zip` |
| macOS Apple Silicon | `openmt2001-macos-arm64.tar.gz` |

A signed build adds an eighth, `openmt2001-macos-arm64.dmg`, also listed in
`SHA256SUMS`. No unsigned disk image is ever built or published.

The portable Linux and Windows archives contain an `openmt2001-<target>/`
folder with the executable, bundled FFmpeg, documentation, `COMMIT` and
`licenses/`. The macOS archive contains `OpenMT2001.app`, with executables
in `Contents/MacOS` and documentation and licenses in `Contents/Resources`.
The AppImage, the `.deb`, the `.rpm` and the Windows installer are built from
those same validated folders, so every download carries the same files.

## Testing and publishing

1. Open a PR changing `package.yml`, either caller, or `packaging/`. The
   alpha PR path trigger runs all packaging jobs and uploads the downloads
   and `SHA256SUMS`; signing and the nightly publish job are skipped.
   Download the workflow artifacts and inspect their file lists (also
   printed by the archive step).
2. After review and merge, manually dispatch **Versioned release** against
   the desired branch for an artifact-only rehearsal. A dispatch, even
   against a tag, can neither sign nor publish. Verify
   `sha256sum --check SHA256SUMS` after downloading and extracting the
   workflow artifacts into one directory.
3. When a release is approved, push its existing reviewed commit as a new
   `v<version>` tag. Only a **push event on a `v*` tag** can sign and create
   a versioned GitHub Release. The publish job verifies the checksums and
   requires the tag to exist; it does not create or replace tags or
   overwrite releases.

The scheduled alpha (and an alpha dispatch on `main`) keeps replacing the
`nightly` pre-release exactly as before. Never dispatch alpha on `main` as
a packaging test. Branch alpha dispatches produce artifacts only.

## Versions

A tag must be `v<major>.<minor>.<patch>`, with an optional `-prerelease` or
`+build` suffix (`v0.1.1`, `v0.2.0-rc.1`); any other `v*` tag fails every
build job at its identity step, before anything is compiled. Tagged builds
use the tag without its leading `v` as their version; other builds use
`crates/game/Cargo.toml`'s package version. `python packaging/package.py
version` prints the version a build uses.

That one version is embedded in the engine as `OPENMT_VERSION` (with
`OPENMT_COMMIT`), and is the version of the macOS app, the AppImage, the
`.deb`, the `.rpm` and the Windows installer. The tag may be ahead of
Cargo's version: a `v0.1.1` tag on a commit whose Cargo version is still
0.1.0 builds 0.1.1 everywhere. The one exception is the Windows executable's
file properties, which come from `packaging/windows/OpenMT2001.rc`; update
that file and the Cargo version together when you want them to match a tag.

Local builds use the package version and Git HEAD (or `unknown` when built
without Git metadata). The **startup stderr log** shows the version and
full commit; the **native OS window title bar** shows the version and short
commit through menu, intro and city title changes. No labels are drawn onto
original screens.

## Packaging scripts

The shared workflow runs these scripts; each can also be run by hand.

- `bash packaging/build-ffmpeg.sh TARGET OUTPUT_DIR` builds the pinned LGPL
  FFmpeg into `OUTPUT_DIR/ffmpeg[.exe]` and its notices into
  `OUTPUT_DIR/licenses/`. Staging copies it beside `openmt2001[.exe]` (inside
  `Contents/MacOS` on macOS). A supplied binary without notices fails staging.
- `python packaging/package.py stage --target TARGET` copies the allowed
  files into `_package/`, and `archive` writes the portable archive after
  rejecting anything not on the list.
- `bash packaging/macos-app.sh APP_PATH VERSION COMMIT` completes metadata
  and icons in the staged `.app` before any signing.
- `python packaging/build-appimage.py`, `python packaging/build-linux-packages.py`
  and `packaging/windows/OpenMT2001.iss` build the AppImage, the native
  Linux packages and the Windows installer from the portable folder.

## macOS signing

Every build first seals the app with an ad-hoc signature
(`packaging/adhoc-sign-macos.sh`). That archive is what a PR, a branch
dispatch or a fork produces, and it needs no secrets.

Developer ID signing and notarization happen in the `macos-sign` job, which
exists in both `alpha.yml` and `release.yml` with identical steps. The job
runs only:

- in `alpha.yml`, for a scheduled run or a dispatch on `main`;
- in `release.yml`, for a pushed `v*` tag.

It never runs for a pull request, and `release.yml` has no pull request
trigger at all. The job declares `environment: release`, and the signing
secrets exist only as secrets of that `release` environment, not as
repository secrets, so no other job or workflow can read them. The job is
repeated in both workflows instead of shared because environment secrets
are empty inside a reusable workflow.

| Environment secret | Value |
| --- | --- |
| `MACOS_CERT_P12_BASE64` | Base64-encoded Developer ID Application certificate and private key (.p12) |
| `MACOS_CERT_PASSWORD` | Password protecting that .p12 |
| `APPLE_API_KEY_P8_BASE64` | Base64-encoded App Store Connect API key (.p8) used for notarization |
| `APPLE_API_KEY_ID` | Key ID of that API key |
| `APPLE_API_ISSUER_ID` | Issuer ID of that API key |
| `APPLE_TEAM_ID` | Apple Developer team ID |

The `release` environment limits which refs may use it under **Deployment
branches and tags**. It must allow the `main` branch (for the nightly) and
tags matching `v*` (for versioned releases). Without the tag rule GitHub
rejects the signing job of a tagged release, and that release is published
with the ad-hoc sealed archive and no disk image. Anyone who can push a
`v*` tag can then run a workflow that reads these secrets, so restrict who
may create `v*` tags (a tag ruleset) before adding collaborators.

`packaging/sign-macos.sh` imports the certificate into a temporary keychain,
signs **every Mach-O file** (including bundled FFmpeg) with hardened runtime
and a secure timestamp, then signs the outer `.app`. It verifies the
signatures, submits a ZIP with `notarytool`, requires an Accepted response,
and staples and validates the ticket before the signed archive is written.
`packaging/make-dmg-macos.sh` then builds the disk image from the stapled
app, and `packaging/sign-dmg-macos.sh` signs, notarizes and staples it.
An exit trap and `packaging/cleanup-macos-signing.sh` delete the keychain,
certificate and notarization scratch; credentials are never printed.

A failed or skipped signing job never blocks publishing: the publish job
then selects the ad-hoc sealed archive, publishes no disk image, and says
so in the release notes. With complete credentials a signing failure fails
the `macos-sign` job, so it is visible in the run. To replace such a
versioned release with a signed one, delete the release but keep its tag
(`gh release delete v<version> --yes`), then re-run the failed jobs of the
same run (`gh run rerun <run-id> --failed`): signing runs again and the
publish job, which depends on it, creates the release with the signed files.
See Apple's [notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow).

## Windows signing (Azure Artifact Signing)

Unsigned Windows archives and installers are built first in `package.yml` so
PRs, branch dispatches and forks never need signing credentials.

Authenticode signing happens in the `windows-sign` job, which runs alongside
`macos-sign` in both `alpha.yml` and `release.yml` with identical steps under
the same `release` environment gate. It uses GitHub Actions OIDC (`id-token:
write`, zero static client secrets) federated strictly to
`environment:release`, reading six repository variables:

| Repository variable | Value |
| --- | --- |
| `AZURE_CLIENT_ID` | Entra ID application (client) ID federated to `environment:release` |
| `AZURE_TENANT_ID` | Azure Entra tenant ID |
| `AZURE_SUBSCRIPTION_ID` | Azure subscription ID hosting the Artifact Signing account |
| `AZURE_SIGNING_ENDPOINT` | Regional Artifact Signing endpoint URI |
| `AZURE_SIGNING_ACCOUNT_NAME` | Azure Artifact Signing account name |
| `AZURE_SIGNING_CERT_PROFILE` | Public Trust certificate profile name |

When all six variables are present, `windows-sign` logs in via OIDC, signs both
`openmt2001.exe` and `ffmpeg.exe` with SHA-256 and an RFC 3161 timestamp,
verifies both signatures (`Get-AuthenticodeSignature`), re-archives the signed
portable `.zip`, compiles the Inno Setup installer from those signed binaries,
signs and verifies `openmt2001-windows-x86_64-setup.exe`, proves silent install
and uninstall, and uploads both signed artifacts together. If variables are
absent or signing fails, `publish` falls back cleanly to the unsigned Windows
artifacts and notes that in the release notes.
