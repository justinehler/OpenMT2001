use super::*;
use crate::executable::model_references::tests::{CODE, Fixture, HANDLES};

fn fixture() -> Fixture {
    let mut f = Fixture::new();
    let players = f.family(Family::Players);
    for row in 0..4 {
        let name = f.name(5000 + row);
        f.args(0, HANDLES + 0x800 + row as u32 * 16, name, CODE + 0xff20);
    }
    f.call(players);
    f.emit(&[0xc3]);
    f
}
#[test]
fn moved_auction_registration_preserves_furniture_and_character_roles() {
    let f = fixture();
    let raw = RawPe::parse(&f.bytes).unwrap();
    let (furniture, players) = locate(&raw).unwrap();
    for (row, name) in furniture.iter().enumerate() {
        assert_eq!(name, &format!("invented\\object_{}.mesh", 5000 + row));
    }
    for (row, name) in players.iter().enumerate() {
        assert_eq!(name, &format!("invented\\object_{row}.mesh"));
    }
}
#[test]
fn unrelated_four_row_registration_cannot_supply_auction_models() {
    let mut f = fixture();
    // Break the call from the furniture block to its player catalogue.
    let at = f.cursor - 6;
    f.bytes[at..at + 5].fill(0x90);
    assert_eq!(
        locate(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Missing
    );
}
#[test]
#[ignore = "requires supplied executable versions"]
fn original_auction_models_equal_own_source_rows() {
    const OFFSETS: [[usize; 34]; 4] = [
        [
            0x136360, 0x13632c, 0x136304, 0x1362e8, 0x1368c8, 0x13689c, 0x136874, 0x13684c,
            0x136824, 0x1367fc, 0x1367d8, 0x1367b0, 0x136784, 0x136754, 0x136728, 0x1366f8,
            0x1366cc, 0x1366a0, 0x136674, 0x136644, 0x136614, 0x1365e4, 0x1365b4, 0x136584,
            0x136558, 0x136528, 0x1364fc, 0x1364d0, 0x1364a4, 0x136474, 0x136448, 0x13641c,
            0x1363f0, 0x1363c0,
        ],
        [
            0x13723c, 0x137208, 0x1371e0, 0x1371c4, 0x1377a4, 0x137778, 0x137750, 0x137728,
            0x137700, 0x1376d8, 0x1376b4, 0x13768c, 0x137660, 0x137630, 0x137604, 0x1375d4,
            0x1375a8, 0x13757c, 0x137550, 0x137520, 0x1374f0, 0x1374c0, 0x137490, 0x137460,
            0x137434, 0x137404, 0x1373d8, 0x1373ac, 0x137380, 0x137350, 0x137324, 0x1372f8,
            0x1372cc, 0x13729c,
        ],
        [
            0x144530, 0x1444fc, 0x1444d4, 0x1444b8, 0x144a98, 0x144a6c, 0x144a44, 0x144a1c,
            0x1449f4, 0x1449cc, 0x1449a8, 0x144980, 0x144954, 0x144924, 0x1448f8, 0x1448c8,
            0x14489c, 0x144870, 0x144844, 0x144814, 0x1447e4, 0x1447b4, 0x144784, 0x144754,
            0x144728, 0x1446f8, 0x1446cc, 0x1446a0, 0x144674, 0x144644, 0x144618, 0x1445ec,
            0x1445c0, 0x144590,
        ],
        [
            0x146724, 0x1466f0, 0x1466c8, 0x1466ac, 0x146c8c, 0x146c60, 0x146c38, 0x146c10,
            0x146be8, 0x146bc0, 0x146b9c, 0x146b74, 0x146b48, 0x146b18, 0x146aec, 0x146abc,
            0x146a90, 0x146a64, 0x146a38, 0x146a08, 0x1469d8, 0x1469a8, 0x146978, 0x146948,
            0x14691c, 0x1468ec, 0x1468c0, 0x146894, 0x146868, 0x146838, 0x14680c, 0x1467e0,
            0x1467b4, 0x146784,
        ],
    ];
    for (build, key) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .enumerate()
    {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let (furniture, players) = locate(&RawPe::parse(&bytes).unwrap()).unwrap();
        for (row, (actual, offset)) in furniture
            .iter()
            .chain(&players)
            .zip(OFFSETS[build])
            .enumerate()
        {
            let tail = &bytes[offset..];
            let end = tail.iter().position(|b| *b == 0).unwrap();
            assert!(
                actual.as_bytes() == &tail[..end],
                "build {key}, auction model {row}"
            );
        }
    }
}
