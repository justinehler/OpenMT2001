use super::*;
use crate::{
    game_data::{
        Absence,
        cards::{AMOUNTS, RECORDS, TEXT},
    },
    pe::PeImage,
};
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture(table: usize) -> Vec<u8> {
    let mut bytes = vec![0xcd; 0x3200];
    bytes[..0x200].fill(0);
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x700000);
    for (at, value) in [
        (0xc0, 0x3000),
        (0xc4, 0x8000),
        (0xc8, 0x3000),
        (0xcc, 0x200),
    ] {
        put(&mut bytes, at, value);
    }
    crate::game_data::cards::seed_fixture(&mut bytes, table);
    put(&mut bytes, table - 8, 2.75f32.to_bits());
    for i in 0..80 {
        let row = table + i * 20;
        put(&mut bytes, row + 4, 3000 + i as u32 * 3);
        put(&mut bytes, row + 8, (i as i32 - 50) as u32);
        put(&mut bytes, row + 12, (i % 24) as u32);
        bytes[row + 16] = (i % 2) as u8;
        bytes[row + 17] = (i % 3 == 0) as u8;
    }
    bytes
}
#[test]
fn moved_table_preserves_every_row_field_and_binds_its_own_scale() {
    for table in [0x248, 0xd70, 0x23a0] {
        let bytes = fixture(table);
        let image = PeImage::parse(&bytes).unwrap();
        let store = image.game_data().unwrap();
        let product = store.get(RECORDS).unwrap();
        for (i, record) in product.rows.iter().enumerate() {
            assert_eq!(
                record.encoded().as_slice(),
                &bytes[table + i * 20..table + (i + 1) * 20]
            );
            assert_eq!(
                image
                    .text_id(super::super::text_fields::TextEntry::EventBody(i as u32))
                    .unwrap(),
                record.native_body().0
            );
        }
        assert_eq!(
            store.get(AMOUNTS).unwrap().scale.to_bits(),
            2.75f32.to_bits()
        );
        assert!(crate::event_cards::lifecycle::card(&image, 83).is_err());
    }
}
#[test]
fn discovered_scale_preserves_zero_and_signed_finite_source_bits() {
    for scale in [0f32, -2.25, 17.125] {
        let mut bytes = fixture(0x400);
        put(&mut bytes, 0x3f8, scale.to_bits());
        let image = PeImage::parse(&bytes).unwrap();
        assert_eq!(
            image
                .game_data()
                .unwrap()
                .get(AMOUNTS)
                .unwrap()
                .scale
                .to_bits(),
            scale.to_bits()
        );
    }
}
#[test]
fn scale_follows_the_instruction_relationship_instead_of_table_adjacency() {
    let mut bytes = fixture(0x400);
    let code = RawPe::parse(&bytes)
        .unwrap()
        .sections()
        .last()
        .unwrap()
        .raw
        .offset
        .0;
    let actual_scale = 0x1800;
    put(&mut bytes, actual_scale, (-7.125f32).to_bits());
    put(
        &mut bytes,
        code + 9,
        0x700000 + 0x8000 + (actual_scale - 0x200) as u32,
    );
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(AMOUNTS)
            .unwrap()
            .scale
            .to_bits(),
        (-7.125f32).to_bits()
    );
    let second = bytes[code..code + 13].to_vec();
    bytes[code + 16..code + 29].copy_from_slice(&second);
    put(&mut bytes, code + 16 + 9, 0x700000 + 0x8000 + 0x1000);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image.game_data().unwrap().get(AMOUNTS).unwrap_err().reason,
        Absence::Ambiguous
    );
}
#[test]
fn notice_variants_translate_native_rows_before_canonical_lookup() {
    use crate::executable::{
        text::{NativeTextRow, TextKey, TextNamespace},
        text_fields::TextEntry,
    };
    let bytes = fixture(0x400);
    let mut namespace = TextNamespace::unresolved(4000, &vec![0; 8000], &[]);
    for (key, row) in [(5, 3000), (9, 3001), (2, 3002)] {
        namespace.bind(TextKey(key), NativeTextRow(row)).unwrap();
    }
    let image = PeImage::parse(&bytes)
        .unwrap()
        .with_text_namespace(namespace);
    assert_eq!(image.text_id(TextEntry::EventBody(0)).unwrap(), 5);
    assert_eq!(image.text_id(TextEntry::EventNotice(0)).unwrap(), 9);
    assert_eq!(image.text_id(TextEntry::EventAffected(0)).unwrap(), 2);
    // A missing label mapping changes no card mechanics.
    assert_eq!(
        image.text_id(TextEntry::EventBody(1)).unwrap(),
        i32::MAX as u32
    );
    assert_eq!(
        crate::event_cards::lifecycle::card(&image, 1)
            .unwrap()
            .operand(),
        -49
    );
}
#[test]
fn retained_card_labels_win_over_a_later_views_text_namespace() {
    use crate::executable::{
        text::{NativeTextRow, TextKey, TextNamespace},
        text_fields::TextEntry,
    };
    let bytes = fixture(0x400);
    let mut first = TextNamespace::unresolved(4000, &vec![0; 8000], &[]);
    first.bind(TextKey(5), NativeTextRow(3000)).unwrap();
    let source = PeImage::parse(&bytes).unwrap().with_text_namespace(first);
    let data = source.game_data().unwrap();
    let mut changed = TextNamespace::unresolved(4000, &vec![0; 8000], &[]);
    changed.bind(TextKey(9), NativeTextRow(3000)).unwrap();
    let view = PeImage::with_game_data(&bytes, data)
        .unwrap()
        .with_text_namespace(changed);
    assert_eq!(view.text_id(TextEntry::EventBody(0)).unwrap(), 5);
}
#[test]
fn duplicates_and_malformed_flags_never_choose_a_plausible_wrong_card() {
    let mut bytes = fixture(0x400);
    let duplicate = bytes[0x400..0x400 + LENGTH].to_vec();
    bytes[0x1400..0x1400 + LENGTH].copy_from_slice(&duplicate);
    assert_eq!(
        records(&RawPe::parse(&bytes).unwrap(), false).unwrap_err(),
        Absence::Ambiguous
    );
    let mut bytes = fixture(0x400);
    bytes[0x400 + 71 * 20 + 17] = 2;
    assert_eq!(
        records(&RawPe::parse(&bytes).unwrap(), false).unwrap_err(),
        Absence::Missing
    );
}
#[test]
fn missing_cards_leave_city_available_and_skip_draw_with_one_notice() {
    let mut bytes = fixture(0x400);
    bytes[0x400..0x400 + LENGTH].fill(0xcd);
    let image = PeImage::parse(&bytes).unwrap();
    let report = image.game_data().unwrap().capabilities();
    let before = report.notices().len();
    let mut deck = crate::event_cards::Deck::new([7, 11, 13]);
    let saved = (deck.rng, deck.cards, deck.used, deck.remaining);
    for _ in 0..3 {
        deck.draw(1, &image, |_, _| panic!("unavailable cards replied"))
            .unwrap();
    }
    assert_eq!(saved, (deck.rng, deck.cards, deck.used, deck.remaining));
    assert!(
        image
            .game_data()
            .unwrap()
            .require_city("invented_city")
            .is_ok()
    );
    assert_eq!(report.notices().len(), before);
    assert_eq!(
        report
            .notices()
            .iter()
            .filter(|n| n.feature == "Event cards")
            .count(),
        1
    );
}
#[test]
#[ignore = "requires four supplied executable fixtures"]
fn supplied_card_rows_and_amount_scale_match_own_positions() {
    for fixture in ["EXE_10", "EXE_12", "EXE_13", "EXE"] {
        let report = crate::executable::notice::Report::default();
        let _scope = report.enter();
        check_supplied_copy(fixture);
    }
}
fn check_supplied_copy(fixture: &str) {
    let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let (_, offset) = KNOWN
        .iter()
        .find(|(id, _)| *id == hash)
        .expect("known test oracle");
    let raw = RawPe::parse(&bytes).unwrap();
    let discovered = records(&raw, false).unwrap();
    assert_eq!(discovered.1, *offset, "structural discovery source");
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    let product = data.get(RECORDS).unwrap();
    let labels = data.get(TEXT).unwrap();
    assert_eq!(*product, discovered.0);
    for (i, row) in product.rows.iter().enumerate() {
        assert!(
            row.encoded().as_slice() == &bytes[offset + i * 20..offset + (i + 1) * 20],
            "card row {i}"
        );
        let native_body = u32::from_le_bytes(
            bytes[offset + i * 20 + 4..offset + i * 20 + 8]
                .try_into()
                .unwrap(),
        );
        for (variant, actual) in [
            labels.rows[i].body,
            labels.rows[i].notice,
            labels.rows[i].affected,
        ]
        .into_iter()
        .enumerate()
        {
            let expected = native_body
                .checked_add(variant as u32)
                .filter(|native| *native <= i32::MAX as u32)
                .map(|native| image.canonical_text_id(native))
                .filter(|key| *key < i32::MAX as u32)
                .map(crate::executable::text::TextKey);
            assert!(actual == expected, "card label {i}, variant {variant}");
        }
    }
    assert_eq!(
        data.get(AMOUNTS).unwrap().scale.to_bits(),
        u32::from_le_bytes(bytes[offset - 8..offset - 4].try_into().unwrap())
    );
}
