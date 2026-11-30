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
            if base == 0x53be98 {
                // Commodity discovery checks the complete ordinal domain;
                // unrelated mechanics deliberately keep the colliding value.
                put(&mut bytes, row, i as u32);
            }
            for &offset in labels {
                put(&mut bytes, row + offset, 3);
            }
        }
    }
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
