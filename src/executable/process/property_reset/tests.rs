use super::*;
use crate::{executable::process, pe::PeImage};

/// Block position inside the authored data section.
const PLACE: u32 = 0x100;
const SECTION: usize = 0x1000;

/// Authored values only: every number here is invented.
fn authored(shift: u32) -> (Vec<u8>, Vec<std::collections::BTreeSet<u32>>) {
    let (mut bytes, _, bindings) = process::tests::fixture_fields(false, false, &[(0, 4)]);
    let data_offset = bytes.len() - 64;
    bytes.resize(data_offset + SECTION, 0);
    bytes[0x178 + 40 + 16..0x178 + 40 + 20].copy_from_slice(&(SECTION as u32).to_le_bytes());
    // The helper put its one field a stride into the data section.
    let start = bindings[0].native.0 - 1024 + PLACE + shift;
    for index in 0..12 {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(start + index * 4), 4)
            .unwrap()
            .0;
        bytes[offset..offset + 4].copy_from_slice(&(index as f32 + 0.5).to_bits().to_le_bytes());
    }
    (bytes, vec![[start].into()])
}

#[test]
fn moved_blocks_give_the_same_authored_products() {
    for shift in [0, 0x40] {
        let (bytes, fields) = authored(shift);
        let image = PeImage::parse(&bytes).unwrap();
        assert_eq!(
            property_reset(image.raw(), &fields).unwrap().transform,
            std::array::from_fn(|i| (i as f32 + 0.5).to_bits())
        );
    }
}

#[test]
fn missing_ambiguous_and_malformed_blocks_stay_unavailable() {
    let (mut bytes, fields) = authored(0);
    let image = PeImage::parse(&bytes).unwrap();
    let start = *fields[0].first().unwrap();
    assert_eq!(
        property_reset(image.raw(), &[Default::default()]),
        Err(Absence::Missing)
    );
    assert_eq!(
        property_reset(image.raw(), &[[start, start + 4].into()]),
        Err(Absence::Ambiguous)
    );
    // A transform that is not finite.
    let offset = image.raw().file_offset(UserVa(start), 4).unwrap().0;
    bytes[offset..offset + 4].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        property_reset(image.raw(), &fields),
        Err(Absence::Malformed)
    );
}

/// One supplied file: the reviewed positions and the code contexts alone give
/// the same products, and they equal the 1.4 file's.
fn original(name: &str) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let latest = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let products = |bytes: &[u8], known: bool| {
        let image = PeImage::parse(bytes).unwrap();
        let fields = locate(image.raw(), FIELDS, ANCHORS, known.then_some(KNOWN)).unwrap();
        property_reset(image.raw(), &fields).unwrap()
    };
    let expected = products(&latest, true);
    assert_eq!(products(&bytes, true), expected);
    assert_eq!(products(&bytes, false), expected);
    let store =
        crate::executable::game_data::extract(&PeImage::parse(&bytes).unwrap(), Default::default())
            .unwrap();
    assert_eq!(store.get(PROPERTY_RESET).unwrap(), &expected);
}

#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_property_reset() {
    original("EXE");
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_property_reset() {
    original("EXE_13");
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_property_reset() {
    original("EXE_10");
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_property_reset() {
    original("EXE_12");
}

/// On 1.4 each item the live interface captures use equals what they previously
/// read at its position.
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_products_equal_the_positions_they_replace() {
    use crate::game_data::{
        interface::{PANEL_LAYOUT, PROPERTY_PANEL},
        presentation::OWNER_COLORS,
        world::CATEGORY_CATALOG,
    };
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
    let word = |at: u32| u32::from_le_bytes(image.at(at, 4).unwrap().try_into().unwrap());
    let double = |at: u32| f64::from_le_bytes(image.at(at, 8).unwrap().try_into().unwrap());

    let owners = store.get(OWNER_COLORS).unwrap();
    for (character, color) in (0..).zip(owners.primary) {
        assert_eq!(color, word(0x541af0 + character * 40));
    }
    let reset = store.get(PROPERTY_RESET).unwrap();
    for (index, value) in (0..).zip(reset.transform) {
        assert_eq!(value, word(0x559730 + index * 4));
    }

    let layout = store.get(PANEL_LAYOUT).unwrap();
    assert_eq!(layout.metrics.prestige_bias, double(0x525050));
    assert_eq!(layout.metrics.info_icon_inset, double(0x525038));

    let panel = store.get(PROPERTY_PANEL).unwrap();
    for i in 0..3 {
        assert_eq!(panel.mode_captions[i], word(0x533238 + i as u32 * 4));
        assert_eq!(panel.mode_images[i], word(0x533244 + i as u32 * 4));
    }
    for i in 0..5 {
        assert_eq!(panel.info[i].image, word(0x533250 + i as u32 * 8));
        assert_eq!(panel.info[i].caption, word(0x533254 + i as u32 * 8));
    }
    for i in 0..4 {
        assert_eq!(panel.utility_categories[i], word(0x541eac + i as u32 * 4));
        assert_eq!(panel.other_categories[i], word(0x541ebc + i as u32 * 4));
    }

    let catalog = store.get(CATEGORY_CATALOG).unwrap();
    for (label, category) in (0..).zip(&catalog.rows) {
        assert_eq!(
            category.district,
            image.at(0x5385a4 + label * 88, 1).unwrap()[0]
        );
    }
}
