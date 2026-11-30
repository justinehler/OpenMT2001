use super::{
    ExecutableData,
    raw_pe::RawPe,
    resolver::{Binding, BindingSource, Resolution, ResolveError, Resolver},
    schema::*,
};
use crate::pe::PeImage;

#[derive(Clone, Copy)]
struct SectionSpec {
    rva: u32,
    virtual_len: u32,
    offset: u32,
    raw_len: u32,
}

const SECTION: SectionSpec = SectionSpec {
    rva: 0x3000,
    virtual_len: 0x180,
    offset: 0x200,
    raw_len: 0x100,
};

// Entirely invented PE metadata and payload. Never executable fixture code.
fn fixture(base: u32, sections: &[SectionSpec]) -> Vec<u8> {
    let len = sections
        .iter()
        .map(|s| s.offset + s.raw_len)
        .max()
        .unwrap_or(0x200);
    let mut bytes = vec![0; len as usize];
    bytes[..2].copy_from_slice(b"MZ");
    put32(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    put16(&mut bytes, 0x84, 0x14c);
    put16(&mut bytes, 0x86, sections.len() as u16);
    put16(&mut bytes, 0x94, 224);
    put16(&mut bytes, 0x98, 0x10b);
    put32(&mut bytes, 0xb4, base);
    for (index, section) in sections.iter().enumerate() {
        let at = 0x178 + index * 40;
        put32(&mut bytes, at + 8, section.virtual_len);
        put32(&mut bytes, at + 12, section.rva);
        put32(&mut bytes, at + 16, section.raw_len);
        put32(&mut bytes, at + 20, section.offset);
        for n in 0..section.raw_len {
            bytes[(section.offset + n) as usize] =
                (n as u8).wrapping_mul(7).wrapping_add(index as u8);
        }
    }
    bytes
}

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn span(start: u32, len: u32) -> CanonicalSpan {
    CanonicalSpan {
        start: CanonicalVa(start),
        len,
    }
}
fn source(offset: usize, len: usize) -> SourceSpan {
    SourceSpan {
        offset: FileOffset(offset),
        len,
    }
}
fn binding(start: u32, offset: usize, len: u32) -> Binding {
    Binding {
        schema: Schema {
            id: SchemaId(1),
            span: span(start, len),
            kind: SchemaKind::Bytes,
        },
        source: BindingSource::Raw(source(offset, len as usize)),
    }
}

#[test]
fn identity_view_matches_main_reader_byte_for_byte() {
    let bytes = fixture(0x400000, &[SECTION]);
    compare_main_reader(&bytes);
}

// Reference the pre-adapter reader's section-relative algorithm independently
// of RawPe. Compare all initialized bytes, not selected copied game constants.
fn compare_main_reader(bytes: &[u8]) {
    let word = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    let dword = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let pe = dword(0x3c) as usize;
    let base = dword(pe + 24 + 28);
    let table = pe + 24 + usize::from(word(pe + 20));
    let image = PeImage::parse(bytes).unwrap();
    for index in 0..usize::from(word(pe + 6)) {
        let entry = table + index * 40;
        let start = base + dword(entry + 12);
        let len = dword(entry + 16) as usize;
        let offset = dword(entry + 20) as usize;
        assert!(image.at(start, len).unwrap() == &bytes[offset..offset + len]);
        for delta in (0..len).step_by(13) {
            for requested in [0, 1, 4, 17, len - delta] {
                if requested <= len - delta {
                    assert!(
                        image.at(start + delta as u32, requested).unwrap()
                            == &bytes[offset + delta..offset + delta + requested]
                    );
                }
            }
            if delta + 4 <= len {
                let expected = dword(offset + delta);
                assert!(image.f32_at(start + delta as u32).unwrap().to_bits() == expected);
            }
        }
    }
}

#[test]
#[ignore = "requires the user's 1.4 executable"]
fn identity_v14_matches_main_reader_for_all_initialized_sections() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    compare_main_reader(&bytes);
}

#[test]
fn moved_sections_and_different_base_use_explicit_schema_bindings() {
    let second = SectionSpec {
        rva: 0x9000,
        offset: 0x400,
        ..SECTION
    };
    let bytes = fixture(0x700000, &[second, SECTION]);
    let raw = RawPe::parse(&bytes).unwrap();
    assert_eq!(raw.base(), UserVa(0x700000));
    assert_eq!(
        raw.file_offset(UserVa(0x703010), 4).unwrap(),
        FileOffset(0x210)
    );
    assert_eq!(
        raw.file_offset(UserVa(0x709010), 4).unwrap(),
        FileOffset(0x410)
    );
    let mut table = binding(0x401000, 0x200, 0x100);
    table.schema.kind = SchemaKind::Table {
        count: 16,
        stride: 16,
    };
    // Deliberately unsorted metadata, like an independently assembled build map.
    let resolution = Resolution::new(vec![binding(0x405000, 0x400, 0x100), table], vec![]).unwrap();
    let data = ExecutableData::resolve(bytes.clone(), resolution).unwrap();
    let view = data.view();
    assert_eq!(view.at(0x401010, 4).unwrap(), &bytes[0x210..0x214]);
    assert_eq!(view.at(0x405010, 4).unwrap(), &bytes[0x410..0x414]);
    assert!(view.at(0x703010, 4).is_err()); // no accidental native fallback
    let resolved = data.span(span(0x401010, 4)).unwrap();
    assert_eq!(resolved.schema, Some(SchemaId(1)));
    assert_eq!(
        resolved.provenance,
        Provenance::Executable(source(0x200, 0x100))
    );
}

#[test]
fn derived_and_normalized_slices_borrow_the_owner() {
    let report = super::notice::Report::default();
    let _scope = report.enter();
    let bytes = fixture(0x700000, &[SECTION]);
    let bindings = vec![
        Binding {
            schema: Schema {
                id: SchemaId(2),
                span: span(0x401000, 4),
                kind: SchemaKind::Scalar(ScalarEncoding::F32),
            },
            source: BindingSource::Derived {
                bytes: 23.0f32.to_le_bytes().to_vec(),
                method: Derivation::UnsignedToF32,
                inputs: vec![source(0x200, 4)],
            },
        },
        Binding {
            schema: Schema {
                id: SchemaId(3),
                span: span(0x402000, 4),
                kind: SchemaKind::Scalar(ScalarEncoding::U32),
            },
            source: BindingSource::Normalized {
                bytes: vec![9, 8, 7, 6],
                inputs: vec![source(0x204, 4)],
            },
        },
    ];
    let data =
        ExecutableData::resolve(bytes.clone(), Resolution::new(bindings, vec![]).unwrap()).unwrap();
    let states: Vec<_> = report.snapshot().into_iter().map(|row| row.state).collect();
    assert_eq!(
        states,
        [
            super::notice::State::Derived,
            super::notice::State::Resolved
        ]
    );
    assert!(report.notices().is_empty());
    drop(bytes); // both raw bytes and derived storage now belong to this owner
    fn borrow<'a>(view: &PeImage<'a>) -> &'a [u8] {
        view.at(0x402000, 4).unwrap()
    }
    let saved = {
        let view = data.view();
        assert_eq!(view.f32_at(0x401000).unwrap(), 23.0);
        borrow(&view)
    };
    assert_eq!(saved, [9, 8, 7, 6]);
    assert!(matches!(
        data.span(span(0x401000, 4)).unwrap().provenance,
        Provenance::Derived {
            method: Derivation::UnsignedToF32,
            ..
        }
    ));
    assert!(matches!(
        data.registrations(RegistrationFamily::Blocks),
        Err(ResolveError::UnresolvedRegistrations(_))
    ));
}

#[test]
fn schemas_reject_crossing_unregistered_overflow_and_unavailable_reads() {
    let bytes = fixture(0x700000, &[SECTION]);
    let unavailable = Binding {
        schema: Schema {
            id: SchemaId(3),
            span: span(0x402000, 4),
            kind: SchemaKind::Bytes,
        },
        source: BindingSource::Unavailable(Unavailable {
            feature: "optional decoration".into(),
            state: DependencyState::Missing,
        }),
    };
    let data = ExecutableData::resolve(
        bytes.clone(),
        Resolution::new(
            vec![
                binding(0x401000, 0x200, 8),
                binding(0x401008, 0x208, 8),
                unavailable,
            ],
            vec![],
        )
        .unwrap(),
    )
    .unwrap();
    assert!(matches!(
        data.span(span(0x401004, 8)),
        Err(ResolveError::CrossesSchema(_))
    ));
    assert!(matches!(
        data.span(span(0x401020, 1)),
        Err(ResolveError::Unresolved(_))
    ));
    assert!(matches!(
        data.span(span(u32::MAX, 2)),
        Err(ResolveError::Unresolved(_))
    ));
    assert!(matches!(
        data.span(span(0x402000, 1)),
        Err(ResolveError::Unavailable(_))
    ));
    assert!(data.view().at(0x401000, usize::MAX).is_err());
    assert!(data.view().at(0x401008, 0).is_ok());
}

#[test]
fn overlapping_candidates_and_invalid_schema_or_sources_are_rejected() {
    for start in [0x401000, 0x401004] {
        assert!(matches!(
            Resolution::new(
                vec![binding(0x401000, 0x200, 8), binding(start, 0x220, 8)],
                vec![]
            ),
            Err(ResolveError::Ambiguous(_))
        ));
    }
    let bytes = fixture(0x700000, &[SECTION]);
    for offset in [0, 0x2ff, usize::MAX] {
        let resolution = Resolution::new(vec![binding(0x401000, offset, 4)], vec![]).unwrap();
        assert!(ExecutableData::resolve(bytes.clone(), resolution).is_err());
    }
    for kind in [
        SchemaKind::Scalar(ScalarEncoding::F64),
        SchemaKind::Table {
            count: u32::MAX,
            stride: 2,
        },
        SchemaKind::Table {
            count: 0,
            stride: 0,
        },
    ] {
        let mut invalid = binding(0x401000, 0x200, 4);
        invalid.schema.kind = kind;
        assert!(Resolution::new(vec![invalid], vec![]).is_err());
    }
    assert!(Resolution::new(vec![binding(u32::MAX, 0x200, 4)], vec![]).is_err());
    let mut invalid = binding(0x401000, 0x200, 4);
    invalid.source = BindingSource::Normalized {
        bytes: vec![0; 4],
        inputs: vec![],
    };
    assert!(Resolution::new(vec![invalid], vec![]).is_err());
}

#[test]
fn native_virtual_identity_is_distinct_from_initialized_payload() {
    let bytes = fixture(0x700000, &[SECTION]);
    let identity = IdentityBinding {
        native: UserVa(0x703100),
        canonical: CanonicalVa(0x601000),
        len: 0x80,
        role: PointerRole::Object,
    };
    let data = ExecutableData::resolve(
        bytes.clone(),
        Resolution::new(vec![], vec![identity]).unwrap(),
    )
    .unwrap();
    assert!(data.raw().at(UserVa(0x703110), 4).is_err());
    assert!(data.raw().contains_virtual(UserVa(0x703110), 4));
    assert_eq!(
        data.identity(UserVa(0x703110), PointerRole::Object)
            .unwrap()
            .address,
        CanonicalVa(0x601010)
    );
    assert_eq!(
        data.identity(UserVa(0), PointerRole::Object)
            .unwrap()
            .address,
        CanonicalVa(0)
    );
    assert!(
        data.identity(UserVa(0x703180), PointerRole::Object)
            .is_err()
    );
    assert!(
        data.identity(UserVa(0x703110), PointerRole::Function)
            .is_err()
    );
    for ambiguous in [
        IdentityBinding {
            canonical: CanonicalVa(0x602000),
            ..identity
        },
        IdentityBinding {
            native: UserVa(0x703000),
            ..identity
        },
    ] {
        assert!(Resolution::new(vec![], vec![identity, ambiguous]).is_err());
    }
    let outside = IdentityBinding {
        native: UserVa(0x703180),
        ..identity
    };
    assert!(
        ExecutableData::resolve(
            bytes.clone(),
            Resolution::new(vec![], vec![outside]).unwrap()
        )
        .is_err()
    );
}

#[test]
fn parser_rejects_raw_and_virtual_overlaps_and_invalid_extents() {
    for second in [
        SectionSpec {
            rva: 0x3100,
            offset: 0x400,
            ..SECTION
        },
        SectionSpec {
            rva: 0x9000,
            offset: 0x280,
            ..SECTION
        },
    ] {
        assert!(RawPe::parse(&fixture(0x700000, &[SECTION, second])).is_err());
    }
    let bytes = fixture(0x700000, &[SECTION]);
    for (at, value) in [
        (0x3c, u32::MAX),
        (0x178 + 12, u32::MAX),
        (0x178 + 16, u32::MAX),
        (0x178 + 20, u32::MAX),
    ] {
        let mut malformed = bytes.clone();
        put32(&mut malformed, at, value);
        assert!(RawPe::parse(&malformed).is_err());
    }
    let raw = RawPe::parse(&bytes).unwrap();
    for (address, len) in [
        (0x6fffff, 1),
        (0x7030ff, 2),
        (0x703100, 1),
        (0x703000, usize::MAX),
        (u32::MAX, 2),
    ] {
        assert!(raw.at(UserVa(address), len).is_err());
    }
    // Every truncated prefix is rejected, without offset arithmetic panics.
    for end in 0..bytes.len() {
        assert!(RawPe::parse(&bytes[..end]).is_err());
    }
}

#[test]
fn relocation_directory_is_bounded_and_targets_are_native() {
    let mut bytes = fixture(0x700000, &[SECTION]);
    put32(&mut bytes, 0x98 + 92, 6);
    put32(&mut bytes, 0x98 + 96 + 5 * 8, 0x3040);
    put32(&mut bytes, 0x98 + 100 + 5 * 8, 12);
    put32(&mut bytes, 0x240, 0x3000);
    put32(&mut bytes, 0x244, 12);
    put16(&mut bytes, 0x248, 0x3010);
    put16(&mut bytes, 0x24a, 0);
    let raw = RawPe::parse(&bytes).unwrap();
    assert_eq!(raw.relocations().len(), 1);
    assert_eq!(raw.relocations()[0].address, UserVa(0x703010));
    assert_eq!(raw.relocations()[0].kind, 3);
    for (at, value) in [
        (0x244, 7),
        (0x244, 13),
        (0x244, 100),
        (0x240, 0x9000),
        (0x98 + 92, 17),
    ] {
        let mut malformed = bytes.clone();
        put32(&mut malformed, at, value);
        assert!(RawPe::parse(&malformed).is_err());
    }
}

#[test]
fn missing_or_ambiguous_topology_names_the_required_city_dependency() {
    for state in [DependencyState::Missing, DependencyState::Ambiguous] {
        let binding = Binding {
            schema: Schema {
                id: SchemaId(900),
                span: span(0x5366b8, 113 * 70),
                kind: SchemaKind::Bytes,
            },
            source: BindingSource::Unavailable(Unavailable {
                feature: "city topology".into(),
                state,
            }),
        };
        let data = ExecutableData::resolve(
            fixture(0x800000, &[SECTION]),
            Resolution::new(vec![binding], vec![]).unwrap(),
        )
        .unwrap();
        let error = crate::board::Board::from_v14(&data.view()).unwrap_err();
        assert!(
            error.contains("Required city dependency 'city topology'"),
            "{error}"
        );
        assert!(error.contains(&format!("{state:?}")), "{error}");
    }
}

#[test]
fn unknown_executable_payload_does_not_gate_optional_capabilities() {
    use super::notice::{Report, State};
    let mut bytes = fixture(0x800000, &[SECTION]);
    bytes[0x220..0x240].fill(0xad);
    let data = ExecutableData::resolve(
        bytes,
        Resolution::new(
            vec![Binding {
                schema: Schema {
                    id: SchemaId(901),
                    span: span(0x600000, 4),
                    kind: SchemaKind::Bytes,
                },
                source: BindingSource::Raw(source(0x200, 4)),
            }],
            vec![],
        )
        .unwrap(),
    )
    .unwrap();
    let report = Report::default();
    for _ in 0..3 {
        assert!(
            report
                .optional::<()>(
                    "Ambient art",
                    "optional mesh",
                    State::Missing,
                    Err("absent".into())
                )
                .is_none()
        );
    }
    assert_eq!(data.view().at(0x600000, 4).unwrap().len(), 4);
    assert_eq!(report.snapshot().len(), 1);
}
