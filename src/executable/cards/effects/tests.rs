use super::*;

#[test]
fn store_holds_module_effect_parameters_and_portraits() {
    let bytes = super::super::category_selection::tests::minimal_pe();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        *data.get(EFFECT_PARAMETERS).unwrap(),
        gameplay_values::cards::EFFECT_PARAMETERS
    );
    assert_eq!(
        *data.get(NOTICE_PORTRAITS).unwrap(),
        gameplay_values::cards::NOTICE_PORTRAITS
    );
    for (character, texture) in gameplay_values::cards::NOTICE_PORTRAITS
        .textures
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            crate::human_dialog::character_portrait(&image, character as u32),
            Ok(texture)
        );
    }
    assert!(crate::human_dialog::character_portrait(&image, 10).is_err());
}

#[test]
#[ignore = "requires supplied executable fixtures"]
fn supplied_effect_values_equal_each_copys_own_positions() {
    let positions = [
        (
            "EXE_10",
            [0x11a154, 0x11a158, 0x11a0e8, 0x131ef0, 0x131ee0, 0x131b94],
        ),
        (
            "EXE_12",
            [0x11b154, 0x11b158, 0x11b0e8, 0x132d80, 0x132d70, 0x132a24],
        ),
        (
            "EXE_13",
            [0x123154, 0x123158, 0x1230e8, 0x13fe30, 0x13fe20, 0x13fa54],
        ),
        (
            "EXE",
            [0x125154, 0x125158, 0x1250e8, 0x141ebc, 0x141eac, 0x141afc],
        ),
    ];
    for (fixture, [lowest, highest, factor, transport, utilities, portraits]) in positions {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let list = |tail: usize| std::array::from_fn(|i| word(tail + 12 - i * 4));
        let product = data.get(EFFECT_PARAMETERS).unwrap();
        assert_eq!(
            product.lowest_cash_start.to_bits(),
            word(lowest),
            "{fixture}"
        );
        assert_eq!(
            product.highest_cash_start.to_bits(),
            word(highest),
            "{fixture}"
        );
        assert_eq!(
            product.buyout_factor.to_le_bytes(),
            bytes[factor..factor + 8],
            "{fixture}"
        );
        assert_eq!(product.transport_categories, list(transport), "{fixture}");
        assert_eq!(product.utility_categories, list(utilities), "{fixture}");
        assert_eq!(
            data.get(NOTICE_PORTRAITS).unwrap().textures,
            std::array::from_fn(|i| word(portraits + i * 40)),
            "{fixture}"
        );
    }
}
