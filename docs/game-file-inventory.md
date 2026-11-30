# Player-supplied game files

Inventory prepared before extending the first-run implementation. Source review:
engine `7306f229` (2026-11-29); version smoke tests use the published Linux
engine named below. Paths describe file names, not bundled content. The current engine never launches original game code. This PR does not extract, patch, decrypt or unpack game inputs.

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
| Physical disc in a drive | Observed disc-image layout: `Monopoly Tycoon/max` and pre-1.4 `Monopoly Tycoon/mc.exe`; assets/scripts/language/parameters are inside InstallShield cabinets `data1.cab`, `data2.cab`, with `data1.hdr` in that directory | Install from the disc and apply the 1.4 patch, then select the installed folder. Physical hardware/media variants have not been tested |
| ISO file | Same file-system layout in the retained ISO; an ISO file itself is not a directory and cannot be used as `--assets` | Open/mount with the OS or extract with a user-space ISO reader, then install and patch. This PR does not mount or extract images |
| Folder copied from disc / mounted ISO root | Same `Monopoly Tycoon/` layout and cabinets; copying does not extract InstallShield components or upgrade the executable | Install and patch. Automatic cabinet extraction is follow-up work |
| Installed and patched folder | `gamedata/` corresponds to extracted `Standard/`; `parameters/`, `max/`, `mc.exe`, `scripts/MAPS/intromap.lua`, `language/<locale>/tycoon.{off,bin}` live under one game root | Sufficient by itself for the engine's original inputs. Setup must map the installed asset layout to the engine's existing extracted-asset namespace; no disc or extra installer extraction is needed |
| Existing manually extracted form (README/source workflow) | Installer extraction supplies `Standard/`, `US/language/usa` images and `parameters/`; disc supplies `max/`; extracted patch supplies `Essential/mc.exe`, `Essential/scripts/` and `US`/`EURO1`/`EURO2` language banks | Still usable via explicit flags. Automatic assembly/extraction from these parts is follow-up work |

The retained `mtpatch1_4.exe` is 3,045,666 bytes, SHA-256
`71422bf9474cc97c128d99bdeb7119c36d44ad7ba63dd802cdfe197d319bf437`.
Its recorded extraction is an outer MSZip CAB self-extractor followed by
`Disk1/data1.cab`/`data2.cab` InstallShield cabinets. A generic ZIP extraction
alone does not produce the required payload. Disc plus patch is
sufficient *after* extracting/combining these components or normal installation;
the patch alone does not contain the base archive, full sound/movie/font assets
or parameters. Extraction and patch assembly are outside this PR.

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

PR 1 accepts installed folders directly and detects other source forms with
plain next steps. It creates private directory aliases (Unix symlinks, Windows
junctions) for `gamedata` → `Standard`; it copies no original data and changes no
source files. Known pre-1.4, unknown executable hashes, and mixed script/text
versions produce a once-per-input-metadata notice in interactive setup; choosing
Continue attempts the existing engine. Path-flag runs emit advisory notices to
stderr without dialogs, asset aliases or config writes. Complete five-path flags
skip config lookup entirely; partial flags may read saved paths. Console launches
never open setup automatically. `--setup` opens a picker when no path flags are
present. Fatal dialogs are restricted to a no-argument desktop launch or a setup flow
that actually opened its picker. On Windows, desktop detection uses
GetConsoleProcessList: only this process attached, or no attached console. Other
platforms retain the no-terminal-on-stderr rule. CI and test harnesses suppress
automatic interactive detection. Missing terminal defaults/config now explain
how to run `--setup`; an explicit `--setup` works from a shared terminal. Unsupported data can still fail later. This is explicitly
not a claim that v1.0 runs correctly today.

All four sources are the end-state design: installed game, copied disc folder,
physical/mounted disc and ISO file. Installation code must never be executed.
Extraction will target the per-user **data** directory, separate from config,
with available-space and expanded-size checks, bounded file counts/sizes, safe
relative names (no traversal or symlinks), progress and cancellation, and atomic
publication only after validation. Original sources stay read-only. A future
source choice dialog must allow one folder **or** ISO, then an optional
user-supplied patch file; no automatic copyrighted downloads.

1. **Cabinet extraction (medium/large, roughly 2–4 implementation days):**
   inspect permissively licensed InstallShield-capable Rust readers first;
   a generic Microsoft CAB reader is insufficient for InstallShield data1/data2.
   If none is sound, implement from public format documentation with tiny made-up
   cabinet fixtures. Audit any chosen licence and add bundled components to
   THIRD_PARTY_NOTICES.md. Discover component-to-install mappings, stream files,
   preflight disk space, and display extraction progress/cancellation.
2. **ISO 9660 + Joliet reader (medium, roughly 1–2 days after cabinets):**
   bounded streaming directory/extent reader or audited permissive crate; feed
   cabinet/disc entries through the same source abstraction. Synthetic ISO
   fixtures cover Unicode names, invalid extents, path traversal and truncation.
   A mounted/physical disc uses the ordinary filesystem source backend.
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
