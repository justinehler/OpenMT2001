use super::*;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture() -> Vec<u8> {
    let mut b = vec![0; 0x2000];
    b[..2].copy_from_slice(b"MZ");
    put(&mut b, 0x3c, 0x80);
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    b[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut b, 0xb4, 0x700000);
    put(&mut b, 0x180, 0x1e00);
    put(&mut b, 0x184, 0x9000);
    put(&mut b, 0x188, 0x1e00);
    put(&mut b, 0x18c, 0x200);
    put(&mut b, 0x19c, 0x20000000);
    reference(&mut b, 0x305, 0x507);
    for i in 0..10 {
        // Invented, nonsequential native rows in a deliberately moved table.
        put(&mut b, 0x507 + i * 40, (i * 3 + 2) as u32);
        put(&mut b, 0x50f + i * 40, 0xffabcdef);
    }
    b
}
fn reference(b: &mut [u8], code: usize, table: usize) {
    b[code..code + 3].copy_from_slice(&[0x8d, 0x14, 0x89]);
    b[code + 3..code + 6].copy_from_slice(&[0x8b, 0x1c, 0xd5]);
    put(b, code + 6, 0x709000 + table as u32 - 0x200);
    b[code + 10] = 0x53;
}
#[test]
fn moved_bindings_keep_native_rows_and_deduplicate_code_references() {
    let mut b = fixture();
    reference(&mut b, 0x1203, 0x507);
    // Authored register choices differ at each reference; only their data-flow
    // relationship and descriptor width identify the table.
    b[0x1203 + 1] = 0x1c;
    b[0x1203 + 2] = 0xbf;
    b[0x1203 + 4] = 0x34;
    b[0x1203 + 5] = 0xdd;
    b[0x1203 + 10] = 0x56;
    let raw = RawPe::parse(&b).unwrap();
    let rows = CharacterNameBindings::extract(&raw).unwrap().rows;
    assert_eq!(
        rows,
        std::array::from_fn(|i| NativeTextRow((i * 3 + 2) as u32))
    );
}
#[test]
fn distinct_tables_are_ambiguous_even_when_payloads_agree() {
    let mut b = fixture();
    b.copy_within(0x507..0x507 + 400, 0x907);
    reference(&mut b, 0x1203, 0x907);
    assert!(
        CharacterNameBindings::extract(&RawPe::parse(&b).unwrap())
            .unwrap_err()
            .contains("ambiguous")
    );
}
#[test]
fn malformed_missing_and_wrong_scale_are_unavailable() {
    for (at, value) in [(0x50f + 3, 0), (0x305 + 5, 0x85), (0x305, 0)] {
        let mut b = fixture();
        b[at] = value;
        assert!(CharacterNameBindings::extract(&RawPe::parse(&b).unwrap()).is_err());
    }
    let mut b = fixture();
    put(&mut b, 0x507 + 40, 2);
    assert!(CharacterNameBindings::extract(&RawPe::parse(&b).unwrap()).is_err());
}
#[test]
fn missing_bank_row_and_unmapped_glyph_are_named_failures() {
    let b = fixture();
    let bindings = CharacterNameBindings::extract(&RawPe::parse(&b).unwrap()).unwrap();
    assert!(
        bindings
            .decode(&[b"abc"])
            .unwrap_err()
            .contains(CharacterNameBindings::NAME)
    );
    let mut bank = vec![b"abc".as_slice(); 32];
    bank[2] = b"z";
    assert!(bindings.decode(&bank).unwrap_err().contains("unmapped"));
}
#[test]
#[cfg(feature = "lua4")]
fn character_names_use_supplied_bank_and_missing_bindings_notice_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut bank = vec![(0u8..96).collect::<Vec<_>>()];
    bank.extend((1..32).map(|i| vec![i, 0, i + 1]));
    let offsets = bank
        .iter()
        .flat_map(|row| (row.len() as u16).to_le_bytes())
        .collect::<Vec<_>>();
    std::fs::write(dir.path().join("tycoon.off"), offsets).unwrap();
    std::fs::write(dir.path().join("tycoon.bin"), bank.concat()).unwrap();
    let mut b = fixture();
    let image = crate::pe::PeImage::parse(&b).unwrap();
    let names = crate::session::character_names(&image, dir.path()).unwrap();
    assert_eq!(names[4], vec![46, 32, 47]);
    b[0x305] = 0;
    // A retained product must be sufficient even when this PE has no source
    // descriptor reference. This catches a consumer bypassing the shared store.
    {
        use crate::game_data::{Requirement, SourceId, StoreBuilder, players::CHARACTER_NAMES};
        let mut builder = StoreBuilder::new(super::super::notice::Report::default());
        builder
            .declare(
                CHARACTER_NAMES,
                SourceId(0),
                0,
                vec![Requirement::Optional("Character names")],
                vec![],
            )
            .unwrap();
        builder
            .insert(
                CHARACTER_NAMES,
                CharacterNameBindings {
                    rows: std::array::from_fn(|i| NativeTextRow((i + 3) as u32)),
                },
                false,
            )
            .unwrap();
        let store = builder.finish().unwrap();
        let retained = crate::pe::PeImage::with_game_data(&b, &store).unwrap();
        let names = crate::session::character_names(&retained, dir.path()).unwrap();
        assert_eq!(names[4], vec![39, 32, 40]);
    }
    let image = crate::pe::PeImage::parse(&b).unwrap();
    let report = super::super::notice::Report::default();
    let _scope = report.enter();
    for _ in 0..2 {
        assert!(
            crate::session::character_names(&image, dir.path())
                .unwrap()
                .iter()
                .all(Vec::is_empty)
        );
    }
    let notices = report.notices();
    let notices = notices
        .iter()
        .filter(|notice| notice.feature == "Character names")
        .collect::<Vec<_>>();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].dependency.contains(CharacterNameBindings::NAME));
}
#[test]
#[ignore = "requires supplied executable; compares known and structural bindings with own source offsets"]
fn original_character_bindings_match_own_offset_oracle() {
    let b = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let digest = format!("{:x}", Sha256::digest(&b));
    let (_, at) = KNOWN.iter().find(|(hash, _)| *hash == digest).unwrap();
    let raw = RawPe::parse(&b).unwrap();
    let bindings = CharacterNameBindings::extract(&raw).unwrap();
    assert_eq!(bindings, discover(&raw).unwrap());
    for (i, row) in bindings.rows.iter().enumerate() {
        assert_eq!(row.0, word(&b[at + i * 40..]));
    }
    #[cfg(feature = "lua4")]
    {
        let language = crate::fixtures::path("LANGUAGE");
        let off = std::fs::read(language.join("tycoon.off")).unwrap();
        let bin = std::fs::read(language.join("tycoon.bin")).unwrap();
        let mut cursor = 0;
        let bank = off
            .as_chunks::<2>()
            .0
            .iter()
            .map(|length| {
                let end = cursor + usize::from(u16::from_le_bytes(length.try_into().unwrap()));
                let row = &bin[cursor..end];
                cursor = end;
                row
            })
            .collect::<Vec<_>>();
        let names =
            crate::session::character_names(&crate::pe::PeImage::parse(&b).unwrap(), &language)
                .unwrap();
        for (i, name) in names.iter().enumerate() {
            let native = word(&b[at + i * 40..]) as usize;
            let expected = bank[native]
                .iter()
                .map(|g| (bank[0].iter().position(|d| d == g).unwrap() as u8).wrapping_add(32))
                .collect::<Vec<_>>();
            // Never print user text in a failing assertion.
            assert!(
                *name == expected,
                "source-bank character name differs at slot {i}"
            );
        }
    }
}
