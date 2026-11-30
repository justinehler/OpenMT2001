use super::*;
use crate::{game_data::audio::AUCTION_VOICES, pe::PeImage};
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn write_references(bytes: &mut [u8], base: u32, table: usize, code: usize, variation: usize) {
    for role in 0..3 {
        let at = code + role * 8;
        bytes[at] = 0x8b;
        bytes[at + 1] = 0x04 | ((((role + variation) % 8) as u8) << 3);
        bytes[at + 2] =
            ((((role + variation) % 4) as u8) << 6) | ((((role + variation) % 8) as u8) << 3) | 5;
        put(
            bytes,
            at + 3,
            base + 0x8000 + (table - 0x200) as u32 + role as u32 * 4,
        );
    }
}
fn fixture(base: u32, table: usize, roles: [&str; 3]) -> Vec<u8> {
    let mut bytes = vec![0xcd; 0x3900];
    bytes[..0x200].fill(0);
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&3u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, base);
    for (section, rva, raw, size) in [
        (0xb8, 0x8000, 0x200, 0x2000),
        (0xe0, 0x12000, 0x2400, 0x1000),
        (0x108, 0x18000, 0x3800, 0x100),
    ] {
        put(&mut bytes, section + 8, size);
        put(&mut bytes, section + 12, rva);
        put(&mut bytes, section + 16, size);
        put(&mut bytes, section + 20, raw);
    }
    put(&mut bytes, 0x108 + 36, 0x60000020);
    write_references(&mut bytes, base, table, 0x3800, base as usize / 0x10000);
    let mut next = 0x2400;
    for actor in 0..10 {
        for (role, suffix) in roles.iter().enumerate() {
            let name = format!("inventedactor_{actor}_{suffix}.wav");
            put(
                &mut bytes,
                table + actor * 12 + role * 4,
                base + 0x12000 + (next - 0x2400) as u32,
            );
            bytes[next..next + name.len()].copy_from_slice(name.as_bytes());
            bytes[next + name.len()] = 0;
            next += name.len() + 1;
        }
    }
    bytes
}
#[test]
fn moved_pointer_tables_keep_all_thirty_owned_names_in_role_order() {
    for (base, table, roles) in [
        (0x700000, 0x400, ["alpha", "beta", "gamma"]),
        (0x980000, 0x1700, ["first", "second", "third"]),
    ] {
        let bytes = fixture(base, table, roles);
        let image = PeImage::parse(&bytes).unwrap();
        let voices = image.game_data().unwrap().get(AUCTION_VOICES).unwrap();
        assert_eq!(auction_voices(image.raw(), false).unwrap().1, table);
        for actor in 0..10 {
            for (role, suffix) in roles.iter().enumerate() {
                assert_eq!(
                    voices.rows[actor][role],
                    format!("inventedactor_{actor}_{suffix}.wav")
                );
            }
        }
    }
}
#[test]
fn duplicate_complete_table_is_ambiguous_even_with_identical_names() {
    let mut bytes = fixture(0x700000, 0x400, ["alpha", "beta", "gamma"]);
    let second = bytes[0x400..0x478].to_vec();
    bytes[0x800..0x878].copy_from_slice(&second);
    write_references(&mut bytes, 0x700000, 0x800, 0x3840, 3);
    assert_eq!(
        auction_voices(&RawPe::parse(&bytes).unwrap(), false).unwrap_err(),
        Absence::Ambiguous
    );
}
#[test]
fn names_at_section_end_are_bounded_and_missing_voices_do_not_block_a_city() {
    let mut bytes = fixture(0x700000, 0x400, ["alpha", "beta", "gamma"]);
    let source = RawPe::parse(&bytes).unwrap();
    let first = name(&source, word(&bytes[0x400..0x404])).unwrap();
    let offset = 0x3400 - first.len() - 1;
    bytes[offset..offset + first.len()].copy_from_slice(first.as_bytes());
    bytes[offset + first.len()] = 0;
    put(
        &mut bytes,
        0x400,
        0x700000 + 0x12000 + (offset - 0x2400) as u32,
    );
    assert!(auction_voices(&RawPe::parse(&bytes).unwrap(), false).is_ok());
    let last = 0x33ff;
    bytes[last] = b'x';
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    for _ in 0..3 {
        assert_eq!(
            data.get(AUCTION_VOICES).unwrap_err().reason,
            Absence::Missing
        );
    }
    assert!(data.require_city("invented_city").is_ok());
    assert_eq!(
        data.capabilities()
            .notices()
            .iter()
            .filter(|n| n.feature == "Auction voices")
            .count(),
        1
    );
}
#[test]
#[ignore = "requires four supplied executable fixtures"]
fn supplied_voice_bindings_match_own_pointer_positions() {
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
    let image = PeImage::parse(&bytes).unwrap();
    let discovered = auction_voices(image.raw(), false).unwrap();
    assert_eq!(discovered.1, *offset);
    let voices = image.game_data().unwrap().get(AUCTION_VOICES).unwrap();
    assert!(*voices == discovered.0);
    for actor in 0..10 {
        for role in 0..3 {
            let at = offset + actor * 12 + role * 4;
            let pointer = word(&bytes[at..at + 4]);
            assert!(
                voices.rows[actor][role] == name(image.raw(), pointer).unwrap(),
                "actor {actor}, role {role}"
            );
        }
    }
}
