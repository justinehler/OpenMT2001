# Named game data and the local data pack

Status: proposed design, implementing the decision to put named game data
between the engine and every executable-derived input. This note supersedes
[Executable adapter](executable-adapter.md) where that note retains addresses as
public data keys or makes persistence optional. It does not implement the layers
or claim that older or unknown builds already play.

## Decision and boundaries

There are two layers, in this order:

1. **Named game data.** Game code requests a material table, AI profile, text
   entry, geometry table or other semantic item through one interface. An
   address is never the key at the point of use. Existing address reads move
   behind extraction implementations while consumers migrate by subsystem.
2. **Local data pack.** Setup extracts these items once from the player's own
   executable and related configured inputs, validates them, and writes a pack
   in the per-user data directory. Normal play reads the pack, not `mc.exe`.
   The executable remains a configured source for rebuilding it.

These constraints apply to every implementation PR:

- The pack is made on the user's machine from the user's files. It is never
  committed, uploaded, attached to an issue, or produced in CI from original
  files. CI uses invented synthetic inputs and packs only.
- Nothing derived from original data enters the public repository: no payload
  values, strings, tables, code, art, captures, or hashes of regions shorter
  than 64 bytes. Reviewed whole-file identities, offsets, lengths and structural
  descriptions are metadata exceptions; they are not permission to publish
  recovered contents. Local integrity digests remain local too.
- Numeric gameplay parameters may live in the engine, in one module,
  `src/gameplay_values/`, with their 1.4 values for every copy. The item keys
  stay: extraction inserts the module's value, so consumers are unchanged. This
  replaces, for those numbers only, the rule above that no values are
  published. Code bytes, game text, art, sound and video still never enter the
  repository, and text and art are read from the player's own files.
- Every source version uses the engine's 1.4 rules. Version describes input
  representation and provenance, never a simulation-rules switch.
- The installer is never executed, native executable code is never executed,
  and the source is never modified. Cabinets, disc images and user-supplied
  patches are read as data. No protection removal is part of setup.
- The pack is a local artifact. Its format uses no machine paths or native
  pointers as identities. No download, upload, sharing, licensing, registry or
  distribution mechanism is part of this design.

## Layer 1: one interface, semantic identities

Proposed Rust shape (contract only; exact module placement follows integration):

```rust
struct ItemId { namespace: NamespaceId, name: ItemName, major: u16 }
struct ItemKey<T> { id: ItemId, marker: PhantomData<T> }
struct ItemInfo { schema_minor: u16, availability: Availability, source: SourceId }
enum Absence { Missing, Ambiguous, Malformed, DependencyMissing, UnsupportedSchema }
enum Requirement { Optional(FeatureId), RequiredFor(CityDependency) }
struct Unavailable { item: ItemId, reason: Absence, affected: Vec<FeatureId> }
trait GameData {
    fn get<T: GameItem>(&self, key: ItemKey<T>) -> Result<&T, Unavailable>;
    fn info(&self, id: &ItemId) -> Option<&ItemInfo>;
    fn capabilities(&self) -> &CapabilityReport;
}
```

The generic trait need not be an object-safe trait; use a concrete retained
`GameDataStore` and typed key declarations. Both the transitional extracted
store and the final pack reader implement the same behavior. Assets holds one
`Arc<GameDataStore>` shared by sessions, rendering and workers. No global mutable
cache and no repeated PE discovery at each `PeImage::parse` boundary.

Names are engine-authored ASCII semantic paths, for example
`world.category_catalog`, `ai.offer_retry`, `render.materials`,
`transport.road_geometry`, and `process.font_selector`. The schema major is part
of identity. Renaming requires an explicit alias/migration; never silently reuse
an old name. A minor revision may add optional fields whose defaults describe
absence, not original content. Breaking field meaning or encoding increments
major. The catalogue revision is separate from item schema and pack-container
version. Address-derived names and untyped `get_bytes(address, length)` are
forbidden in the game-facing API.

One named item is a coherent typed family: a table with all its rows, a profile
collection, an owned entity preimage, or the scalar set for one behavior. Rows,
fields and variants are typed selectors within the item; they do not multiply
its count. Cross-subsystem users share a key rather than copying its payload.
For instance, AI and resident commodity names share the resident-owned family.
An individually addressed text entry is requested with a semantic `TextKey`
through the store's text accessor; it is a member of its named text family,
not another pack directory entry. Distinguish `NativeTextRow`, `TextKey`, entity
roles and resource references at extraction. Neither a native address nor a
native text-row number may escape into dispatch or canonical label indexing.

Payload types include bounded tables/records, exact-width scalars, resource
names, text bindings, geometry arrays and initialization products. Preserve f32
bit patterns, signedness, record order and meaningful padding until tests prove
that a typed field projection preserves observable behavior. Omit incidental
padding/overreads. Represent relationships as checked row IDs, resource keys,
entity IDs or method-role enums; never serialize a host pointer, x86 instruction
window, executable section or arbitrary native-address map as game data.

Requirements belong to a consumer dependency graph, not a global executable
admission check. A missing material decoration is optional. Topology or business
definitions actually required by the selected city are `RequiredFor` that city.
Setup can finish with partial data and the menu remains available; a city whose
essential dependencies are unavailable cannot start. This does not authorize
inventing simulation defaults. Absence stays explicit in the store and pack.

Record resolved, derived and unavailable states per item. Aggregate missing
items by feature for the user, once per source/catalogue revision. Show the
feature, engine-authored item name, reason and remedy, never payloads. A missing
optional item disables its feature; a dependency error names the affected city
and item. Repeated reads do not multiply notices. An unexpected runtime read
outside the catalogue is a migration defect with a named call-site diagnostic,
not a request to read arbitrary executable bytes.

### Keeping new reads inside the boundary

`python3 tools/check_exe_reads.py` runs in CI and fails a change that adds a
read of the executable by address or file offset outside `src/executable/`,
`src/game_data*` and `src/pe*`. `.github/exe-read-baseline` records the reads
that have not moved behind the layer yet, as a count per file; it only shrinks.
After removing reads, run the check with `--update`. An entry left too high is
reported as a warning rather than a failure, so that two changes which pass
separately cannot break the main branch together. It reads source text, so it
is a guard against ordinary new code rather than proof of closure: N12 still
needs its own audit.

## Catalogue and count basis

The N0 implementation starts in `game_data`: declare an owned `GameItem` and
an `ItemKey<T>`, register its type, source index, schema minor, requirements and
dependencies with `StoreBuilder`, then insert a validated product or an explicit
`Absence`. `finish` rejects cycles and undeclared dependencies and propagates
dependency failures. `require_city` evaluates only the selected city's required
items; optional absence never rejects extraction. All notices use the existing
`executable::notice::Report`, retained by the installation and entered by workers.

`executable::game_data::extract` is the source adapter. The first family is
`ai.offer_retry`, consumed by the live auction retry gate (477db0). The regular
asset loader retains an `Arc<GameDataStore>` inside its shared `SceneInputs`,
and headless startup retains the same store contract for its run. Temporary
`PeImage::with_game_data` views allow unmigrated families to coexist without
rediscovering migrated products; isolated legacy views lazily extract once per
view, and resolved executable owners cache once per owner. N1–N11 add families
to this builder and replace their consumer reads with typed `get` calls. N12
removes the remaining source views and legacy constructors. N0 does not write
or read a local pack, and does not claim closure of other families.

The expected initial catalogue is **192 named families**. This is a planning
estimate, not 192 proven unique source objects. The design decomposition below
contains 121 table/scalar/text/presentation families plus 22 process loader
roots, one font-selector product and 48 registered UI entities. There is no
one-item-per-read or one-item-per-row rule. The 22 roots may coalesce when their
owners are proved; additional helper or entity consumers may split families.
Allow roughly **160–260 families** for planning, not a statistical confidence
interval or an acceptance range. The completion criterion is closed coverage,
not hitting 192.

The source-access baseline has **510 sites**: 304 mechanical, 26 text, 114
art-like, and 66 mixed/unclassified. Its **303 literal address-and-length sites
and 207 nonliteral sites** are source syntax categories. Private comparison
work subsequently expanded 509 sites into 5,944 concrete read instances per
build, including six bulk section copies; it did not prove every helper's
callers or every downstream process-cell consumer. Thus “207 untraced” is a
coverage worklist, not a claim that all 207 still lack any known byte range.
The taxonomy classifies consumers, not permission to redistribute any content.

The site and nonliteral columns below partition that frozen baseline by source
owner. Named families can have consumers in another row. The count derives from
the explicitly enumerated family groups in the next table and current process
roots/registration lists; it is a proposed semantic grouping, not an automated
deduplication result. New code since the baseline needs a fresh inventory.

| Subsystem | Sites | Nonliteral | Expected families | Confidence |
| --- | ---: | ---: | ---: | --- |
| AI | 121 | 45 | 20 | Medium: shared scalar sets need deduplication |
| World/topology/styles | 14 | 10 | 9 | Medium: mixed catalog fields |
| Economy/buildings/businesses | 49 | 18 | 15 | Medium |
| Residents/shopping | 17 | 11 | 6 | Medium: shared names have one owner |
| Cards/notifications | 21 | 11 | 7 | Medium |
| Script bindings/catalog | 83 | 4 | 5 | Medium: many literal reads become one registration set |
| Players/session/save | 42 | 12 | 8 | Medium: identity and content must separate |
| Transport | 29 | 6 | 10 | Medium: virtual model referents remain uncertain |
| Rendering/world presentation | 51 | 36 | 13 | Low: generic table/resource readers |
| Panels/front-end data | 49 | 25 | 18 | Medium/low: family boundaries still provisional |
| Text/audio resources | 13 | 11 | 10 | Medium: bounded names replace overreads |
| Process/font/UI entities and extractor helpers | 21 | 18 | 71 | Low: bulk-import downstream closure is unfinished |
| **Total** | **510** | **207** | **192** | Coverage, not estimated count, is the gate |

These are the proposed catalogue groups; names describe engine-owned roles,
not copied resource strings. Implementations declare a typed key for each member.

| Subsystem | Family decomposition (number in parentheses) |
| --- | --- |
| AI (20) | Profiles; action defaults; acquisition; expansion; liquidation; candidate fill; candidate gates; candidate scoring; finance; hourly updates; maintenance; offer retry; offer valuation; offer category scoring; neighbor scoring; ownership; strategy; demand scoring; target/investment queries; script callback names |
| World (9) | Topology; category catalog; district catalog; group membership; initial conditions; block registration bindings; board styles; map identifiers; objective options |
| Economy (15) | Construction costs; initial rents; building defaults; placement centers; building initialization; business catalog; conversions; business initialization; report graphs; rent-age parameters; takeover; demolition; category ownership parameters; building geometry; report colors |
| Residents (6) | Population defaults; movement defaults; shopping weights; business-name bindings; commodity-name bindings; people model references |
| Cards (7) | Card records; draw parameters; acceptance parameters; effect parameters; target/group selection; notice presentation descriptors; title/refusal text resources |
| Scripts (5) | Commodity definitions; callback-ID bindings; numeric startup registrations; objective bindings; language-symbol bindings |
| Players (8) | Player initial state; initial cash; AI reset state; controller roles; metrics; session/save continuation descriptors; character names; credits |
| Transport (10) | Route names; vehicle motion; road construction; road motion; train motion; road geometry; projection; vehicle model references; road model references; ambient entity references |
| Rendering (13) | Materials; facade resources; startup texture selectors; stars; trees; light halos; pulse lights; people markers; strategic geometry; strategic icons; detail model references; fireworks; appearance materials |
| Panels (18) | Auction notice; auction panel; block information; build view; business adjustment; business view; comparison; locator; market share; navigation; navigator; notice; prompt; statistics; time; utility report; quote parameters; property membership bindings |
| Process (71) | 22 current loader-root products, each named by its owning option/network/picking/activity/frontend role; one font-selector product containing its three words; 48 UI entities (18 primary, 23 frontend, seven auction), each containing its required preimage, role references and initialization mask. Constructors and mutable heaps stay engine state. |
| Text/audio (10) | Auction sound names; era sound names; gameplay sound names; auction voice names; result sound names; transport sound names; UI text resources; font resource names; load-refusal text; multiplayer-route text |

Text/audio's font names are distinct from the process font selector; card text
and catalogue label bindings refer to the shared namespace. Full language banks,
scene archives, scripts, textures, movies and audio remain their existing loose
or archive inputs; this initial executable-data pack carries only the named
executable-derived items and source-backed bindings/derivations they require.
It does not silently become a copy of the complete installation.

## Closing the 207-site and bulk-import worklists

Every subsystem PR must attach private coverage evidence mapping each original
site and expanded instance to a named item/field, a proved constructor-owned
state value, or a rejected invalid index. Include finite loop/index domains,
pointer referents and dynamic callers, and account for duplicates and overlap.
No “covered by whole section,” “generic helper,” or raw address escape hatch
counts as closure. Public PRs carry metadata/counts and test results only.

The baseline mapping is reproducible: group `ai*` under AI; frontend audio,
sound, UI-text and refusal/route text under text/audio; frontend `camera_live`
under process; other frontend scene/detail/effect/appearance readers under
rendering and remaining frontend readers under panels. Group board/initial/map/
skirmish, building/business/category, resident/housing/shopping, event/notice,
level/commodity-script, player/session/save/live-command and traffic owners as
named above; remaining scene/material/light/marker/strategic readers are
rendering. Parse the address and length as single integer literals (hex allowed)
to separate 303/207. This is a work allocation, not payload classification.

Order: merge this note, implement Layer 1 by subsystem alongside ongoing adapter
work, then implement Layer 2 and unified setup. Small typed extractors can land
before their subsystem closes; no PR may advertise completion of an unwired
family. Each row below is a bounded task group; split exactly at the semicolon
boundaries when a group needs multiple PRs, with one owning module per PR.

| Task group | Coverage obligation and bounded PR units | Dependencies | Acceptance beyond the common gate |
| --- | --- | --- | --- |
| N0 interface/coverage | Typed keys, store, absence graph and source-only adapter; refresh static inventory and name every constructor boundary | This note | Invented moved-layout PE produces named products; duplicate key/type mismatch rejected; addresses inaccessible through GameData |
| N1 world (10 nonliteral) | Topology/category/district/group and initial data; block registrations/styles; map/objective definitions | N0, existing table/registration adapter | Original 1.4 board/initial-condition equality; finite category/group bounds; shorter objective table never overreads; missing topology blocks only dependent city |
| N2 economy (18) | Building/cost/rent/placement; business/conversion/takeover/report; category/demolition | N0, N1 catalogue identities | Existing building/business/rent/lease/quote tests retain exact results; shared scalar ownership proved; original-backed shopping and construction remain unchanged |
| N3 AI (45) | Profiles/defaults/candidates; finance/ownership/strategy; offers/auction/cards; callback names and dispatch | N0, N1/N2, names/controller adapter | Enumerate all profile/action/strategy alternatives; close callback site 96 through all producers; retry boundary tests; no numeric replacement constants |
| N4 residents (11) | Population/movement defaults; shopping/business/commodity names; people model references | N0, N1, #1172 | Names decoded once for AI and residents; actual parameter overrides avoid eager executable-default reads; absent optional model preserves simulation |
| N5 cards (11) | Full card records and group/target/effect scalar families; text/notice bindings | N0, N1, text namespace | All card rows and declared text fields checked, not just kind words; no rule switches; missing label leaves card mechanics intact |
| N6 scripts (4) | Registration numeric/callback roles; commodity/objective families; A7b language binding integration | N0, N1, #1172, merged #1164 | Native text rows never enter canonical lookup; script callback numeric arguments remain untouched except explicitly typed text contexts; shifted/repeated/absent row fixtures |
| N7 players/session (12) | Initial/reset/cash/metrics/controller; save/restore/continuation; character/credits resources | N0, controller adapter, N1 | Human/AI dispatch by role; save/load/continue and retained-owner tests; no native layout in saves or version-specific rules |
| N8 transport (6) | Motion/construction/projection; road/vehicle models/routes; ambient entity referents | N0, N1, N10 entities | Finite palette/index domains and virtual referents; unresolved ambient model disables effect only; road/train motion unchanged |
| N9 presentation (61) | Rendering's 36: materials/geometry; effects/models/appearance. Panels' 25: auction/business/build; locator/navigation/report; remaining panel projections | N0, N1, N10, text namespace | Bounds for every helper/table caller; original-backed dimensions/geometry/layout equal; source-backed selector/resource links; missing decoration remains local |
| N10 process/helpers (18) | Loader roots; font selector; 18 primary UI entities; 23 frontend entities; seven auction entities; generic helpers and final bulk-copy removal | N0, #1157 adjusted, identity adapter | Close sites 159/160/161/166/406 and all three process allocation entry points; owner/alias/order/unknown-byte tests; no section copying remains |
| N11 text/audio (11) | Bounded sound names/voice pointer arrays; font/UI resources; refusal/route text | N0, N6, N10 font owner | Stop at actual terminators; no copied trailing neighbors; unresolved optional name notices once; retained font and board-overlay lifecycle unchanged |
| N12 closure | Reconcile all 510 baseline sites plus inventory drift, every constructor and process-cell access; remove production PeImage/address reads outside extractors | N1–N11 | Static audit and runtime trace agree; forbidden raw-byte escape APIs absent; pack simulation mode uses no source executable after store creation |

N9's 61 is 36 rendering plus 25 panel sites. Other subtasks can prepare against
N0 in parallel as code ownership permits; this note starts no implementation
workers. N10's bounded entity groups must split further by constructor family if
needed. One integrator owns `pe.rs`, `process_image.rs` and the shared catalogue.

The bulk section import is one loader loop with six observed sections, not six
items. Trace every downstream `Cells` read/write, alias, vtable comparison and
preimage guard, including multiline/helper calls missed by grep. Earlier source
review found at least 448 process-cell source lines, 22 loader roots, three font
words and 48 registered UI entities; these are lower-bound audit leads. Classify
each consumed byte as source initialization, structural virtual zero-fill,
engine constructor write, mutable state, identity metadata or unused. A source
initialization becomes a named product. Constructor writes and heap storage stay
engine-owned, with unknown-byte masks and warm-session lifetime preserved.
Native vtables become checked method-role/entity references, never code payload.
Use the same mutable owner for preimage checks and later mutation. Then remove
all whole-section imports; do not hide one inside an item called “process data.”

N3 migration status: AI behaviour outside valuation and candidate scoring reads
named items (`ai.controller_parameters`, `ai.finance_parameters`,
`ai.maintenance_parameters`, `ai.construction_choice`, `ai.offer_parameters`,
`ai.profile_factors`, `ai.strategy_scripts` and `ai.plan_records`), each located
by the instruction shapes around its use. Utility income and the auction
evaluation scale come from valuation's `ai.target_parameters` and
`ai.valuation_limits`. Disc 1.0 has no routine for the auction gate's cash
comparison or the speculative retry's two scales; those take the same constants
from other uses and are marked derived.

N11 migration status: `interface.text_literals@1` (version label format,
separator, row colours) and `interface.image_collection@1` (640x480 interface
image archive name) are located in the supported builds. The rest of the window
start path still reads fixed positions (#1286).

Front-end items: `interface.panel_colors@1`, `interface.strategic_camera@1`,
`interface.incompatible_save_notice@1`, `interface.missing_level_notice@1`,
`players.character_records@1` and `setup.objective_options@1` are located by the
code that refers to them (the character table by its descriptor reference). 1.0
and 1.2 have no missing-level notice and no objective row for the kind without a
modifier. `audio.auction_effects@1`, `audio.era_music@1`,
`audio.result_music@1`, `audio.transport_effects@1` and
`audio.gameplay_effects@1` hold resource names confirmed in the player's file by
their spelling, since several are referred to only from code that differs
between versions.

Interface wording that only the executable holds is optional: the
multiplayer warnings, map transfer lines, two Load Game refusals, scene hover
captions, auction timer labels, version label and default player name come from
the player's copy when it can be read, and otherwise from
`src/engine_wording.rs`. Absent credit names are replaced by a short note. An
item the engine words in full raises no player notice; it stays in the
capability report.

N10 migration status: `process.startup@1` retains the #1157 loader-root
projection; frontend and headless process birth use the installation's shared
store. `process.font_selector@1` retains the cached font and two pending batch
counts for the common text owner. Its extractor checks known-file positions or
relocation-masked code relationships; missing, ambiguous and malformed results
remain explicit availability. An unavailable selector disables its cache/batch
state; registered fonts remain selectable directly with one capability notice.
The text loader no longer imports whole sections for those three words. A
missing startup reference retains #1157's existing loader-zero derivation and
notice; this does not resolve the missing reference.

`process.font_paths@1` supplies the three font collection paths, six font-table
stems and selected-language format from the supplied executable. The text owner
and panel atlas share those collections. `process.board_font_path@1` is separate:
an unresolved optional board-format preimage does not disable core fonts or the
actual board bank, and leaves native filename scratch unknown. The four known
copies retain their own core paths; moved-layout discovery uses long code
relationships, with whole-file/code-section metadata as fast paths. Both products
are located on the supplied 1.0, 1.2, 1.3 and 1.4 copies.

The navigator and main panel construction (navigator birth, 41dcf0 with its
property, child-five, business and parent-tail continuations) reads named items
only: `interface.panel_models` (primary, frontend and auction model names),
`interface.panel_layout` (distances, region and mode rows, model region names,
title colour, currency formats) and `interface.property_panel` (labels, images,
category tables; text fields are canonical identities), with
`interface.text_literals`. The primitive owner keeps them for the process
lifetime. Its cells are `Cells::interface_birth`: zero storage at the engine's
1.4 keys plus two method roles, with no section of the supplied file. The four
supplied versions give the same items and the same constructed panel. The
retired comparisons of code windows and dispatch words described the 1.4 file;
they have no counterpart on other builds.

The rest of `intro/camera_live` reads named items too. The live graph capture
takes owned building colours from `render.owner_colors`, the property
descriptor reset transform is `interface.property_reset`, located on the four
supplied versions, and the property panel capture, main model toggle name and
case-zero currency formats use `interface.property_panel`,
`interface.panel_layout` and `world.category_catalog`. No file in that directory
reads the executable by position outside test code.

Still open in N10: the other primary, frontend and seven auction entity births,
native method-role normalization and the generic PE/Cells helpers. Startup's separate
bulk-allocation compatibility branch is compiled only for authored tests. These
partial migrations do not establish older-version menu/setup/city rendering or
N10/N12 closure.

Three more front-end inputs are named. `render.scaffold_models` is found by the
shape of the twelve scaffold model loads, the same way on every copy.
`render.firework_fades` holds each result-firework opacity curve with the 256
bytes the game reaches before it, from the copy's own positions.
`interface.map_transfer_notices` is carried by 1.4 only; on the other supplied
versions it is reported missing, the map popup shows its title and buttons
without a line, and the two failure notices are not shown. Planning, auction and
AI-probe affordability use `economy.construction_allowance`.

**Common gate for every Layer 1 subsystem PR:** behavior-neutral on actual 1.4
files; existing original-backed tests still pass on the final head, including
`executable::`, `initial_conditions` and `shopping`, plus the touched subsystem.
Quote the nonzero **`running N tests`** line, engine SHA and result for each run.
Use remote-check and fixture APIs; a refused slot, missing fixture or zero tests
is not a pass. Keep synthetic moved-layout, missing/ambiguous/malformed data
coverage in CI. Run frontend/bin fidelity for the affected path and GPU checks
when drawing changes. This document itself changes no runtime behavior and
claims no original-backed test run.

Adapter acceptance also requires actual 1.0, 1.2, 1.3 and 1.4 file sets, each
starting a city and completing a full day including midnight/autosave, save/load
and continued play. Supply a real test profile rather than attributing a shared
autosave failure to the adapter. Repeat discovery with known-build shortcuts
disabled and use a genuinely different regional/re-release sample when supplied.
A shuffled synthetic PE is not evidence for a fifth actual edition.

## Layer 2: pack contract

Use a small purpose-built, seekable binary container, proposed extension
`.omtdp`. Version 1 stores uncompressed item payloads; this keeps size limits and
integrity validation straightforward. No archive paths, executable members,
symlinks or automatic decompression. Reserve codec IDs for future optional
compression without changing the container grammar. Unsupported codecs fail the
item explicitly. Pack bytes are inert data and are never memory-executed.

| Part | Version 1 contract |
| --- | --- |
| Fixed prefix | 128 bytes: magic `OMTDPACK` (eight ASCII bytes), u16 container major/minor, u32 header length (128), u64 file length, u64 directory offset/length, u64 manifest offset/length, u32 entry count, u32 flags, 32-byte SHA-256 of everything after the prefix, 32 reserved zero bytes; little-endian integers |
| Manifest | Length-delimited UTF-8 JSON with engine-authored field names; catalogue revision and extractor revision; generating engine commit (diagnostic only); detected version/unknown and confidence; complete executable SHA-256 and length; source-set/component identities, selected locale and patch identity/order; declared item count, missing/ambiguous/malformed items with reason and feature IDs; schema dependency versions |
| Directory | Sorted unique `(namespace, name, schema major)` keys, schema minor, item kind, codec, payload offset/length, decoded length, per-item SHA-256, availability/reason, source ID and extraction-method ID; length-prefixed strings; no native pointers or local file paths |
| Payload | Explicit schema encoding: scalars in little-endian exact widths/f32 bits; tables with u32 row count and fixed or length-delimited typed rows; byte/text strings with length and original encoding tag; ID-based cross-references; bounded initialization masks/products; no Rust struct dumps or executable instruction bytes |
| Missing item | Directory entry plus reason, zero payload length, no fabricated replacement value. The manifest records the same absence and affected feature; contradictory records reject validation |
| Provenance | Executable, parameter/resource or patch component identity and structural derivation identifier. Source offsets may be local diagnostic metadata but never runtime identities. Absolute source locations live in config only |

The prefix's own fields must be independently bounds-checked and validated
against actual file size; the digest is not a substitute for parsing. Pin the prefix layout and all schema encodings with invented fixtures before
the first real pack is written. Hashes detect damage,
not authenticity; a pack is treated as untrusted input regardless of provenance.
No signing or sharing service is implied. Directory entries start with a u32
record length, then u16-length-prefixed namespace/name bytes, u16 schema
major/minor, u16 kind/codec, three u64 extents (offset, encoded length, decoded
length), 32 digest bytes, u8 availability/reason, u32 source/method IDs and a
u16 reserved-zero field. Absent items have zero digest bytes and no extent.
Validate strings as bounded ASCII identities; source/method IDs refer to
manifest records. Version 1 rejects nonzero reserved bits or unknown mandatory
fields; optional extension records require a later compatible minor version.

Apply checked arithmetic, monotonic nonoverlapping extents, duplicate-key
rejection, schema/row/string/directory limits and cross-item reference checks
before constructing the store. Proposed initial parser ceilings: 16,384 items,
1 MiB manifest, 4 MiB directory, 16 MiB single decoded item, 128 MiB total file
and decoded payload. These are defensive ceilings, not estimates of original
content; verify every supported fixture fits before freezing them. Bounds may
be lowered after the catalogue closes. Unknown optional items can be skipped
only after bounds/integrity checks; missing required schema/dependency prevents
that dependent feature/city. Never accept a partial or corrupt directory and
silently fall back to reading `mc.exe` during play.

The writer creates a new temporary file on the destination filesystem with
user-only permissions where supported, writes the complete pack, syncs it,
reopens it through the production reader and validates every item/reference,
then atomically renames it to a generation-specific filename. Sync the parent
directory where supported. Use an exclusive per-installation build lock; a
second setup reports progress/lock ownership and can cancel its own attempt,
not steal another writer's work. Config is atomically updated **last** to point
at that generation, preserving existing settings and unknown extension fields.
A config-save failure leaves the previous config and pack usable. Crash debris
has an owned attempt marker; remove only abandoned attempts, never the source
or another active setup. Keep the previous referenced generation until commit
succeeds, then remove only unreferenced task-owned generations.

An engine update rebuilds only when its required catalogue, extractor revision,
item major or provenance inputs change, not for every new engine commit. A
compatible minor addition may retain existing items and extract missing items
from the configured source in one transaction. Incompatible container/item
formats rebuild from source; no speculative conversion of opaque payloads. An
older engine encountering a future incompatible pack leaves it untouched and
asks for its own generation. Rehash changed source inputs at setup/rebuild;
explicit source replacement or patch/locale selection invalidates dependent
items. A current valid pack can run with the original source offline. Normal
runtime must not probe or open that executable merely to check its timestamp.

## One setup flow and what the player sees

The same state machine serves installed folders, copied disc folders, mounted
or physical discs, and ISO files. The controls are a thin view over the same
noninteractive setup service; there is no second version-specific wizard. The
text below is proposed engine-authored UI copy, not text recovered from a game.

| Step | Player-visible state and actions | Failure/cancel behavior |
| --- | --- | --- |
| 1. Choose source | “Choose your game source.” Choices: installed folder, disc folder/mounted disc, ISO file. Show the selected path. “Your files stay unchanged. No installer will run.” Back/Cancel always available | Cancel before commit closes setup and keeps prior configuration. First-time cancel exits cleanly without launching a half-configured game |
| 2. Inspect source/version | “Checking game files…” then “Found: installed folder / disc folder / mounted disc / ISO; version: 1.x / unrecognized.” Show detected locale choices and source issues together. Unknown version proceeds to discovery | “Could not read [component]. Select another source or retry.” Invalid/ambiguous layout names the file family. Do not present an unsupported-hash rejection or claim universal tested compatibility |
| 3. Optional patch | “Use a patch file you already have? Choose file / Skip.” Show affected components and source/patch versions before applying it privately | Missing base files: “This patch needs a base game source.” Malformed/unsafe patch: name the problem; choose another or continue without it. Cancel discards the new attempt. Never download or run a patch installer |
| 4. Plan and space | “Setup needs [N bytes] in [per-user destination]; [M bytes] available.” Show extraction, staging, pack and retained-generation space separately. Installed files are used in place where possible; all sources then build the same pack | Space check includes uncompressed extraction/patch staging, temporary pack, old generation and bounded overhead, with checked totals. “Not enough space: [required/available]. Free space or choose a destination.” No partial config update; still handle mid-write disk-full |
| 5. Extract if needed | “Preparing game files: [files/total], [bytes/total].” Installed folder skips copying; cabinet/disc/ISO extraction and patch overlay use confined private staging | Read/checksum/path/size failure names the component; Retry/Choose source/Cancel. Removing media produces the same recoverable error. Cancel cleans this attempt, keeps old setup and never alters media |
| 6. Build named data | “Preparing game data: [resolved/total families].” “Version [label/unrecognized]; locating data by structure.” Known-build offsets are a validated fast path and oracle, never the only mechanism | A not-found item is recorded and extraction continues for independent items. Ambiguous candidates are unavailable, not first-match wins. Essential unreadable source structure gets a specific dependency error |
| 7. Validate | “Checking prepared data…” Reopen pack, verify integrity, schemas, references and source provenance; validate loose/archive prerequisites too | “Prepared data could not be validated: [item/reason]. Retry or choose a source.” Do not replace working config/pack with the failed attempt |
| 8. One result | “Ready: [N] data families found; [D] features unavailable.” List degraded features, affected items and remedies once; zero failures says “All required data found.” Show detected version and optional applied patch here, rather than extra version warning dialogs | If a city dependency is missing: “Setup completed with limits. [City/feature] needs [item].” Allow menu/other playable content; never say all cities are ready. If no content is usable, offer repair/source selection and exit rather than a start button that must fail |
| 9. Save/start | “Saving setup…” Atomically save config with source specification, effective five paths, pack generation, source identities, locale, overlay and report revision. Then “Setup saved.” Start game / Finish | “Could not save setup at [path]: [reason].” Retry saving or cancel; preserve the old setup. A completed but unreferenced generation is cleanup-owned; it is not silently configured |

Patch overlay creates an effective input tree in the per-user data directory,
with base/source and patch provenance retained separately. It never edits an
installed folder. Limit overlay paths, sizes, duplicates and case aliases;
choose one locale/component intentionally. Version detection describes the
effective executable and mixed components honestly. The common 1.4 rule engine
still runs; an older script contract is normalized only at typed bindings.

After an engine update, an interactive desktop launch says “Game data needs an
update. Rebuilding from your saved source…” and runs steps 4–9 as needed. If the
source is offline: “Reconnect [source] or choose another source to rebuild game
data.” Offer Retry, Choose source and Cancel; a previous compatible generation
can be used, but an incompatible one cannot. Current packs require no media
prompt. An optional repair command reruns the same flow, not a separate wizard.
Newly discovered runtime dependency notices use the same report and do not
interrupt play with repeated modal dialogs.

**Flags and automation:** explicit path flags override saved source fields;
headless, tests, CI, terminal launches and noninteractive flag runs never open a
window, picker or dialog, including on failure and even when `--setup` appears
in CI. Introduce explicit service options such as `--source`, `--patch`,
`--rebuild-data`, `--data-dir` and `--non-interactive` with the setup PR (names
proposed here, not existing flags). Existing five path flags remain accepted.
A complete explicit/saved source may build/rebuild unattended into the per-user
or explicitly selected private destination; it must not rewrite saved config
unless setup/save was explicitly requested. Incomplete source information exits
with an actionable command example on stderr. Emit progress and exactly one
structured JSON result/capability summary with item IDs/reasons, never original
payload or short-region hashes. Return 0 for usable setup/run even if optional
features degrade, 2 for usage/incomplete source, 1 for I/O/validation/required
city failure, and 130 for an explicit interrupted/cancelled noninteractive job.
Interactive cancellation is a clean exit. No waiting for GUI acknowledgment.

## Disposition of current adapter work

Source review base for this note: `bb414811cc1507cddd9796e964b5f8ee599e9c60`.
The following are design/merge-scope judgments from code and recorded evidence,
not a new test certification or permission to merge without lead review.

| Piece | Keep, adjust or drop | Merge judgment / integration obligation |
| --- | --- | --- |
| #1157 process products, inspected `19d01f76` | Keep typed loader products and field/relationship discovery. Adjust address-named roots into named process keys. Extract once at setup and serialize only justified products/masks. Audit fallback separately | Current source includes a zeroed-loader fallback whereas its body describes strict failure on an earlier head. Reconcile code, evidence and wording. Only prove constructor-owned/structural zero initialization; unresolved source-owned bytes must be unavailable. It covers 22 roots, not font/UI entity closure or all section consumers; outstanding private acceptance remains a gate |
| #1159 capabilities, inspected `87cd6b48` | Keep the retained report, per-feature degradation, nonblocking presentation and headless JSON. Adjust entries to named item IDs and persist the report in the pack | Use one setup summary and one report owner across workers. Missing optional items must stay local. Final-head fidelity/GPU acceptance reported outstanding; no approval inferred from this note |
| #1172 names, inspected `99858251` | Keep structural language/commodity extraction and shared name cache. Adjust products to named families; preserve supplied names as user data and translate native row identities at the text boundary | **Safe as a bounded 1.4/1.3 intermediate, subject to normal checks/review; no redesign is required before that limited merge.** Recorded final-head private runs quote `running 126 tests`, frontend `running 753 tests`, bin `running 16 tests`, all passing. A Windows auction test failure is separately reported. Its `LanguageBinding.native_id` is still passed numerically into script registration, matching the prior path; that does not prove older-bank correctness. A7b is mandatory before claiming older text support |
| #1174 derived scalar, inspected `e0516b36` | Keep checked operand derivation and typed retry accessor. Adjust to the named `ai.offer_retry` field; do derivation during extraction and store the validated result/provenance. Remove runtime whole-executable hashing after pack adoption | **Safe as the narrowly scoped intermediate as written, subject to CI/review.** Recorded final-head runs quote `running 53 tests`, frontend `running 754 tests`, bin `running 2 tests`, all passing. No short scalar digest is needed or allowed publicly. The fixed known-disc location is a fast path; general moved-operand discovery is still required. Do not interpret its partial known-disc resolution as a complete store |
| Merged #1164 text namespace | Keep `TextKey` versus `NativeTextRow`, validated bank identities and board-overlay lifecycle | Use as Layer 1 text foundation. Identity fallback for unknown banks is not proof of semantic mapping; unresolved roles need explicit availability |
| A7b text-ID translation | Keep and expand into named catalogue/text bindings | Normalize only declared text fields, registration symbols and typed script callback contexts. Bind native rows to canonical keys once; prevent double translation. Never rewrite every numeric Lua argument |
| 1.0 parameter bindings | Keep source-based defaults/derivations and parameter-file overrides | Populate named resident/movement/AI settings at extraction. A supplied parameter must not trigger an eager missing-default read. No new embedded original value; missing required setting identifies its actual dependent feature/city |
| Setup patch overlay | Keep private read-only patch extraction/overlay | Feed its effective executable and resources through the same named extractor and pack transaction. Record base/patch/component identities and order. No separate patch/version launch path |

Both #1172 and #1174 still expose products through `PeImage`; their limited merge
safety is a statement about preserving reviewed 1.4 behavior and useful extraction
work, not that Layer 1 or Layer 2 is already implemented. Later subsystem PRs
replace these facades with named keys without changing the algorithms. Existing
adapter metadata, `RawPe`, bounded decoders and independent controller-role work
remain extractor internals. Drop the proposal to retain canonical addresses as
the permanent game-facing interface, per-session executable rediscovery, optional
pack persistence, and wholesale process-section transport.

## Delivery and final gates

1. This documentation-only PR settles the interface and catalogue method.
2. Land N0 and Layer 1 subsystem PRs alongside adapter discovery/normalization,
   preserving tested 1.4 behavior at every step. Close N12 before declaring the
   named boundary complete. Unknown-build discovery develops with each family,
   not as a known-hash-only architecture postponed indefinitely.
3. Implement the pack writer/reader using synthetic round trips, corruption,
   truncation, oversized count, duplicate key, schema upgrade, interrupted write,
   disk-full, lock contention and config-failure tests. Exercise the same store
   through extraction and pack readers and compare typed products privately.
4. Integrate the unified setup state machine across all source types, patches,
   versions, cancellation, space failures, offline rebuild and CLI/CI modes.
   Test file-dialog invocation is zero for every noninteractive mode.
5. Private original-backed acceptance: all four actual file sets, known offsets
   and forced structural discovery, full day/save/load/continue, missing optional
   data, selected-city essential failure and relevant presentation lifecycle.
   Build a pack, make the executable unavailable, and prove normal gameplay
   including fresh city/save-load never reopens it. Separately test rebuilding
   after catalogue/input changes. Record engine SHA and nonzero test counts.

Completion means every consumed executable input has a named owner, every
runtime path uses the validated pack, and setup presents one honest outcome.

Transport extraction uses the supplied file's semantic operands: disc 1.0 selects a different lane-spacing fraction slot, while the engine keeps the same algorithms for every copy.

World-scene inputs are named items too: street, roof and auction models and the
startup registration order (which decides texture cache hits and atlas
placement), the facade substitution handle, strategic-map geometry, models and
selectors, character colours, badges and portraits, resident marker colours and
the scripted camera's initial curves. Each is optional: a copy which does not
name one loses that part of the picture, with one notice.

Economy and session rules read named items as well. The property sale offer and
the City release price are `economy.property_release`.
`scripts.era_introductions` holds the event scheduled for each decade's
introduction, and `session.credits` the credit headings and names; both are
found by the shape of the instructions that pass them, the same way on every
copy.
