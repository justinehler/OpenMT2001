# Compatibility modes

The native game defaults to fixing documented original blockers. Start it with
`--strict-v14` to disable intentional fixes and retain the recovered v1.4 rules
where documented below. This is a policy switch, not a claim that every part of the
engine has achieved exact original behavior.

## Tutorial 5 construction rights

The original v1.4 has a [reported tutorial building-rights defect](https://www.gamepressure.com/download/monopoly-tycoon-14-patch/z3135e5).
The supplied tutorial declares building rights in its initialization script,
but the subsequent original ownership reset clears them. The tutorial then
asks the player to build while leaving the rights-activation control disabled.

The default mode preserves nonzero rights declared by the supplied Tutorial 5
script across that fresh ownership reset. It restores the declared value only
where ownership is unchanged and the reset left rights at zero. It does not
grant ownership, alter money or timers, change other levels, or edit game files.

Strict mode retains the zero rights and the resulting construction gate. It
does not undo changes already recorded in a save. Loading preserves saved
state without applying the fresh-start repair.

## Tutorial 8 startup rights

A connected original-input engine check found the same startup loss of the
rights declared by Tutorial 8's supplied script. Modern mode preserves those
declared rights using the same fresh-start, unchanged-owner predicates.
Strict mode and saved loads retain their previous behavior.

This is a documented compatibility choice based on the measured engine path;
it does not establish that the original executable has a Tutorial 8 defect.
Its connected check constructs the authored bakery, grocery store and cafe,
then verifies completion and the next unlock through profile reload.

## Imported resident models

An original save imported by this engine can retain a freshly randomized
resident model while restoring the saved resident's age. A loaded city was
observed requesting frame 173 from teenage geometry containing 169 frames.
The same preserved save records resident slot 315 as an older person.
This is evidence about the engine's import path; it does not establish that
the original executable crashes on that save.

Modern mode binds imported residents to models selected from their saved age
and pool identity, and updates the associated model frame counts. The repair
runs at the idle load boundary, validates the retained frame, and preserves
resident records, pose, frame, clocks and random streams. It does not clamp
animation frames. Strict mode retains the recovered low-level load behavior.

Saves with a modern runtime extension retain their explicitly serialized
model and controller state instead of applying this import repair.

## Ambient tree lighting

The recovered renderer transforms sunlight by each tree's scaled basis before
indexing a 256-entry lighting palette. A supplied-save engine test reached an
out-of-range index during the afternoon daylight update. The original lookup
has no bounds check; this does not establish its visible result or a crash in
the original executable.

Modern mode saturates the trunk's palette index to the nearest valid endpoint,
keeping valid indices unchanged. Strict mode keeps the checked low-level
lookup and reports an error for this unsupported out-of-table case. It does
not emulate arbitrary adjacent original memory. Cached original normals and
textures, foliage lighting, placement and simulation remain unchanged.

## Scaled static-detail lighting

The original transforms sunlight through the scaled object basis at 0x4f2390
without renormalizing it. At 0x4f2580 it rounds the normal/light dot product
to a signed integer and reads through the biased pointer at 0x944150 without
checking the index. Normalization of the optional specular half vector does
not change this diffuse lookup.

The palette producer at 0x4ebbc0 writes 256 diffuse entries at
0x944154..0x944553 and 512 secondary entries at 0x941950..0x94214f.
The neighbouring storage at 0x942150..0x94414f and 0x944554..0x945553 starts
zeroed and is not written by the palette producer or another recovered
direct reference. These spans are zero-fill in the image's writable data
section; their object boundaries and whether they are reserved array space
or padding have not been recovered. Immediately before the diffuse entries,
0x944150 holds the biased pointer to 0x944350. The secondary pointer follows
the neighbouring diffuse storage at 0x945554.

Original-code emulation with the affected rooftop's normals, scaled basis,
and scene lighting confirmed signed indices -238 and 150 reading zero at
0x943f98 and 0x9445a8, respectively, and producing black diffuse and secondary
shades. A boundary probe at signed index -128 reads the pointer at 0x944150
as a color word. Saturating these indices would produce different shades.

A subsequent memory read from an unmodified v1.4 executable running the
affected saved city confirmed that both neighbouring spans remain entirely
zero in five samples after city entry. At that point the diffuse and
secondary tables were populated, and the two biased pointers held their
expected addresses. A startup sample preceded palette initialization.
This checks the zero-read policy against a running city, independently of
the isolated emulation; it does not establish the spans' original C++ types
or assert their contents for every possible game state.

Both compatibility modes preserve these reads for building static details.
The policy is bounded to signed indices -635..635, the maximum implied by
the supplied static-detail dimensions (width at most 3, height at most 5)
and unit normals/light. It supplies zero for the neighbouring storage and the
computed biased pointer for index -128. It does not embed an original
memory dump, inspect arbitrary host memory, or change mesh normals.
Larger or nonfinite indices remain errors, and other lighting callers keep
their existing bounds checks and compatibility policies.

### Tree billboard fog

The original selects table or vertex fog from device capabilities
(0x4f5410, 0x4f09a0). Its hardware tree billboards supply a fully visible
vertex fog factor (0xff in the specular alpha byte, 0x4f4230). The engine
preserves that vertex-fog result for foliage, matching the dark crowns in
the captured Starting Out and Sandbox overview. Previously it imposed
city eye-depth fog on every crown, making existing trees fade into the lawns.
Trunks retain city fog, and foliage placement, textures and lighting palettes
are unchanged. Original driver-dependent table-fog variations are not emulated
for foliage.

## Offline Skirmish maps

The map picker follows the supplied v1.4 executable's separate conditions and
map lists. One preserved recording shows a different full-height conditions
layout; its exact executable/resource pairing is unresolved, so equivalence to
that recording is not claimed.

Map names come from `scripts/MAPS/multiplayer/`, while fresh startup reads the
matching `scripts/MAPS/` file. The engine uses a deterministic portable sort;
the original used Windows filesystem enumeration order. Missing, ambiguous,
unsafe or oversized inputs are refused, and an empty catalog disables OK.
These host input boundaries apply in both compatibility modes.

Selected-layout saves retain map provenance in an engine-specific version 6
runtime extension. Existing version 5 standard-layout saves remain loadable.
An imported materialized city whose source map is unknown retains that unknown
identity instead of being labeled as the empty layout. Loading restores the
saved city and does not execute the selected map script again. These extensions
do not establish save compatibility with the original executable.

## Tied results

The original can end a game with no winner. Its objective check (0x489df0)
reports winner -1 when several players reach the target with the same best
margin, or when the only player who reached it is no longer active. The v1.4
result dialog (0x48b560) has no branch for that case: it reads the player
before the start of the roster and faults on its character, so a tie crashes
the original. In a connected game the result reaches every peer at the same
tick, so every peer crashes there.

The engine carries the tie to every peer at the same tick, exactly as the
original schedules it, and then stops at the result dialog with an explicit
"Tied result (winner -1)" error instead of crashing. It does not invent a draw
screen, statistics or a winner, because the original has none to follow.

This is a documented-blocker difference. Strict mode behaves the same way:
reproducing a crash would not show anything more about v1.4, so `--strict-v14`
also stops cleanly with the same message at the same point.

## Script countdown timers on load

When the original game loads a save, it replays the level script and rebuilds
its countdown timer queue, so every script countdown restarts in full. Engine
saves also record the remaining time of pending script callbacks in a runtime
extension (record 13) so Modern mode restores those saved remainders on load.
Strict mode (`--strict-v14`) ignores the saved remainders and keeps the freshly
rebuilt restart-in-full queue, matching the original load behavior. Saving is
unchanged in both modes, and saves written by the original game already restart
timers in full because they do not carry the extension record.


## Older content without executable translation

The content loader accepts missing optional scenario registrations, a missing
Multiplayer map selector, and shorter board-language suffixes. The selector
shows no entries when its directory is absent; direct older NET startup lets
the selected hub construct its map. A missing paired launch file removes only
that picker entry. Unsafe paths and malformed files remain errors.

No-argument era callbacks retain their simulation writes. When the host supplies
the restoration bypass, it suppresses their prompt and sound callbacks. Result
handlers may omit callback arguments and supply a literal title. Missing income
properties use the existing common v1.4 defaults. Optional loose texture files
are not setup requirements. Feature degradation records one notice per feature for the loaded file set.
The game shows these notices in a noninteractive banner; headless runs append
one structured `capabilities` JSON line. Complete supported files add no banner.
Missing or malformed ambient-light locator art disables only ambient lights.
Missing or ambiguous required city topology remains a named city dependency
error; the executable hash alone is not an admission gate.

Numeric language ID translation remains work for the executable adapter. The
current code paths needing that translation include:

- `level_catalog/script.rs`: executable registrations of localized level IDs;
  `level_text.rs` and frontend `singleplayer.rs` / `load.rs`: their labels.
- `board.rs`, `board_style.rs`, `packed_language.rs`, frontend
  `board_selection.rs` and `tooltip.rs`: category names and board suffix IDs.
- `session.rs`: character-name IDs; `session/result.rs`: result and credit IDs.
- `prompt_format.rs`, `level_script.rs`, frontend `prompt.rs`, `card_panel.rs`
  and `ui_text/`: script-provided, event-card and layout label IDs.
- Frontend `menu.rs`, `skirmish_setup.rs`, `skirmish_roster.rs`, `settings_*.rs`,
  `business_adjustment.rs`, `locator.rs`, `stats_panel.rs` and report panels:
  fixed UI IDs and IDs read from executable layouts.

These paths do not infer a build from the bank length. Out-of-range packed-bank
lookups use an engine-owned neutral label encoded through the supplied alphabet;
this cannot identify a shifted but in-range label. Mixed-input ignored tests
use the common executable fixture with each older content root and short runs.
They do not establish older-executable or full-day compatibility.

## World render resolution

The original rasterised the 3D world at the display resolution the player chose,
and Direct3D picks each texture's point mip level from its on-screen size, so the
same view reads different levels (and looks softer or crisper) at 1024x768 and at
1280x960. The Original preset therefore draws the world at the window's own pixel
size (`render_scale = native`), with the original per-state mip bias. Projection, picking and the UI layout stay on their
logical coordinates and do not depend on the render size.

Before this change the engine drew every frame into a fixed 1280x960 target and
scaled it to the window, which made surfaces near a mip-level boundary (for
example the rail-bridge girders, #501) read one level finer than the original
does at 1024x768. The previous behaviour is still available as
`render_scale = fixed` in the engine settings file or with `--render
render_scale=fixed`. At a 1920x1080 window the world is finer than the
original's largest mode; that is expected.
