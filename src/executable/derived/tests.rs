use super::*;
use crate::{
    executable::{ExecutableData, known, resolver::Resolution},
    pe::PeImage,
    player_manager::{Player, put, word},
};

const CAP: UserVa = UserVa(0x703020);

// Authored PE and instruction grammar with invented operands, never executed.
fn fixture(value: u32) -> Vec<u8> {
    let mut bytes = vec![0; 0x300];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    for (at, word) in [
        (0xb4, 0x700000),
        (0x180, 0x100),
        (0x184, 0x3000),
        (0x188, 0x100),
        (0x18c, 0x200),
        (0x19c, 0x6000_0020),
    ] {
        put(&mut bytes, at, word);
    }
    bytes[0x220] = 0x3d; // CMP EAX, imm32
    put(&mut bytes, 0x221, value);
    bytes[0x225] = 0x7e; // JLE with an authored displacement, never executed
    bytes[0x226] = 0x2b;
    bytes[0x227] = 0xbb; // MOV EBX, imm32 (authored register operand)
    put(&mut bytes, 0x228, value);
    bytes
}

fn decoded(bytes: &[u8]) -> Result<Binding, ResolveError> {
    integer_cap_f32(&RawPe::parse(bytes).unwrap(), CAP)
}

#[test]
fn invented_operands_resolve_to_a_typed_scalar_with_provenance() {
    for value in [0, 713, 1344, 123_456, 1 << 28] {
        let bytes = fixture(value);
        let binding = decoded(&bytes).unwrap();
        assert_eq!(binding.schema, AUCTION_RETRY_CUTOFF);
        let BindingSource::Derived {
            bytes: output,
            method,
            inputs,
        } = &binding.source
        else {
            panic!("derived scalar")
        };
        assert_eq!(output, &(value as f32).to_le_bytes());
        assert_eq!(*method, Derivation::UnsignedToF32);
        assert_eq!(
            inputs,
            &[SourceSpan {
                offset: FileOffset(0x220),
                len: 12
            }]
        );
        let data = ExecutableData::resolve(bytes, Resolution::new(vec![binding], vec![]).unwrap())
            .unwrap();
        let view = data.view();
        assert_eq!(
            view.game_data()
                .unwrap()
                .info(&crate::game_data::OFFER_RETRY.id())
                .unwrap()
                .availability,
            crate::game_data::Availability::Derived
        );
        assert_eq!(
            view.auction_retry_cutoff().unwrap().to_bits(),
            (value as f32).to_bits()
        );
        assert_eq!(
            view.f32_at(AUCTION_RETRY_CUTOFF.span.start.0)
                .unwrap()
                .to_bits(),
            (value as f32).to_bits()
        );
    }
}

#[test]
fn branch_and_register_operands_are_wildcarded() {
    for displacement in [0xa7, 0xd3, 0x00, 0x19, 0x53] {
        for register in 0..8 {
            let mut bytes = fixture(1376);
            bytes[0x226] = displacement;
            bytes[0x227] = 0xb8 | register;
            assert!(decoded(&bytes).is_ok());
        }
    }
}

#[test]
fn disagreement_overflow_and_precision_loss_are_rejected() {
    let mut disagreement = fixture(713);
    put(&mut disagreement, 0x228, 714);
    assert!(decoded(&disagreement).is_err());
    for value in [u32::MAX, i32::MAX as u32, (1 << 24) + 1, 1 << 31] {
        assert!(decoded(&fixture(value)).is_err());
    }
}

#[test]
fn malformed_shapes_sections_relocations_and_truncation_are_rejected() {
    for (at, replacement) in [(0x220, 0x35), (0x225, 0x76), (0x227, 0x90)] {
        let mut bytes = fixture(713);
        bytes[at] = replacement;
        assert!(decoded(&bytes).is_err());
    }
    for flags in [0x4000_0040, 0xe000_0020] {
        let mut bytes = fixture(713);
        put(&mut bytes, 0x19c, flags);
        assert!(decoded(&bytes).is_err());
    }
    let mut bytes = fixture(713);
    put(&mut bytes, 0x98 + 92, 6);
    put(&mut bytes, 0x98 + 96 + 5 * 8, 0x3080);
    put(&mut bytes, 0x98 + 100 + 5 * 8, 12);
    put(&mut bytes, 0x280, 0x3000);
    put(&mut bytes, 0x284, 12);
    bytes[0x288..0x28a].copy_from_slice(&0x3021u16.to_le_bytes());
    assert!(decoded(&bytes).is_err());
    let bytes = fixture(713);
    let raw = RawPe::parse(&bytes).unwrap();
    for address in [UserVa(0x7030f8), UserVa(u32::MAX), UserVa(0x702fff)] {
        assert!(integer_cap_f32(&raw, address).is_err());
    }
    for end in 0x220..0x22c {
        let mut bytes = fixture(713);
        put(&mut bytes, 0x188, (end - 0x200) as u32);
        assert!(decoded(&bytes).is_err());
    }
    assert!(known::resolve(&fixture(713)).unwrap().is_none());
}

fn player(cash: f32) -> Player {
    let mut player = Player {
        reference: 0x10010000,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    put(&mut player.bytes, 4, cash.to_bits());
    put(&mut player.bytes, 0x224, 0x12345678);
    put(&mut player.bytes, 0x228, 3);
    put(&mut player.bytes, 0x22c, 11);
    player
}

#[test]
fn real_retry_consumer_keeps_the_inclusive_loan_boundary_and_rng_order() {
    let bytes = fixture(713);
    let mut bindings = vec![decoded(&bytes).unwrap()];
    // An invented zero chance makes the first draw fail, exposing whether the
    // loan gate advanced RNG without requiring any other auction parameters.
    bindings.push(Binding {
        schema: Schema {
            id: SchemaId(0x2001),
            span: CanonicalSpan {
                start: CanonicalVa(0x525210),
                len: 4,
            },
            kind: SchemaKind::Scalar(ScalarEncoding::F32),
        },
        source: BindingSource::Raw(SourceSpan {
            offset: FileOffset(0x260),
            len: 4,
        }),
    });
    let data = ExecutableData::resolve(bytes, Resolution::new(bindings, vec![]).unwrap()).unwrap();
    let view = data.view();
    for (cash, loan, draw) in [
        (712.0, true, false),
        (713.0, true, true),
        (714.0, true, true),
        (f32::NAN, true, false),
        (712.0, false, true),
    ] {
        let mut p = player(cash);
        assert_eq!(
            crate::ai_messages::offers::auction::inbox::retry(
                &mut p,
                &[0; 128],
                &[[0; 380]; 52],
                loan,
                &view
            )
            .unwrap(),
            0
        );
        assert_eq!(word(&p.bytes, 0x224) != 0x12345678, draw);
    }
}

#[test]
#[ignore = "requires EXE_10 disc and EXE 1.4 private executables"]
fn disc_derivation_matches_reference_bits_and_reference_retry_boundaries() {
    let disc = std::fs::read(crate::fixtures::path("EXE_10")).unwrap();
    let reference = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let data =
        ExecutableData::resolve(disc.clone(), known::resolve(&disc).unwrap().unwrap()).unwrap();
    let disc_view = data.view();
    let legacy_disc = PeImage::parse(&disc).unwrap();
    let reference_view = PeImage::parse(&reference).unwrap();
    let cutoff = reference_view
        .f32_at(AUCTION_RETRY_CUTOFF.span.start.0)
        .unwrap();
    assert!(
        disc_view.auction_retry_cutoff().unwrap().to_bits() == cutoff.to_bits(),
        "disc scalar differs from reference"
    );
    assert!(
        legacy_disc.auction_retry_cutoff().unwrap().to_bits() == cutoff.to_bits(),
        "legacy consumer missed disc conversion"
    );
    assert!(
        reference_view.auction_retry_cutoff().unwrap().to_bits() == cutoff.to_bits(),
        "reference scalar changed"
    );
    // Compare the actual 1.4 retry before/at/after the gate with a private,
    // in-memory copy whose scalar came from the player's disc operands.
    let mut transcoded = reference.clone();
    let offset = reference_view
        .raw()
        .file_offset(UserVa(AUCTION_RETRY_CUTOFF.span.start.0), 4)
        .unwrap()
        .0;
    transcoded[offset..offset + 4]
        .copy_from_slice(&disc_view.auction_retry_cutoff().unwrap().to_le_bytes());
    let transcoded_view = PeImage::parse(&transcoded).unwrap();
    let mut categories = [[0; 380]; 52];
    put(&mut categories[0], 0x84, 713.0f32.to_bits());
    for (cash, admitted) in [
        (f32::from_bits(cutoff.to_bits() - 1), false),
        (cutoff, true),
        (f32::from_bits(cutoff.to_bits() + 1), true),
    ] {
        let mut left = player(cash);
        // Each draw returns one: chance passes, retry count is nonzero.
        put(&mut left.bytes, 0x228, 0);
        put(&mut left.bytes, 0x22c, 1 << 16);
        let mut right = player(cash);
        right.bytes.clone_from(&left.bytes);
        let expected = crate::ai_messages::offers::auction::inbox::retry(
            &mut left,
            &[0; 128],
            &categories,
            true,
            &reference_view,
        )
        .unwrap();
        let actual = crate::ai_messages::offers::auction::inbox::retry(
            &mut right,
            &[0; 128],
            &categories,
            true,
            &transcoded_view,
        )
        .unwrap();
        assert!(
            actual == expected && left.bytes == right.bytes,
            "reference retry changed"
        );
        assert!((actual > 0) == admitted, "unexpected loan boundary");
    }
}
