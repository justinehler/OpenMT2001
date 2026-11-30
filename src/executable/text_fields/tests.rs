use super::*;
use crate::{
    business_pool::BusinessCatalog,
    executable::{
        ExecutableData, known,
        raw_pe::RawPe,
        resolver::{Binding, BindingSource, Resolution},
        schema::*,
        text::{NativeTextRow, TextKey, TextNamespace},
    },
    packed_language::PackedLanguage,
};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Invented tables in a single PE section. Numeric mechanics deliberately equal
// source text IDs, so value-range rewriting would corrupt the expected rows.
fn fixture() -> Vec<u8> {
    let mut bytes = vec![0; 0x10200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    for (at, value) in [
        (0x180, 0x10000),
        (0x184, 0x130000),
        (0x188, 0x10000),
        (0x18c, 0x200),
    ] {
        put(&mut bytes, at, value);
    }
    for (base, count, stride, labels) in [
        (0x5385a0, 52, 88, &[0][..]),
        (0x53a960, 45, 116, &[4, 8][..]),
        (0x53be98, 32, 28, &[4, 8][..]),
        (0x534208, 83, 20, &[4][..]),
    ] {
        for i in 0..count {
            let row = (base - 0x530000) as usize + 0x200 + i * stride;
            bytes[row..row + stride].fill(3);
            if base == 0x53a960 || base == 0x53be98 {
                put(&mut bytes, row, i as u32);
            }
            for &offset in labels {
                put(&mut bytes, row + offset, 3);
            }
        }
    }
    crate::game_data::cards::seed_fixture(&mut bytes, 0x4408);
    // Complete invented descriptors for the named world-family extractor.
    for i in 0..52 {
        let row = 0x85a0 + 0x200 + i * 88;
        bytes[row + 4] = (i % 12) as u8;
        bytes[row + 5..row + 0x28].fill(0);
        let name = format!("Invented_category_{i}");
        bytes[row + 5..row + 5 + name.len()].copy_from_slice(name.as_bytes());
    }
    bytes
}
fn namespace() -> (TextNamespace, Vec<u8>, Vec<u8>) {
    let rows: &[&[u8]] = &[b"ABC", &[0], &[1], &[2]];
    let off: Vec<_> = rows
        .iter()
        .flat_map(|r| (r.len() as u16).to_le_bytes())
        .collect();
    let bin = rows.concat();
    let mut ns = TextNamespace::unresolved(3, &off, &bin);
    ns.bind(TextKey(0), NativeTextRow(0)).unwrap();
    ns.bind(TextKey(1), NativeTextRow(3)).unwrap();
    ns.bind(TextKey(2), NativeTextRow(1)).unwrap();
    (ns, off, bin)
}

#[test]
fn shifted_catalog_labels_leave_every_mechanical_byte_unchanged() {
    let bytes = fixture();
    let (ns, off, bin) = namespace();
    let image = PeImage::parse(&bytes)
        .unwrap()
        .with_text_namespace(ns.clone());
    let bank = PackedLanguage::parse_with_namespace(&off, bin, ns).unwrap();
    let catalog = BusinessCatalog::from_pe(&image).unwrap();
    for (i, row) in catalog.rows().iter().enumerate() {
        let mut expected = image.at(0x53a960 + i as u32 * 116, 116).unwrap().to_vec();
        for offset in [4, 8] {
            put(&mut expected, offset, 1);
        }
        assert_eq!(row.as_slice(), expected);
    }
    let definitions = crate::initial_conditions::Definitions::from_v14(&image).unwrap();
    for (i, row) in definitions.rows.iter().enumerate() {
        let mut expected = image.at(0x5385a0 + i as u32 * 88, 88).unwrap().to_vec();
        put(&mut expected, 0, 1);
        assert_eq!(row.as_slice(), expected);
    }
    let commodities = crate::commodity_script::State::from_v14(&image, [3; 5]).unwrap();
    for (i, row) in commodities.rows.iter().enumerate() {
        let mut expected = image.at(0x53be98 + i as u32 * 28, 28).unwrap().to_vec();
        for offset in [4, 8] {
            put(&mut expected, offset, 1);
        }
        assert_eq!(row.as_slice(), expected);
    }
    assert_eq!(commodities.memberships, [3; 5]);
    for entry in [
        TextEntry::BusinessName(0),
        TextEntry::CategoryLabel(51),
        TextEntry::CommodityShortName(31),
        TextEntry::EventBody(82),
    ] {
        assert_eq!(image.text_id(entry).unwrap(), 1);
        assert_eq!(bank.row(image.text_id(entry).unwrap()).unwrap(), &[2]);
    }
    assert_eq!(image.at(0x534208, 20).unwrap(), &bytes[0x4408..0x441c]);
    for entry in [
        TextEntry::BusinessName(45),
        TextEntry::CategoryLabel(52),
        TextEntry::CommodityName(32),
        TextEntry::EventBody(83),
    ] {
        assert!(image.text_id(entry).is_err());
    }
}

#[test]
fn category_labels_follow_the_located_table_not_a_fixed_address() {
    let mut bytes = fixture();
    let (old, new, len) = (0x87a0, 0xd000, 52 * 88);
    bytes.copy_within(old..old + len, new);
    bytes[old..old + len].fill(0);
    for i in 0..52 {
        // The 1.4 position still holds plausible rows with another meaning.
        put(&mut bytes, old + i * 88, 1);
        put(&mut bytes, new + i * 88, 100 + i as u32);
    }
    let image = PeImage::parse(&bytes).unwrap();
    for i in 0..52 {
        assert_eq!(image.text_id(TextEntry::CategoryLabel(i)).unwrap(), 100 + i);
    }
    assert!(image.text_id(TextEntry::CategoryLabel(52)).is_err());
}

#[test]
fn inverse_identity_rejects_aliased_roles_and_unknowns_keep_existing_ids() {
    let (mut ns, _, _) = namespace();
    ns.bind(TextKey(2), NativeTextRow(3)).unwrap(); // Conflict retires key 2.
    ns.bind(TextKey(2), NativeTextRow(3)).unwrap();
    assert_eq!(ns.canonical_key(NativeTextRow(3)), Some(TextKey(1)));
    let mut alias = TextNamespace::unresolved(4, &[0; 8], &[]);
    alias.bind(TextKey(1), NativeTextRow(3)).unwrap();
    alias.bind(TextKey(2), NativeTextRow(3)).unwrap();
    assert_eq!(alias.canonical_key(NativeTextRow(3)), None);
    let bytes = fixture();
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(image.text_id(TextEntry::BusinessName(0)).unwrap(), 3);
    let mapped = PeImage::parse(&bytes).unwrap().with_text_namespace(alias);
    assert_eq!(
        mapped.text_id(TextEntry::BusinessName(0)).unwrap(),
        i32::MAX as u32
    );
}

fn moved_fixture() -> Vec<u8> {
    let mut bytes = fixture();
    for (old, new, len) in [(0xab60, 0xd000, 45 * 116), (0xc098, 0xf000, 32 * 28)] {
        bytes.copy_within(old..old + len, new);
        bytes[old..old + len].fill(0);
        // The legacy fields still contain valid IDs, but unrelated meanings.
        for offset in [4, 8] {
            put(&mut bytes, old + offset, 1);
        }
    }
    bytes
}

#[test]
fn moved_catalogues_resolve_all_labels_before_namespace_conversion() {
    let bytes = moved_fixture();
    let (ns, off, bin) = namespace();
    let bank = PackedLanguage::parse_with_namespace(&off, bin, ns).unwrap();
    let image = PeImage::parse(&bytes).unwrap().with_source_language(&bank);
    for (count, entries) in [
        (
            45,
            [
                TextEntry::BusinessName as fn(u32) -> TextEntry<'static>,
                TextEntry::BusinessPlural,
            ],
        ),
        (
            32,
            [TextEntry::CommodityName, TextEntry::CommodityShortName],
        ),
    ] {
        for i in 0..count {
            for entry in entries {
                let key = image.text_id(entry(i)).unwrap();
                assert_eq!(key, 1);
                assert_eq!(
                    bank.row(key).unwrap(),
                    bank.native_row(NativeTextRow(3)).unwrap()
                );
            }
        }
    }
    // Retained named data wins even when a later facade has different bytes.
    let data = image.game_data().unwrap();
    let other = fixture();
    let retained = PeImage::with_game_data(&other, data).unwrap();
    assert_eq!(retained.text_id(TextEntry::BusinessName(44)).unwrap(), 1);
}

#[test]
fn missing_ambiguous_and_out_of_bank_labels_degrade_once_without_city_failure() {
    use crate::game_data::{Absence, Availability, BUSINESS_LABELS, COMMODITY_LABELS};
    for reason in [Absence::Missing, Absence::Ambiguous, Absence::Malformed] {
        let mut bytes = moved_fixture();
        match reason {
            Absence::Missing => bytes[0xd000..0xd000 + 45 * 116].fill(0),
            Absence::Ambiguous => bytes.copy_within(0xd000..0xd000 + 45 * 116, 0x6000),
            // Exactly the source-bank extent is invalid, though it fits the
            // canonical key space. Validation must precede conversion.
            _ => put(&mut bytes, 0xd000 + 44 * 116 + 8, 4),
        }
        let report = crate::executable::notice::Report::default();
        let _scope = report.enter();
        let image = PeImage::parse(&bytes).unwrap().with_native_text_rows(4);
        let data = image.game_data().unwrap();
        assert_eq!(
            data.info(&BUSINESS_LABELS.id()).unwrap().availability,
            Availability::Unavailable(reason)
        );
        assert!(data.get(COMMODITY_LABELS).is_ok());
        for _ in 0..3 {
            assert_eq!(
                image.text_id(TextEntry::BusinessName(0)).unwrap(),
                i32::MAX as u32
            );
        }
        assert_eq!(
            report
                .notices()
                .iter()
                .filter(|n| n.feature == "Business labels")
                .count(),
            1
        );
        assert!(data.require_city("any_city").is_ok());
    }
}

#[test]
fn every_label_field_rejects_out_of_bank_and_negative_native_ids() {
    use crate::game_data::{Absence, BUSINESS_LABELS, COMMODITY_LABELS};
    for (offset, key) in [(0xd000, BUSINESS_LABELS), (0xf000, COMMODITY_LABELS)] {
        for field in [4, 8] {
            for native in [4, i32::MAX as u32, u32::MAX] {
                let mut bytes = moved_fixture();
                put(&mut bytes, offset + field, native);
                let image = PeImage::parse(&bytes).unwrap().with_native_text_rows(4);
                assert_eq!(
                    image.game_data().unwrap().get(key).unwrap_err().reason,
                    Absence::Malformed
                );
            }
        }
    }
}

#[test]
fn located_absence_is_authoritative_even_when_native_tables_look_valid() {
    use crate::game_data::{Absence, BUSINESS_LABELS};
    for (state, reason) in [
        (DependencyState::Missing, Absence::Missing),
        (DependencyState::Ambiguous, Absence::Ambiguous),
        (DependencyState::Malformed, Absence::Malformed),
    ] {
        let source = ExecutableData::resolve(
            fixture(),
            Resolution::new(
                vec![Binding {
                    schema: Schema {
                        id: SchemaId(4000),
                        span: CanonicalSpan {
                            start: CanonicalVa(0x53a960),
                            len: 45 * 116,
                        },
                        kind: SchemaKind::Table {
                            count: 45,
                            stride: 116,
                        },
                    },
                    source: BindingSource::Unavailable(crate::executable::schema::Unavailable {
                        feature: "Business labels".into(),
                        state,
                    }),
                }],
                vec![],
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            source
                .game_data()
                .unwrap()
                .get(BUSINESS_LABELS)
                .unwrap_err()
                .reason,
            reason
        );
    }
}

/// Private driver supplies this copy's own bank and independently located raw
/// table offsets. No later executable/bank is used as an oracle.
#[test]
#[ignore = "requires LABEL_EXE, LABEL_LANGUAGE and LABEL_TABLES"]
fn supplied_catalogue_labels_match_own_bank() {
    let (Some(executable), Some(language), Some(tables)) = (
        crate::fixtures::optional("LABEL_EXE"),
        crate::fixtures::optional("LABEL_LANGUAGE"),
        crate::fixtures::optional("LABEL_TABLES"),
    ) else {
        eprintln!("skipped: private label inputs not configured");
        return;
    };
    let bytes = std::fs::read(executable).unwrap();
    let bank = PackedLanguage::load(&language.join("tycoon")).unwrap();
    let offsets = std::fs::read_to_string(tables).unwrap();
    let offsets: Vec<usize> = offsets
        .split_whitespace()
        .map(|v| usize::from_str_radix(v, 16).unwrap())
        .collect();
    assert_eq!(offsets.len(), 2);
    let image = PeImage::parse(&bytes).unwrap().with_source_language(&bank);
    let mut unrecognized = bytes.clone();
    unrecognized.extend_from_slice(b"invented unknown-build overlay");
    let unknown = PeImage::parse(&unrecognized)
        .unwrap()
        .with_source_language(&bank);
    for (offset, count, stride, entries, table) in [
        (
            offsets[0],
            45,
            116,
            [
                TextEntry::BusinessName as fn(u32) -> TextEntry<'static>,
                TextEntry::BusinessPlural,
            ],
            catalogs::BUSINESS,
        ),
        (
            offsets[1],
            32,
            28,
            [TextEntry::CommodityName, TextEntry::CommodityShortName],
            catalogs::COMMODITY,
        ),
    ] {
        // Force discovery independently of the authenticated-offset fast path.
        let discovered = catalogs::discover(&image, table).unwrap();
        assert!(discovered == &bytes[offset..offset + count * stride]);
        for i in 0..count {
            for (field, entry) in entries.into_iter().enumerate() {
                let native = u32::from_le_bytes(
                    bytes[offset + i * stride + 4 + field * 4..offset + i * stride + 8 + field * 4]
                        .try_into()
                        .unwrap(),
                );
                let own_meaning = bank.native_row(NativeTextRow(native)).unwrap();
                for view in [&image, &unknown] {
                    let key = view.text_id(entry(i as u32)).unwrap();
                    assert!(
                        key != i32::MAX as u32 && bank.row(key).unwrap() == own_meaning,
                        "catalogue row {i} field {field} did not resolve its own native meaning"
                    );
                }
            }
        }
    }
}

fn compare_tables(image: &PeImage<'_>, bank: &PackedLanguage) {
    let reference_bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let reference = PeImage::parse(&reference_bytes).unwrap();
    let catalog = BusinessCatalog::from_pe(image).unwrap();
    for (base, count, stride, fields) in [
        (0x5385a0, 52, 88, &[0][..]),
        (0x53a960, 45, 116, &[4, 8][..]),
        (0x53be98, 32, 28, &[4, 8][..]),
        (0x534208, 83, 20, &[4][..]),
    ] {
        for i in 0..count {
            for &field in fields {
                let native = u32::from_le_bytes(
                    image
                        .at(base + i * stride + field, 4)
                        .unwrap()
                        .try_into()
                        .unwrap(),
                );
                let entry = match (base, field) {
                    (0x5385a0, _) => TextEntry::CategoryLabel(i),
                    (0x53a960, 4) => TextEntry::BusinessName(i),
                    (0x53a960, _) => TextEntry::BusinessPlural(i),
                    (0x53be98, 4) => TextEntry::CommodityName(i),
                    (0x53be98, _) => TextEntry::CommodityShortName(i),
                    _ => TextEntry::EventBody(i),
                };
                let key = image.text_id(entry).unwrap();
                assert!(
                    key == reference.text_id(entry).unwrap(),
                    "canonical table role {base:x} row {i} field {field}"
                );
                assert!(
                    bank.row(key).unwrap() == bank.native_row(NativeTextRow(native)).unwrap(),
                    "table {base:x} row {i} field {field}"
                );
                if base == 0x53a960 {
                    let row = catalog.row(i as usize).unwrap();
                    assert_eq!(
                        u32::from_le_bytes(
                            row[field as usize..field as usize + 4].try_into().unwrap()
                        ),
                        key
                    );
                }
            }
        }
    }
}

#[cfg(feature = "lua4")]
fn compare_language(image: &PeImage<'_>, bank: &PackedLanguage) {
    let reference_bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let reference = PeImage::parse(&reference_bytes).unwrap();
    let mut runtime = crate::lua4::Runtime::new().unwrap();
    crate::level_catalog::script::register_language(&mut runtime, image).unwrap();
    let bindings = image.language_bindings().unwrap();
    assert_eq!(bindings.len(), 97);
    for binding in bindings {
        let entry = TextEntry::LanguageConstant(&binding.name);
        let key = image.text_id(entry).unwrap();
        assert!(
            key == reference.text_id(entry).unwrap(),
            "canonical language role"
        );
        assert!(
            bank.row(key).unwrap() == bank.native_row(NativeTextRow(binding.native_id)).unwrap()
        );
        assert!(
            runtime
                .number(std::str::from_utf8(&binding.name).unwrap())
                .unwrap()
                == Some(f64::from(key))
        );
    }
}

#[test]
#[ignore = "requires EXE and LANGUAGE"]
fn supplied_v14_named_labels_preserve_native_rows() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let bank = PackedLanguage::load(&crate::fixtures::path("LANGUAGE").join("tycoon")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    compare_tables(&image, &bank);
    #[cfg(feature = "lua4")]
    compare_language(&image, &bank);
}

#[test]
#[ignore = "requires EXE_13 and LANGUAGE (identical supplied bank)"]
fn supplied_v13_named_labels_preserve_native_rows() {
    let bytes = std::fs::read(crate::fixtures::path("EXE_13")).unwrap();
    let resolution = known::resolve(&bytes).unwrap().unwrap();
    let owner = ExecutableData::resolve(bytes, resolution).unwrap();
    let bank = PackedLanguage::load(&crate::fixtures::path("LANGUAGE").join("tycoon")).unwrap();
    compare_tables(&owner.view(), &bank);
    #[cfg(feature = "lua4")]
    compare_language(&owner.view(), &bank);
}

#[test]
#[ignore = "requires EXE_10 and VOTING_OLD_LANGUAGE"]
fn supplied_disc_named_labels_use_shifted_native_rows() {
    let bytes = std::fs::read(crate::fixtures::path("EXE_10")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    // Independently checked source extents for this test only. These do not
    // claim discovery or complete city support for the earlier executable.
    let bindings = [
        (0x5385a0, 52 * 88, 0x128548),
        (0x53a960, 45 * 116, 0x12a9f0),
        (0x53be98, 32 * 28, 0x12bf28),
        (0x534208, 83 * 20, 0x124228),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (start, len, offset))| {
        let source = SourceSpan {
            offset: FileOffset(offset),
            len: len as usize,
        };
        assert!(raw.contains_source(source));
        Binding {
            schema: Schema {
                id: SchemaId(i as u16),
                span: CanonicalSpan {
                    start: CanonicalVa(start),
                    len,
                },
                kind: SchemaKind::Bytes,
            },
            source: BindingSource::Raw(source),
        }
    })
    .collect();
    let owner = ExecutableData::resolve(bytes, Resolution::new(bindings, vec![]).unwrap()).unwrap();
    let bank =
        PackedLanguage::load(&crate::fixtures::path("VOTING_OLD_LANGUAGE").join("tycoon")).unwrap();
    compare_tables(&owner.view(), &bank);
    // Disc language-family discovery is outside the 1.3/1.4 decoder's scope;
    // this oracle validates the typed table roles independently of that family.
}

/// `VERSION_SETS` is a private directory of genuine releases: `v10`, `v12`,
/// `v13` and `v14`, each holding `mc.exe` and its own `language/tycoon` bank.
#[test]
#[ignore = "requires VERSION_SETS"]
fn supplied_releases_resolve_category_labels_and_districts_like_1_4() {
    let Some(root) = crate::fixtures::optional("VERSION_SETS") else {
        eprintln!("skipped: private release sets not configured");
        return;
    };
    let mut reference = None;
    // 1.4 first: it is the reference the older releases must agree with.
    for version in ["v14", "v10", "v12", "v13"] {
        let directory = root.join(version);
        let bytes = std::fs::read(directory.join("mc.exe")).unwrap();
        let bank = PackedLanguage::load(&directory.join("language/tycoon")).unwrap();
        let source = PeImage::parse(&bytes).unwrap().with_source_language(&bank);
        let data = source.game_data().unwrap();
        // The running city retains the store; panel loaders parse afresh.
        let retained = PeImage::with_game_data(&bytes, data)
            .unwrap()
            .with_source_language(&bank);
        let parsed = PeImage::parse(&bytes).unwrap();
        let labels = |image: &PeImage<'_>| -> Vec<(u32, Vec<u8>)> {
            (0..52)
                .map(|i| {
                    let key = image.text_id(TextEntry::CategoryLabel(i)).unwrap();
                    (key, bank.row(key).unwrap().to_vec())
                })
                .collect()
        };
        let found = labels(&retained);
        assert!(labels(&parsed) == found, "{version}: panel view");
        let districts: Vec<_> = (0..52)
            .map(|i| crate::ai_strategy_queries::category_district(&retained, i).unwrap())
            .collect();
        let groups: Vec<_> = (0..12)
            .map(|i| crate::ai_strategy_queries::group(&retained, i).unwrap())
            .collect();
        match &reference {
            None => {
                // On 1.4 the named products are the very rows read before.
                let word = |at| u32::from_le_bytes(parsed.at(at, 4).unwrap().try_into().unwrap());
                for i in 0..52 {
                    let row = 0x5385a0 + i as u32 * 88;
                    assert_eq!(found[i].0, parsed.canonical_text_id(word(row)), "label {i}");
                    assert_eq!(districts[i], parsed.at(row + 4, 1).unwrap()[0], "row {i}");
                }
                for (district, group) in groups.iter().enumerate() {
                    for (slot, &id) in group.iter().enumerate() {
                        let at = 0x5397ac + district as u32 * 60 + slot as u32 * 4;
                        assert_eq!(id as u32, word(at), "district {district} slot {slot}");
                    }
                }
                reference = Some((found, districts, groups));
            }
            Some((labels, kinds, members)) => {
                for i in 0..52 {
                    assert!(found[i] == labels[i], "{version}: category label {i}");
                }
                assert!(&districts == kinds, "{version}: category districts");
                assert!(&groups == members, "{version}: district membership");
            }
        }
        println!("{version}: 52 labels and 12 districts agree");
    }
}
