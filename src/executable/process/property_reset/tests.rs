use super::*;
use crate::{executable::process, pe::PeImage};

#[test]
fn store_holds_gameplay_value_for_property_reset() {
    let (bytes, _, _) = process::tests::fixture_fields(false, false, &[(0, 4)]);
    let image = PeImage::parse(&bytes).unwrap();
    let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
    assert_eq!(
        store.get(PROPERTY_RESET).unwrap(),
        &gameplay_values::process::PROPERTY_RESET
    );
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
