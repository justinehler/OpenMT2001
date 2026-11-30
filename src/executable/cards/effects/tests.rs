use super::*;
use crate::game_data::cards::testing::{CardEffectSites, seed_card_effects};

fn authored(seed: u32) -> (EffectParameters, NoticePortraits) {
    (
        EffectParameters {
            lowest_cash_start: 4096.5 + seed as f32,
            highest_cash_start: -33.25 - seed as f32,
            buyout_factor: 0.375 + f64::from(seed),
            transport_categories: [9, 1, 31, 20 + seed],
            utility_categories: [50, seed, 12, 7],
        },
        NoticePortraits {
            textures: std::array::from_fn(|i| 700 + seed * 20 + i as u32),
        },
    )
}
fn fixture(seed: u32, shift: usize) -> (Vec<u8>, CardEffectSites) {
    let mut bytes = super::super::category_selection::tests::fixture(0x380, 2, 4, 1).0;
    let (values, portraits) = authored(seed);
    let sites = seed_card_effects(&mut bytes, &values, &portraits, shift);
    (bytes, sites)
}
fn raw(bytes: &[u8]) -> RawPe<'_> {
    RawPe::parse(bytes).unwrap()
}

#[test]
fn moved_effect_sites_read_their_own_referents() {
    for (seed, shift) in [(0, 0), (3, 7), (5, 0x31)] {
        let (bytes, _) = fixture(seed, shift);
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let (values, portraits) = authored(seed);
        assert_eq!(*data.get(EFFECT_PARAMETERS).unwrap(), values);
        assert_eq!(*data.get(NOTICE_PORTRAITS).unwrap(), portraits);
    }
}

#[test]
fn dialog_portraits_come_from_the_copy_or_are_left_off() {
    let (bytes, _) = fixture(4, 3);
    let image = PeImage::parse(&bytes).unwrap();
    let (_, portraits) = authored(4);
    for (character, texture) in portraits.textures.into_iter().enumerate() {
        let shown = crate::human_dialog::character_portrait(&image, character as u32);
        assert_eq!(shown, Ok(texture));
    }
    assert!(crate::human_dialog::character_portrait(&image, 10).is_err());
    let (mut bytes, sites) = fixture(4, 3);
    bytes[sites.portrait] = 0x90;
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        crate::human_dialog::character_portrait(&image, 2),
        Ok(crate::human_dialog::NO_PORTRAIT)
    );
}

#[test]
fn conflicting_referents_are_ambiguous() {
    let (mut bytes, sites) = fixture(1, 0);
    let walk = bytes[sites.lowest..sites.lowest + 0x40].to_vec();
    let copy = sites.lowest + 0x340;
    bytes[copy..copy + walk.len()].copy_from_slice(&walk);
    assert!(parameters(&raw(&bytes)).is_ok());
    bytes[copy + 2] += 4;
    assert_eq!(parameters(&raw(&bytes)), Err(Absence::Ambiguous));
}

#[test]
fn a_missing_site_is_unavailable_with_one_notice_and_the_city_still_loads() {
    let (values, _) = authored(2);
    for damaged in 0..5 {
        let (mut bytes, sites) = fixture(2, 5);
        let site = [
            sites.lowest,
            sites.highest,
            sites.buyout,
            sites.counts[1],
            sites.counters[0],
        ][damaged];
        bytes[site] = 0x90;
        assert_eq!(
            parameters(&raw(&bytes)),
            Err(Absence::Missing),
            "site {damaged}"
        );
    }
    let (mut bytes, sites) = fixture(2, 5);
    bytes[sites.portrait] = 0x90;
    bytes[sites.buyout] = 0x90;
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    for _ in 0..3 {
        assert!(data.get(EFFECT_PARAMETERS).is_err());
        assert!(data.get(NOTICE_PORTRAITS).is_err());
    }
    assert!(data.require_city("invented_city").is_ok());
    for feature in ["Event card effects", "Message portraits"] {
        let notices = data.capabilities().notices();
        assert_eq!(notices.iter().filter(|n| n.feature == feature).count(), 1);
    }
    assert_eq!(values.transport_categories[0], 9);
}

#[test]
fn damaged_referents_are_malformed() {
    let (mut bytes, sites) = fixture(1, 0);
    bytes[sites.values..sites.values + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(parameters(&raw(&bytes)), Err(Absence::Malformed));
    let (mut bytes, sites) = fixture(1, 0);
    bytes[sites.values + 0x10] = 52;
    assert_eq!(parameters(&raw(&bytes)), Err(Absence::Malformed));
}

#[test]
#[ignore = "requires supplied executable fixtures"]
fn supplied_effect_values_equal_each_copys_own_positions() {
    // Lowest and highest search starts, buyout factor, the two category lists
    // and the first character record's portrait, as file offsets.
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
