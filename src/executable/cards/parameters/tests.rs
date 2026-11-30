use super::*;
use crate::game_data::cards::testing::{seed_category_predicate, seed_selection_parameters};
fn bits(product: &SelectionParameters) -> [u32; 6] {
    [
        product.external_threshold,
        product.owned_threshold,
        product.category_threshold,
        product.monopoly_floor,
        product.monopoly_retention,
        product.ownership_discount,
    ]
    .map(f32::to_bits)
}
fn fixture(table: usize, values: [f32; 6]) -> (Vec<u8>, usize) {
    let mut bytes = super::super::category_selection::tests::fixture(table, 2, 4, 1).0;
    // A new authored executable section with another predicate cannot affect
    // parameter discovery, and its instruction operands have unrelated VAs.
    let predicate = seed_category_predicate(&mut bytes, table, 3, 6, 2);
    seed_selection_parameters(&mut bytes, predicate, values);
    (bytes, predicate - 2)
}
#[test]
fn moved_scalar_operands_preserve_source_bits_without_value_signatures() {
    for (table, values) in [
        (0x380, [13.25, -4.5, 7.125, -0., 0.375, 0.625]),
        (0x1907, [-17., 0., -8.5, 42.25, -2.125, 8.375]),
    ] {
        let (bytes, _) = fixture(table, values);
        let raw = RawPe::parse(&bytes).unwrap();
        assert_eq!(
            bits(&extract(&raw, false).unwrap()),
            values.map(f32::to_bits)
        );
        let image = PeImage::parse(&bytes).unwrap();
        assert_eq!(
            bits(
                image
                    .game_data()
                    .unwrap()
                    .get(SELECTION_PARAMETERS)
                    .unwrap()
            ),
            values.map(f32::to_bits)
        );
    }
}
#[test]
fn conflicting_scalar_referents_and_nonfinite_values_are_unavailable() {
    let (mut bytes, code) = fixture(0x380, [3.; 6]);
    let duplicate = bytes[code + 64..code + 104].to_vec();
    bytes[code + 352..code + 392].copy_from_slice(&duplicate);
    let original = word(&bytes, code + 66).unwrap();
    bytes[code + 354..code + 358].copy_from_slice(&(original + 4).to_le_bytes());
    assert_eq!(
        extract(&RawPe::parse(&bytes).unwrap(), false),
        Err(Absence::Ambiguous)
    );
    let (mut bytes, code) = fixture(0x380, [3.; 6]);
    bytes[code + 448..code + 452].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
    assert_eq!(
        extract(&RawPe::parse(&bytes).unwrap(), false),
        Err(Absence::Malformed)
    );
}
#[test]
#[ignore = "requires supplied executable fixtures"]
fn supplied_selection_scalars_equal_each_copys_own_positions() {
    for (fixture, positions) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .zip(POSITIONS)
    {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let expected = positions.map(|at| word(&bytes, at).unwrap());
        assert_eq!(
            bits(
                image
                    .game_data()
                    .unwrap()
                    .get(SELECTION_PARAMETERS)
                    .unwrap()
            ),
            expected,
            "{fixture}"
        );
        assert_eq!(
            bits(&extract(image.raw(), false).unwrap()),
            expected,
            "{fixture} structural discovery"
        );
    }
}
