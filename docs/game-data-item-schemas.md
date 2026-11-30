# Named item payload schemas, version 1

`game_data::pack::items` is the codec registry for typed store products. Every
supported item has major 1, minor 0, kind 1 (named typed product), codec 0.
Unknown optional keys can be skipped after container integrity validation;
unsupported versions of supported keys require a rebuild. Catalogue requirements
and dependencies come from trusted engine declarations, never pack-supplied
code or runtime paths. The completeness test inventories production key
constructors and reports every key without an explicit encoding.

All integers below are little-endian exact-width values (unsigned unless marked
`i32`). f64 values use their exact IEEE-754 u64 bits and must be finite. Booleans are exactly one u8 byte: 0 or 1; other bytes are invalid. Every f32 is
its exact IEEE-754 u32 bit pattern, including signed zero; nonfinite values are
rejected. Every table starts with a u32 row count, which must match the listed
fixed bound before any rows are read. Fields appear in the listed order, with
no padding, native addresses, executable instructions or trailing bytes.

| Key | Payload, in wire order |
| --- | --- |
| `ai.offer_retry` | f32 loan_cash_cutoff |
| `economy.business_labels` | u32 count = 45; 45 rows of two u32 canonical text IDs (full and alternate labels) |
| `resident.commodity_labels` | u32 count = 32; 32 rows of two u32 canonical text IDs (full and alternate labels) |
| `transport.road_signals` | u32 count = 2; two rows of 32 u8 pattern cells |
| `transport.road_geometry` | u32 count = 12; 12 rows of four u32 masks; u32 count = 12; 12 rows of four u32 reservations |
| `transport.road_motion` | f32 unbounded, end_offset, lookahead, entry_space, spacing, node_fraction, distance_scale, maximum_speed, response, acceleration, minimum_speed |
| `transport.road_construction` | f32 lane_offset, lane_end, unit, node_fraction, connector_inner, connector_outer, ramp_end, ramp_lateral, ramp_longitudinal, ramp_control, ramp_drop, ramp_depth, gate_height |
| `transport.road_projection` | f32 midpoint, degrees, heading_offset, slope_threshold |
| `transport.train_motion` | f32 speed_scale, step, zero, max_distance |
| `transport.ambient_defaults` | u32 count = 4; four u32 ship-role IDs; u32 sequence_tick; f32 rope_length |
| `render.trees` | u32 count = 9 and nine u32 colors; u32 count = 8 and eight f32 angles; u32 count = 8 and eight f32 multipliers |
| `render.pulse_lights` | u32 count = 4; four rows of u32 counter, u32 period, i32 level, u8 rising, u32 color, u32 size |
| `render.light_halos` | u32 count = 16; sixteen u8 thresholds |
| `render.materials` | u32 count = 45; forty-five boolean availability cells |
| `render.stars` | u32 count = 584; 584 rows of four f32 cells |
| `render.appearance_materials` | four tables (sign_back, awning_trim, sign_front, banner_back), each with u32 count = 11 and eleven u32 archive texture-row IDs |

| `economy.construction_parameters` | f64 volume_scale, volume_bias; f32 category_scale, category_bias; u32 count = 3 and three f32 quality cells; f64 rent_unit |
| `economy.building_defaults` | u32 count = 3; three rows of tagged ASCII name followed by three u16 cells |
| `economy.placement_parameters` | f32 origin_shift, grid_scale, midpoint_scale |
| `economy.business_initialization` | f32 rent_multiplier, special_rent_multiplier; f64 price_bias; f32 price_scale, price_inverse_scale |
| `economy.business_conversion` | f64 percentage_scale |
| `economy.business_definitions` | u32 count = 45; 45 rows of 27 u32 scalar/bit-pattern cells in increasing source field-offset order, omitting the two label slots at offsets 4 and 8; decoder reconstructs those slots as zero |
| `economy.construction_allowance` | i32 amount; f32 discount |
| `economy.demolition_parameters` | f32 random_scale, velocity_center, drift, rise, point_size |

Ship-role IDs are engine-owned: 0 liner, 1 cruise, 2 cargo, 3 tanker. Other
IDs are invalid. Item cross-references use manifest `(namespace, name, major)`
schema keys and must match the codec's declared dependency set. They are never
native pointer values. Building-default names use tag 1 for original ASCII bytes, a u32 byte length
(1..=31), and graphic ASCII bytes without a terminator or path separators.
Unknown encoding tags, control bytes and path syntax reject the item. Label IDs reference the external canonical
text namespace and must be below its declared `UI_TEXT_KEYS` bound; setup still
validates the selected language resources through provenance. Other text schemas must likewise specify an encoding tag and a bounded byte
length rather than serializing a Rust string.

Presentation schemas retain the source product's validation: nonzero pulse
periods, initial zero pulse levels and 24-bit pulse colors; thirty enabled
material groups; finite star cells on one nonzero sphere; appearance texture-row
IDs below 65,536 with the same diversity constraint as extraction. External
archive membership still belongs to setup/resource validation.

Business-definition rows preserve the existing mechanical product through
explicit scalar cells, including bit patterns of float fields and packed byte
fields. The row ID must equal its ordinal, label slots must be zero, and the
product count is bounded by six. No Rust memory layout or executable pointer
is serialized. Building-default string lengths and all scalar/table widths
are checked before allocation or reconstruction.

Missing items carry no payload. Directory availability preserves the store's
reason; the manifest preserves affected feature IDs (`ai_offer_retry`,
`road_traffic`, `train_motion`, `ambient_transport`, `business_labels`,
`commodity_labels`, `trees`, `pulse_lights`, `road_light_halos`,
`building_materials`, `stars`, `appearance_materials`,
`building_construction_and_rent`, `building_defaults`, `building_placement`,
`business_initialization`, `business_script_conversion`, `business_definitions`,
`construction_allowance`, `demolition_dust`). The reader checks those
against trusted catalogue features before publishing the capability report.
There is no fabricated default for a missing product.

`Pack::from_store` builds a validated in-memory pack, `Pack::to_store` decodes
one, and `Pack::open_store` reads only its pack file. These retain the existing
`GameDataStore::get`/availability/capability interface. Setup can publish with
`BuildLock::write_store_generation`, which reopens and checks typed schemas and
references before the atomic generation rename. Setup still owns provenance,
source selection, extractor revision, generation/config transaction, and
compatibility requirements; startup is deliberately unchanged here.

Synthetic tests use invented values only. The ignored private round-trip test
extracts the supplied executable through the existing extractor, writes a
private generation under fixture scratch in `/var/tmp`, reloads it, compares
items and float bits, and deletes the generation. Original-backed packs and
source payloads must never be committed, uploaded, or produced by CI. Synthetic
file tests use temporary invented payloads and remove their generations.
