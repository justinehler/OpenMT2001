use super::testing::write_catalogs;
use super::*;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
pub(super) fn fixture() -> Vec<u8> {
    let mut bytes = vec![0; 0x6000];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x700000);
    put(&mut bytes, 0x180, 0x5e00);
    put(&mut bytes, 0x184, 0x9000);
    put(&mut bytes, 0x188, 0x5e00);
    put(&mut bytes, 0x18c, 0x200);
    // Deliberately unrelated section VA, row IDs and unaligned locations.
    write_catalogs(&mut bytes, 0x307, 0x210b);
    for i in 0..52 {
        put(&mut bytes, 0x307 + i * 88 + 0x54, (i as f32 / 8.).to_bits());
    }
    bytes
}
#[test]
fn moved_layout_uses_named_products_and_preserves_payload() {
    let bytes = fixture();
    let image = PeImage::parse(&bytes).unwrap();
    let categories = image.world_category_catalog().unwrap();
    assert_eq!(categories.rows[23].label, NativeTextRow(7023));
    assert_eq!(categories.rows[23].name, "Invented block 23");
    let styles = image.world_board_styles().unwrap();
    assert_eq!(styles.category_districts[23], 11);
    assert_eq!(styles.pavement[11], 0xff01000b);
    let mut style = crate::board_style::Style::from_v14(&image).unwrap();
    style
        .apply_source("DistrictColour Invented_does_not_exist 1 2 3")
        .unwrap_err();
    style
        .apply_source("DistrictColour Invented_district_11 3 5 7")
        .unwrap();
    assert_eq!(style.pavement[11], 0xff030507);
    #[cfg(feature = "lua4")]
    {
        let definitions = crate::initial_conditions::Definitions::from_v14(&image).unwrap();
        assert_eq!(
            definitions.rows[23],
            bytes[0x307 + 23 * 88..0x307 + 24 * 88]
        );
    }
}
#[test]
fn unrelated_string_pool_is_not_a_category_catalog() {
    let mut bytes = fixture();
    bytes.copy_within(0x307..0x307 + 52 * 88, 0x3500);
    // A string pool can accidentally satisfy row width, termination and
    // finite-word checks. It has no category-to-district relationships.
    for i in 0..52 {
        bytes[0x3500 + i * 88 + 4] = 0;
    }
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image.world_category_catalog().unwrap().rows[23].label,
        NativeTextRow(7023)
    );
    bytes[0x307 + 7 * 88 + 4] = 12;
    let image = PeImage::parse(&bytes).unwrap();
    assert!(image.world_category_catalog().is_err());
}

#[test]
fn duplicate_catalog_is_a_named_city_dependency() {
    let mut bytes = fixture();
    bytes.copy_within(0x307..0x307 + 52 * 88, 0x3500);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image.world_category_catalog().unwrap_err(),
        "city dependency world.category_catalog: ambiguous"
    );
}
#[test]
fn duplicate_districts_are_not_first_match_wins() {
    let mut bytes = fixture();
    bytes.copy_within(0x210b..0x210b + 12 * 60, 0x3501);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image.world_district_catalog().unwrap_err(),
        "city dependency world.district_catalog: ambiguous"
    );
}
#[test]
fn malformed_membership_and_unterminated_name_fail_closed() {
    let mut bytes = fixture();
    bytes[0x307 + 7 * 88 + 4] = 12;
    let image = PeImage::parse(&bytes).unwrap();
    assert!(
        image
            .world_category_catalog()
            .unwrap_err()
            .contains(CATEGORY_CATALOG)
    );
    assert!(image.world_district_catalog().is_ok());
    bytes[0x210b + 8..0x210b + 0x28].fill(b'Z');
    let image = PeImage::parse(&bytes).unwrap();
    assert!(
        image
            .world_district_catalog()
            .unwrap_err()
            .contains(DISTRICT_CATALOG)
    );
}
#[test]
#[ignore = "requires supplied executable; verifies known offsets against structural discovery"]
fn original_world_catalogs_match_offset_oracle() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let (_, offsets) = KNOWN.iter().find(|(known, _)| *known == hash).unwrap();
    let categories = category_catalog(&raw).unwrap();
    let districts = district_catalog(&raw).unwrap();
    assert_eq!(
        categories.rows,
        locate(&raw, CATEGORY_CATALOG, 52 * 88, 0, decode_categories, false)
            .unwrap()
            .rows
    );
    assert_eq!(
        districts,
        locate(&raw, DISTRICT_CATALOG, 12 * 60, 1, decode_districts, false).unwrap()
    );
    for (i, category) in categories.rows.iter().enumerate() {
        let row = &bytes[offsets[0] + i * 88..offsets[0] + (i + 1) * 88];
        assert_eq!(category.label.0, word(row));
        assert_eq!(category.district, row[4]);
        assert_eq!(
            category.name.as_bytes(),
            row[5..].split(|&byte| byte == 0).next().unwrap()
        );
    }
    for (i, district) in districts.rows.iter().enumerate() {
        let row = &bytes[offsets[1] + i * 60..offsets[1] + (i + 1) * 60];
        assert_eq!(district.pavement, word(row));
        assert_eq!(district.text, word(&row[4..]));
        assert_eq!(
            district.name.as_bytes(),
            row[8..].split(|&byte| byte == 0).next().unwrap()
        );
    }
    crate::board_style::Style::from_v14(&PeImage::parse(&bytes).unwrap()).unwrap();
    println!("offset oracle and forced structural discovery agree");
}

#[test]
fn authored_city_fixture_preserves_road_geometry_and_resolves_map_names() {
    let mut bytes = fixture();
    let map = 0x3000;
    for y in 1..4 {
        for x in 1..3 {
            bytes[map + y * 113 + x] = b'+';
        }
    }
    super::testing::write_city_inputs(&mut bytes, map);
    let image = PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    assert_eq!(board.roads.len(), 1);
    assert_eq!(board.roads[0].grid, [1, 1, 2, 3]);
    assert!(board.blocks.is_empty());
    let names = image.world_map_names().unwrap();
    assert_eq!(names.building_kinds[2], "Invented_kind_2");
    assert_eq!(names.resident_classes[1], "Invented_class_1");
}
