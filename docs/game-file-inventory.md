# Player-supplied game files

Inventory prepared before extending the first-run implementation. Source review:
engine `7306f229` (2026-11-29); version smoke tests use the published Linux
engine named below. Paths describe file names, not bundled content. The current engine never launches original game code. Disc setup now extracts the base InstallShield payload and copies loose scene/executable files; it never runs, patches, decrypts or unpacks executable code.

## Engine inputs and the five paths

The engine opens three physical scene files; meshes, textures, fonts and models
inside their archive are records rather than additional OS files. Some other
file names come from script, executable or archive references, so the inventory
uses explicit families for those dynamic inputs. A session does not open every
possible scenario, sound or cutscene. Retain complete directories rather than
trying to collect a minimum subset for one menu.

| Flag | Physical input files (relative to the flag unless specified) | Consumers |
| --- | --- | --- |
| `--assets` | `Standard/infogrames.mpg`; `Standard/Screens/DeepRed.tga`; `US/language/usa/Warning.tga`, `loading.tga` | `frontend/app.rs` splash and loading presentation |
| `--assets` | `Standard/Cut_scenes/*.tm`, including intro quality tracks and script-selected result/cutscene tracks | `frontend/intro.rs`, `intro/draw.rs`, result presentation |
| `--assets` | `Standard/fonts/*.tab` (font names selected from executable and panel loaders); `Standard/fonts/board/<board>/board.prm`, `tycoon.off`, `tycoon.bin` | `board_style.rs`, `frontend/ui_text/resources.rs`, board/tooltip/panel loaders |
| `--assets` | `Standard/cursors/mono_cursor_{pointer,rotate,track,hand,block,building,people,city}.cur` | `frontend/cursor.rs` |
| `--assets` | `Standard/SUNCOLS.tga`, `Standard/route_smalltable.bin`; `Standard/roadtextures/*.tga` selected by era/road kind | `frontend/intro.rs`, `intro/connected_start.rs`, `road_textures.rs` |
| `--assets` | `parameters/parameter.prm`, `timetable.prm`, `<year>.prm` (1930 through 2000 in decades) | host startup, session era parameters |
| `--assets` | `Standard/sound/high/*.wav`, `Standard/sound/high/auction/*.wav`, `Standard/sound/music/*` (including `music_intro.wma`); dynamic ambient/transport/script/effect voice names | `frontend/gameplay_sound.rs`, `transport_audio.rs`, `era_audio.rs`, `auction_audio.rs`, `result_audio.rs` |
| `--assets` | `profiles/*` when importing original player identity/progression | `frontend/menu.rs` / profile import; modern profiles are written separately |
| `--scene-root` | `archive.DIR`, `archive.bin`, `BuildEditorModels/BuildFile.dat` | `frontend/intro.rs`, scene/model/resource loaders; archive contains the referenced rendering/audio metadata |
| `--executable` | The one `mc.exe` file, read as a PE32 byte image | `pe.rs`, `process_image.rs`, `process_runtime.rs`, fixed-address resource consumers throughout the engine |
| `--intro-map` | The specified `intromap.lua`; its grandparent provides the script root: `DEFAULT/{auctioncamera,sound,general,commoditysettings,blocksettings,businesssettings,buildingsettings,default,hub,ai}.lua`; `FLYBY1/hub.lua`; campaign/tutorial/NET/sandbox/result/front-end hub, players, ai, initialpref and map scripts; `MAPS/*.lua`; custom registration and nested sources admitted by the script stage | `frontend/intro.rs`, `session.rs`, level startup/scenario/custom registration. Map names can come from scripts |
| `--language` | `tycoon.off`, `tycoon.bin`; installed loading/warning images are also here | shared UI text, profile/dialog/scenario/character text |

Separate inputs outside these five flags: optional original saves via
`--save-dir`/headless `--save`, engine config and engine.ini, user profile data,
optional texture overrides, decoder executable and optional multiplayer staging
and action files. They are not original installation requirements.

### Why the exact executable matters

`PeImage::at` reads fixed virtual addresses, rather than discovering equivalent
tables in arbitrary versions. These include resource filenames and text/table
indices, building/material/board/scene/camera constants, sound/font/panel/model
selectors, level catalogs and initial process-image cells. `process_image.rs`
maps initialized PE sections and zero-filled virtual ranges into an inert data
model. Rust implements execution and simulation; Windows code is never run.
A valid PE header alone is insufficient: another build can contain plausible
but wrong bytes at the expected addresses. The supported supplied v1.4 image is
1,581,098 bytes, SHA-256
`1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b`.
The observed pre-1.4 disc image is 1,486,890 bytes, SHA-256
`3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95`.
Other executable builds are unverified, including other regional builds.

## Where the inputs live

| Source selected by a player | Assets, scene, executable, scripts, language | Work needed |
| --- | --- | --- |
| Physical disc in a drive | Observed disc-image layout: `Monopoly Tycoon/max` and pre-1.4 `Monopoly Tycoon/mc.exe`; assets/scripts/language/parameters are inside InstallShield cabinets `data1.cab`, `data2.cab`, with `data1.hdr` in that directory | Select the disc root in setup. Read the cabinets and copy loose inputs into per-user data; physical drive variants have not been tested |
| ISO file | Same file-system layout in the retained ISO; an ISO file itself is not a directory and cannot be used as `--assets` | Choose ISO file in setup. The read-only ISO 9660/Joliet reader feeds cabinet and loose-file streams directly; no mount is needed |
| Folder copied from disc / mounted ISO root | Same `Monopoly Tycoon/` layout and cabinets; copying does not extract InstallShield components or upgrade the executable | Select the copied disc root in setup; it follows the same extraction plan as mounted media |
| Installed and patched folder | `gamedata/` corresponds to extracted `Standard/`; `parameters/`, `max/`, `mc.exe`, `scripts/MAPS/intromap.lua`, `language/<locale>/tycoon.{off,bin}` live under one game root | Sufficient by itself for the engine's original inputs. Setup must map the installed asset layout to the engine's existing extracted-asset namespace; no disc or extra installer extraction is needed |
| Existing manually extracted form (README/source workflow) | Installer extraction supplies `Standard/`, `US/language/usa` images and `parameters/`; disc supplies `max/`; extracted patch supplies `Essential/mc.exe`, `Essential/scripts/` and `US`/`EURO1`/`EURO2` language banks | Still usable via explicit flags. Automatic assembly/extraction from these parts is follow-up work |

The retained `mtpatch1_4.exe` is 3,045,666 bytes, SHA-256
`71422bf9474cc97c128d99bdeb7119c36d44ad7ba63dd802cdfe197d319bf437`.
Its recorded extraction is an outer MSZip CAB self-extractor followed by
`Disk1/data1.cab`/`data2.cab` InstallShield cabinets. A generic ZIP extraction
alone does not produce the required payload. Disc plus patch is
sufficient *after* extracting/combining these components or normal installation;
the patch alone does not contain the base archive, full sound/movie/font assets
or parameters. Base-disc extraction is supported. Patch reading and assembly remain separate follow-up work.

Copy protection: unknown from the available evidence. Both observed executable
images have ordinary `.text`, `.rdata`, `.data`, `.idata`, `.rsrc`, `.reloc`
sections and no examined common protection marker; that does not prove absence
of protection. Reading the observed unmodified v1.4 PE as data succeeds and does
not require a disc check. No protection removal, unpacking or decryption was
attempted or designed. A differently protected executable with inaccessible
required tables remains unsupported.

## Version differences and observed engine behavior

Metadata comparison of the preserved extracted installer against the supplied
patch found 15 changed existing script files, 185 unchanged existing scripts,
and 85 added scripts. `MAPS/intromap.lua` is unchanged: checking only that map
would not establish v1.4 scripts. The changed paths are:

- `DEFAULT/hub.lua`, `DEFAULT/general.lua`
- `GAMESTART/hub.lua`, `COMPLETE_SEQUENCE/hub.lua`, `LOSE_SEQUENCE/hub.lua`, `WIN_SEQUENCE/hub.lua`
- `SCENARIO1/initialpref.lua`, `SCENARIO14/initialpref.lua`
- `net0/hub.lua`, `NET1/hub.lua`, `NET2/hub.lua`, `NET3/hub.lua`, `NET4/hub.lua`, `NET5/hub.lua`, `NET6/hub.lua`

The patch adds 39 loose `gamedata/BuildTextures/*` files absent from the extracted
base Standard directory. The engine's current building texture consumers use
archive records; the patch does not replace `archive.bin`, `archive.DIR`,
BuildFile, parameters, movies, fonts or audio. The patch's USA language bank and
offsets both differ from the base installer's. Other groups in the patch supply
`gb`, `fin`, `swe`, `nor`, `dan`, `spa`, `ger`, `ita`, `f`, `hol`; `gb` appears
in both EURO groups with identical metadata. The retained base installer is
USA-only, so base-to-patch comparison for those ten locales is unknown. Their
patched banks are existing engine-supported inputs; separate regional disc
images and regional executable differences are unknown.

Version smoke tests use `remote-headless` with explicit paths, SCENARIO3 and a
one-tick budget, engine `c4c7865e4aaf79a1521f5c4d6b0cb4e58ff1de80`:

- Disc executable + v1.4 scripts/language: clean failure, `original category district is outside the style table` (exit 1).
- Old scripts + v1.4 executable/language: SCENARIO3 initializes and advances one tick (exit 0), without a version warning. This is a startup success only; differences in the 15 changed scripts and missing new scenarios are silently accepted.
- Old USA language + v1.4 executable/scripts: SCENARIO3 initializes and advances one tick (exit 0), without a version warning. The short headless test does not exercise the changed UI text, so text compatibility is unknown.

A startup smoke test cannot establish full compatibility or faithful gameplay.
Unchanged files have identical hashes; no behavioral difference is implied by
their source label. Other scenarios and missing new scripts can have additional
failures. Setup will report known older or unrecognized/mixed inputs once and attempt best-effort loading. The observed old executable still fails cleanly at the existing data consumer; PR 4 must address its layout before it can work.

## Design and follow-up boundaries

Interactive setup accepts installed folders, mounted/physical disc roots, copied
disc folders and ISO files. Installed layout aliases retain the existing
behavior. The cabinet `Standard/` group and the installed `gamedata/` folder are
one folder: the 1.4 patch writes only its added files into `gamedata/`, so a
source holding both names is read file by file with `gamedata/` first, and a
patched copy stages the patch's `gamedata/` files into `Standard/`. Disc setup plans the `Standard`, `US`/`EURO1`/`EURO2`, `parameters` and
`scripts` cabinet groups, plus the loose `max/` tree and `mc.exe`. It excludes
installer/support groups and loose setup programs. The resulting five paths are
`assets = <data root>`, `scene_root = <data root>/max`,
`executable = <data root>/mc.exe`,
`intro_map = <data root>/scripts/MAPS/intromap.lua`, and the first complete
supported locale under the extracted language groups.

The plan contains the exact sum of expanded cabinet and loose-file sizes. Setup
queries available bytes on the destination filesystem before creating output.
A fresh private directory under per-user `OpenMT2001/game-data/` is used for each
attempt. A crash marker identifies interrupted output, which is never reused;
retry performs a fresh extraction. Cancellation and recoverable errors remove
that attempt. Cabinet MD5 checks and streamed output SHA-256 readback, planned
lengths, and required-file validation precede atomic config replacement. Existing
config extension sections are retained. Only the completed directory is retained
when config save succeeds; original media is never written or executed.

Setup admits every executable version, 1.0, 1.2, 1.3, 1.4 and unrecognized
builds alike. The version is reported as provenance and never selects rules; no
patch installer is opened or run. Admission is not a claim that every copy
starts or that every city and feature works (an unpatched 1.0 disc copy was
checked to reach the main menu and run a city in a window, #1286). Path-flag launches continue to use the existing
non-modal, read-only path, and CI/test launches cannot open setup even with
`--setup`. The native file picker has an explicit ISO-file choice.

The cabinet and ISO readers are implemented. Remaining independent work:

1. **Cabinet reader (implemented):** `src/installshield.rs` reads bounded
   InstallShield metadata and streams selected groups without launching code.
   Its format interpretation follows the MIT unshield implementation, noticed
   in `THIRD_PARTY_NOTICES.md`. Synthetic fixtures cover malformed inputs,
   split/compressed streams, cancellation and checksums.
2. **ISO 9660 + Joliet reader (implemented):** `src/iso9660.rs` streams image
   extents without mounting. Synthetic fixtures cover Unicode names, invalid
   extents, unsafe paths, loops, truncation and cancelled copying.
3. **Patch and multi-version executable support (large, roughly 3–7+ days):**
   support user-supplied executables for **1.0, 1.2, 1.3 and 1.4**. Accept a
   supplied patch, read its outer MSZip CAB and inner InstallShield
   payload, stage overlays privately and preserve originals. Compare per-file
   versions and record what was applied. Test complete startup and representative
   sessions for every supported build, not just PE parsing.

Requiring the player's own executable is the accepted design. The provenance
of the retained 1.4 patch is unverified; this document makes no claim about its
publisher. Follow-up 3 must support 1.0, 1.2, 1.3 and 1.4 and distinguish these
data classes:

| Data read from mc.exe | Planned approach; no embedded original bytes |
| --- | --- |
| PE headers, sections, initialized process cells and BSS extents | Keep structural PE parsing. Add a per-build address map selected by a known hash; unrecognized layouts stay best effort with explicit limits |
| Resource filenames, text indices, building/material/scene/board/level catalogs | Resolve through reviewed per-version address/table descriptors (addresses and sizes only). Read the bytes from the user's executable; signatures only when independently verified and unambiguous |
| Fonts, sound selectors, camera/render numeric tables and literal constants | Per-version descriptors and validation of structure/ranges; require parity evidence before treating a v1.0 location as the same table |
| Simulated process state addressed by original globals | Separate engine-owned state from source-image initialization. Map known build source addresses onto the existing canonical v1.4 state identities; do not blanket-shift every address |
| Rust-implemented rules/algorithms and state that need no original table | Keep the existing independent implementation; remove byte-image dependency only where code can derive the value without copying original content |

A single global offset or version string cannot solve all these classes. The
pre-1.4 smoke failure confirms that simply accepting its PE silently is not a
compatibility implementation. Copy-protected or inaccessible layouts remain
unknown: none of these follow-ups includes defeating protection.

## mc.exe data classification (source access sites)

Counted on the PR base `5863dbe4`, using a Rust syntax-tree walk starting at
`src/lib.rs`, `src/bin/game.rs`, and the frontend/headless library roots. The
walk follows module paths, excludes `cfg(test)`/test-support-only items, and
records each production `PeImage::at`/`f32_at` call site once. It found 508 direct
access sites, plus two structural/bulk import sites: **510 sites total**.
Repeated references count separately, and a table loop counts as one site; these
are **not counts of unique constants, strings, rows, or copyrighted works**.
The f32 convenience wrapper is explicitly unclassified to expose indirection.

### A. Mechanical parameters: 304 sites

- Economy/building/lease/rent/stock/ownership arithmetic and rounding parameters.
- AI scoring, thresholds, finance, acquisition, auction, scheduling and strategy tables.
- Player initial money and numeric state, resident simulation parameters, event rules.
- Traffic speed/spacing/acceleration tuning and script callback/interface numeric IDs.

These are classified by their consuming code, not a judgment that any particular
value may be redistributed. Nothing has been moved into the engine.

### B. Text or creative content: 140 sites

- **Text: 26 sites.** Resource filenames, script identifiers, commodity/character
  names or text selectors, message/refusal/route text, credits, font and sound names.
- **Art-like: 114 sites.** Scene/board geometry, UVs, presentation/layout scales,
  palettes/colors, panel/marker/material/resource indices, visual-effect parameters.

Numeric representation does not make layout, palette or geometry data mechanical.

### Unclassified/mixed: 66 sites

Mixed row descriptors (board/category/building/player/event data), instruction
bytes used to locate strings or registrations, process-cell snapshots/comparisons,
generic numeric/resource lookup helpers, save compatibility records, structural PE
headers, and the **complete initialized PE-section import** remain unclassified.
That last operation imports mixed original contents before many process-runtime
cell consumers read them; it cannot honestly be called a mechanical-only table.

The separate private TSV records all 510 source access/import sites with kind,
function and source location, without original values or strings. Only 303
sites have both a literal address and literal length; 207 retain source
expressions, pointer/loop-dependent addresses or header-dependent extents. The TSV
is **not a complete expanded byte-range inventory**: indirect helper callers, loop
domains and all fields consumed through the bulk process image still need
expansion/classification before per-version remapping or content migration.
It is complete for the two enumerated direct access methods in the reachable
production module graph, plus the two explicitly recorded import mechanisms.

## Console startup verification

On Linux build-host binary commit
`6a168d771ec51f198e98df0e97eea79771a80847`, the native `game` was launched
with all five explicit paths from the campaign fixture manifest: extracted
installer assets, disc scene directory, patch executable, patch intro map and
patch language directory. A deliberately missing `--ffmpeg` stops startup after
path resolution and the legacy path checks, before media/audio/window creation.

Two runs supplied a corrupt JSON config and a future `version: 999` config in
an isolated user config directory. Both reached the expected decoder error and
exit code 1. A `strace -f` file/process trace found no access to the config file,
no dialog helper or desktop-library path, and no version notices were emitted.
The config bytes stayed identical; no config aliases or profile files were
created. The probe ran on the Linux machine that built the binary; no Mac
window or dialog was opened.

The subsequent main merge retains build version/title and macOS log redirection.
Launch context is captured before that redirection. Finder fatal errors are
written to stderr (and therefore its log) before showing an eligible dialog;
terminal and argument-driven launches remain non-modal. Interactive macOS
acceptance remains separate from this no-UI Linux verification.
