use super::*;
use crate::game_data::cards::SelectionParameters;

const POSITIONS: [[usize; 6]; 4] = [
    [0x11ab8c, 0x11a178, 0x11ab94, 0x11ac90, 0x11ab64, 0x11a02c],
    [0x11bb8c, 0x11b178, 0x11bb98, 0x11bc90, 0x11bb64, 0x11b02c],
    [0x123b94, 0x123178, 0x123ba0, 0x123c98, 0x123b64, 0x12302c],
    [0x125ba4, 0x125178, 0x125bb0, 0x125ca8, 0x125b64, 0x12502c],
];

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

#[test]
fn store_holds_module_selection_parameters() {
    let bytes = super::super::category_selection::tests::minimal_pe();
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        *image
            .game_data()
            .unwrap()
            .get(SELECTION_PARAMETERS)
            .unwrap(),
        gameplay_values::cards::SELECTION_PARAMETERS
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
        let expected =
            positions.map(|at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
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
    }
}
