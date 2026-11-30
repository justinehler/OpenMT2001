use super::*;
use crate::{executable::ExecutableData, pe::PeImage};

fn synthetic() -> Vec<u8> {
    let mut bytes = vec![0; 0x300];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    bytes[0xb4..0xb8].copy_from_slice(&0x700000u32.to_le_bytes());
    for (at, value) in [
        (0x180, 0x100u32),
        (0x184, 0x9000),
        (0x188, 0x100),
        (0x18c, 0x200),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (i, byte) in bytes[0x200..].iter_mut().enumerate() {
        *byte = (i as u8).wrapping_mul(13).wrapping_add(7);
    }
    bytes
}

fn invented_family(canonical: u32, offset: usize, len: usize) -> RawFamily {
    RawFamily {
        schema: Schema {
            id: SchemaId(9),
            span: CanonicalSpan {
                start: CanonicalVa(canonical),
                len: len as u32,
            },
            kind: SchemaKind::Bytes,
        },
        source: SourceSpan {
            offset: FileOffset(offset),
            len,
        },
    }
}

#[test]
fn published_digests_identify_whole_files_only() {
    use syn::visit::Visit;

    // Enforce the stricter policy used here: no per-region digest at any
    // length. Only the whole-file hash may be published, and its input must
    // cover at least 64 bytes. This also guards future metadata additions.
    let file = syn::parse_file(include_str!("../known.rs")).unwrap();
    let raw = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Struct(item) if item.ident == "RawFamily" => Some(item),
            _ => None,
        })
        .unwrap();
    let fields: Vec<_> = raw
        .fields
        .iter()
        .map(|field| field.ident.as_ref().unwrap().to_string())
        .collect();
    assert_eq!(fields, ["schema", "source"]);

    #[derive(Default)]
    struct Digests(Vec<String>);
    impl<'ast> Visit<'ast> for Digests {
        fn visit_lit_str(&mut self, literal: &'ast syn::LitStr) {
            let value = literal.value();
            if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                self.0.push(value);
            }
        }
    }
    let mut published = Digests::default();
    published.visit_file(&file);
    const {
        assert!(V10.source_length >= 64);
        assert!(
            V13.source_length >= 64,
            "published digest input is too short"
        );
    }
    let expected: Vec<String> = [&V13, &V10]
        .into_iter()
        .map(|build| {
            build
                .sha256
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        })
        .collect();
    assert_eq!(
        published.0, expected,
        "only whole-file digests may be published"
    );
}

#[test]
fn metadata_is_sorted_disjoint_and_well_formed() {
    for family in V13.families {
        assert!(family.schema.is_valid());
        assert_eq!(family.source.len, family.schema.span.len as usize);
    }
    for pair in V13.families.windows(2) {
        assert!(pair[0].schema.span.end().unwrap() <= u64::from(pair[1].schema.span.start.0));
    }
}

#[test]
fn unsorted_families_resolve_subspans_without_crossing_boundaries() {
    let bytes = synthetic();
    let raw = RawPe::parse(&bytes).unwrap();
    let families = [
        invented_family(0x401010, 0x240, 16),
        invented_family(0x401000, 0x200, 16),
    ];
    let resolution = resolve_families(&raw, &families).unwrap();
    assert_eq!(
        resolution.bindings()[0].schema.span.start,
        CanonicalVa(0x401000)
    );
    let data = ExecutableData::resolve(bytes.clone(), resolution).unwrap();
    let view = data.view();
    assert_eq!(view.at(0x401003, 7).unwrap(), &bytes[0x203..0x20a]);
    assert_eq!(view.at(0x401010, 16).unwrap(), &bytes[0x240..0x250]);
    assert!(view.at(0x40100f, 2).is_err());
    assert!(view.at(0x709000, 1).is_err());
}

#[test]
fn overlaps_and_unbacked_sources_fail() {
    let bytes = synthetic();
    let raw = RawPe::parse(&bytes).unwrap();
    let first = invented_family(0x401000, 0x200, 16);
    let overlap = invented_family(0x40100f, 0x230, 16);
    assert!(matches!(
        resolve_families(&raw, &[first, overlap]),
        Err(ResolveError::Ambiguous(_))
    ));
    let mut outside = first;
    outside.source.offset = FileOffset(0x2f8);
    assert!(resolve_families(&raw, &[outside]).is_err());
}

#[test]
fn raw_families_cannot_import_loader_pointer_fields() {
    let mut bytes = synthetic();
    // A valid relocation block in the invented section targets its first word.
    bytes[0xf4..0xf8].copy_from_slice(&6u32.to_le_bytes());
    bytes[0x120..0x124].copy_from_slice(&0x9080u32.to_le_bytes());
    bytes[0x124..0x128].copy_from_slice(&12u32.to_le_bytes());
    bytes[0x280..0x284].copy_from_slice(&0x9000u32.to_le_bytes());
    bytes[0x284..0x288].copy_from_slice(&12u32.to_le_bytes());
    bytes[0x288..0x28a].copy_from_slice(&0x3000u16.to_le_bytes());
    bytes[0x28a..0x28c].fill(0);
    let raw = RawPe::parse(&bytes).unwrap();
    let family = invented_family(0x401000, 0x200, 16);
    assert!(resolve_families(&raw, &[family]).is_err());
}

#[test]
fn unknown_hash_is_a_discovery_miss_and_keeps_the_raw_view_available() {
    let bytes = synthetic();
    assert!(resolve(&bytes).unwrap().is_none());
    assert!(find(&Sha256::digest(&bytes).into()).is_none());
    assert_eq!(
        PeImage::parse(&bytes).unwrap().at(0x709000, 4).unwrap(),
        &bytes[0x200..0x204]
    );
}

// Independent oracle: locate a reference region in the other file using full
// equality or unique enclosing contexts, with loader relocations masked only
// OUTSIDE the requested payload. No production native offsets are consulted.
fn masked(bytes: &[u8], raw: &RawPe<'_>) -> Vec<u8> {
    let mut masked = bytes.to_vec();
    for relocation in raw.relocations() {
        if let Ok(offset) = raw.file_offset(relocation.address, 4) {
            masked[offset.0..offset.0 + 4].fill(0);
        }
    }
    masked
}

fn unique(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let mut matches = haystack
        .windows(needle.len())
        .enumerate()
        .filter_map(|(at, bytes)| (bytes == needle).then_some(at));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn independent_offset(
    reference: &RawPe<'_>,
    target: &RawPe<'_>,
    reference_bytes: &[u8],
    target_bytes: &[u8],
    reference_mask: &[u8],
    target_mask: &[u8],
    span: CanonicalSpan,
) -> usize {
    let address = span.start.0;
    let len = span.len as usize;
    let offset = reference.file_offset(UserVa(address), len).unwrap().0;
    if address == 0x535920 {
        // This complete four-word palette occurs twice. Two independently
        // ported Locator consumers identify the correct one by ordered fields.
        let mut source_start = None;
        for refs in [
            [0x410657, 0x410662, 0x41066e, 0x41067a],
            [0x4121c1, 0x4121cd, 0x4121d9, 0x4121e4],
        ] {
            for (field, operand) in refs.into_iter().enumerate() {
                let read = |raw: &RawPe<'_>| {
                    u32::from_le_bytes(raw.at(UserVa(operand), 4).unwrap().try_into().unwrap())
                };
                assert_eq!(read(reference), address + field as u32 * 4);
                let native_start = read(target).checked_sub(field as u32 * 4).unwrap();
                assert!(source_start.is_none_or(|start| start == native_start));
                source_start = Some(native_start);
            }
        }
        return target
            .file_offset(UserVa(source_start.unwrap()), len)
            .unwrap()
            .0;
    }
    for padding in [0, 16, 32, 64, 128, 256] {
        if len + padding * 2 < 12 || offset < padding {
            continue;
        }
        let start = offset - padding;
        let end = offset + len + padding;
        let Some(needle) = reference_mask.get(start..end) else {
            continue;
        };
        if !reference.contains_source(SourceSpan {
            offset: FileOffset(start),
            len: needle.len(),
        }) {
            continue;
        }
        if unique(reference_mask, needle) != Some(start) {
            continue;
        }
        let Some(found) = unique(target_mask, needle) else {
            continue;
        };
        let found = found + padding;
        if target.contains_source(SourceSpan {
            offset: FileOffset(found),
            len,
        }) && target_bytes[found..found + len] == reference_bytes[offset..offset + len]
        {
            return found;
        }
    }
    panic!("no independent raw-family oracle at {address:08x}, length {len}");
}

#[test]
#[ignore = "requires EXE (1.4) and EXE_13 private original fixtures"]
fn every_v13_raw_family_matches_independent_original_expectations() {
    let reference_bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let target_bytes = std::fs::read(crate::fixtures::path("EXE_13")).unwrap();
    assert!(
        <[u8; 32]>::from(Sha256::digest(&reference_bytes))
            == digest("1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b")
    );
    let reference = RawPe::parse(&reference_bytes).unwrap();
    let target = RawPe::parse(&target_bytes).unwrap();
    let reference_mask = masked(&reference_bytes, &reference);
    let target_mask = masked(&target_bytes, &target);
    let resolution = resolve(&target_bytes).unwrap().expect("known 1.3 fixture");
    for binding in resolution.bindings() {
        let span = binding.schema.span;
        let offset = independent_offset(
            &reference,
            &target,
            &reference_bytes,
            &target_bytes,
            &reference_mask,
            &target_mask,
            span,
        );
        let BindingSource::Raw(source) = binding.source else {
            panic!("raw family");
        };
        assert_eq!(source.offset, FileOffset(offset));
        let expected = reference
            .at(UserVa(span.start.0), span.len as usize)
            .unwrap();
        // Avoid dumping original payloads even if the assertion fails.
        assert!(
            target.file_at(source).unwrap() == expected,
            "family {:08x}",
            span.start.0
        );
    }
    let data = ExecutableData::resolve(target_bytes, resolution).unwrap();
    let view = data.view();
    let board = crate::board::Board::from_v14(&view).unwrap();
    board.crossing_topology().unwrap();
    crate::board_style::Style::from_v14(&view).unwrap();
    crate::business_pool::BusinessCatalog::from_pe(&view).unwrap();
    crate::skirmish::Options::from_pe(&view).unwrap();
    crate::sky::stars(&view).unwrap();
    crate::resident::MovementSettings::from_parameters("", &view).unwrap();
    // All three aliased/default copy shapes still fit their declared families.
    for (start, len) in [(0x53edb8, 260), (0x53fa18, 264), (0x540570, 264)] {
        assert!(view.at(start, len).unwrap() == reference.at(UserVa(start), len).unwrap());
    }
}
