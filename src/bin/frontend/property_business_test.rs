//! Business report regressions and a private original report fixture.
use super::*;
#[test]
#[ignore = "private original property report fixture"]
fn matches_native_property_reports() {
    let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_PROPERTY_REPORTS")).unwrap();
    let mut at = 8;
    assert_eq!(&bytes[..8], b"MTPRPT01");
    fn word(bytes: &[u8], at: &mut usize) -> u32 {
        let v = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
        *at += 4;
        v
    }
    fn records<const N: usize>(bytes: &[u8], at: &mut usize, count: usize) -> Vec<[u8; N]> {
        (0..count)
            .map(|_| {
                let v = bytes[*at..*at + N].try_into().unwrap();
                *at += N;
                v
            })
            .collect()
    }
    assert_eq!(word(&bytes, &mut at), 0x37f);
    let players = word(&bytes, &mut at) as usize;
    let hour = word(&bytes, &mut at);
    let tick = word(&bytes, &mut at);
    let clock = openmt2001::clock::Clock {
        calendar: [hour, 0, 0, 0, 0],
        timing: [tick, tick, 0, 0, 0, 0],
    };
    let categories: [[u8; 380]; 52] = records(&bytes, &mut at, 52).try_into().unwrap();
    let buildings = records(&bytes, &mut at, 600);
    let businesses = records(&bytes, &mut at, 600);
    let info = records(&bytes, &mut at, 45);
    let products = std::array::from_fn(|_| std::array::from_fn(|i| [i as u32, 0]));
    let exe = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&exe).unwrap();
    let report = Report::from_saved_indices(
        &SavedInputs {
            categories: &categories,
            buildings: &buildings,
            businesses: &businesses,
            info: &info,
            products: &products,
            clock: &clock,
        },
        players,
        0,
        &image,
    )
    .unwrap();
    // Native fixture supplies independent original live links as well as
    // original saved indices. Poison the latter: runtime admission must resolve
    // the heads, not accidentally reuse stale save membership bytes.
    let mut live_headers = categories;
    for row in &mut live_headers {
        row[12..16].fill(0);
    }
    for (live, original) in live_headers.iter().zip(&categories) {
        assert_eq!(&live[0x84..0x88], &original[0x84..0x88]);
    }
    let resolved =
        crate::block_information::land_rent::runtime_memberships(&live_headers, &buildings)
            .unwrap();
    let runtime_report = Report::from_memberships(
        &SavedInputs {
            categories: &live_headers,
            buildings: &buildings,
            businesses: &businesses,
            info: &info,
            products: &products,
            clock: &clock,
        },
        players,
        0,
        &image,
        &resolved,
    )
    .unwrap();
    assert_eq!(runtime_report.profit, report.profit);
    assert_eq!(runtime_report.efficiency, report.efficiency);
    assert_eq!(runtime_report.value, report.value);
    let build_refs: Vec<_> = buildings.iter().map(|r| r.as_slice()).collect();
    let business_refs: Vec<_> = businesses.iter().map(|r| r.as_slice()).collect();
    let saved_refs: Vec<_> = categories.iter().map(|r| r.as_slice()).collect();
    let runtime_refs: Vec<_> = live_headers.iter().map(|r| r.as_slice()).collect();
    let saved_rent = crate::block_information::land_rent::from_records(
        &saved_refs,
        &build_refs,
        &business_refs,
        players,
        &image,
    )
    .unwrap();
    let runtime_rent = crate::block_information::land_rent::from_memberships(
        &runtime_refs,
        &build_refs,
        &business_refs,
        players,
        &image,
        &resolved,
    )
    .unwrap();
    for category in 0..52 {
        let slots = |rows: &[crate::block_information::land_rent::Row]| {
            rows.iter()
                .filter_map(|r| match r {
                    crate::block_information::land_rent::Row::Business(b) => {
                        Some((b.slot, b.owner, b.label, b.rent))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            slots(&saved_rent[category]),
            slots(&runtime_rent[category]),
            "original live LandRent links{category}"
        );
    }
    fn events(report: &Report, category: usize, mode: u32, period: u32) -> Vec<(u32, Vec<u32>)> {
        let mut actual = Vec::new();
        for row in report.rows(category, mode as usize + 2, period == 0) {
            match row {
                Row::Empty => actual.push((0, vec![1137])),
                Row::Blank => actual.push((9, vec![])),
                Row::Heading(owner) => actual.push(if *owner == 0 {
                    (2, vec![1116])
                } else {
                    (1, vec![u32::from(*owner)])
                }),
                Row::Total { owner, amount } => {
                    actual.push((8, vec![]));
                    actual.push((if *owner == 0 { 2 } else { 0 }, vec![66]));
                    actual.push((3, vec![amount.to_bits()]));
                    if *amount < 0. {
                        actual.push((7, vec![10, if *owner == 0 { 0 } else { 2 }, 0]));
                    }
                }
                Row::Business {
                    slot,
                    label,
                    value,
                    accent,
                    negative,
                } => {
                    actual.push((0, vec![*label]));
                    actual.push(match value {
                        Value::Integer(v) => (4, vec![*v as u32]),
                        Value::Money(v) => (3, vec![v.to_bits()]),
                        Value::Ratio(a, b) => (5, vec![*a, *b]),
                        Value::Label(v) => (0, vec![*v]),
                    });
                    if mode != 2 {
                        actual.push((
                            7,
                            if *negative {
                                vec![10, if *accent { 2 } else { 0 }, u32::from(*accent)]
                            } else {
                                vec![9, if *accent { 3 } else { 0 }, u32::from(*accent)]
                            },
                        ));
                    }
                    actual.push((6, vec![*slot as u32]));
                }
            }
        }
        actual
    }
    let count = word(&bytes, &mut at);
    for case in 0..count {
        let category = word(&bytes, &mut at) as usize;
        let mode = word(&bytes, &mut at);
        let period = word(&bytes, &mut at);
        let n = word(&bytes, &mut at);
        let expected = (0..n)
            .map(|_| {
                let tag = word(&bytes, &mut at);
                let n = word(&bytes, &mut at);
                (
                    tag,
                    (0..n).map(|_| word(&bytes, &mut at)).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        let actual = events(&report, category, mode, period);
        assert_eq!(
            actual, expected,
            "case{case} category{category} mode{mode} period{period}"
        );
    }
    let extra = word(&bytes, &mut at);
    for case in 0..extra {
        let category = word(&bytes, &mut at) as usize;
        let mode = word(&bytes, &mut at);
        let period = word(&bytes, &mut at);
        let business = word(&bytes, &mut at) as usize;
        let n = word(&bytes, &mut at);
        let mut controlled = businesses.clone();
        controlled[business] = bytes[at..at + 544].try_into().unwrap();
        at += 544;
        let expected = (0..n)
            .map(|_| {
                let tag = word(&bytes, &mut at);
                let n = word(&bytes, &mut at);
                (
                    tag,
                    (0..n).map(|_| word(&bytes, &mut at)).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        let report = Report::from_saved_indices(
            &SavedInputs {
                categories: &categories,
                buildings: &buildings,
                businesses: &controlled,
                info: &info,
                products: &products,
                clock: &clock,
            },
            players,
            0,
            &image,
        )
        .unwrap();
        assert_eq!(
            events(&report, category, mode, period),
            expected,
            "controlled negative case{case}"
        );
    }
    assert_eq!(at, bytes.len());
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn synthetic_image() -> Vec<u8> {
    let mut bytes = vec![0; 0x40140];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x40);
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x46..0x48].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0x74, 0x400000);
    put(&mut bytes, 0x84, 0x120000);
    put(&mut bytes, 0x88, 0x40000);
    put(&mut bytes, 0x8c, 0x100);
    // This authored report initializer is discovered through its bounded
    // thirteen-field sum, rather than an implicit canonical-address fallback.
    for (at, value) in [
        (0xa8, 64),
        (0xac, 0x1000),
        (0xb0, 64),
        (0xb4, 0x40100),
        (0xc4, 0x60000020),
    ] {
        put(&mut bytes, at, value);
    }
    let mut code = vec![0xd9, 0x05];
    code.extend(0x525040u32.to_le_bytes());
    code.extend([0x8d, 0x42, 0x24]);
    code.push(0xbb);
    code.extend(13u32.to_le_bytes());
    code.extend([0xd8, 0x00]);
    code.extend([0x83, 0xc0, 4]);
    code.push(0x4b);
    code.extend([0x75, 0xf8]);
    code.push(0xc3);
    bytes[0x40100..0x40100 + code.len()].copy_from_slice(&code);
    put(&mut bytes, 0x525040 - 0x520000 + 0x100, 0f32.to_bits());

    for (address, value) in [
        (0x52502c, 0.5f32),
        (0x525034, 1.),
        (0x5250e0, 0.01),
        (0x525af4, 0.6),
        (0x525c50, 0.4),
    ] {
        put(&mut bytes, address - 0x520000 + 0x100, value.to_bits());
    }
    let at = 0x5250e8 - 0x520000 + 0x100;
    bytes[at..at + 8].copy_from_slice(&0.5f64.to_le_bytes());
    for (i, category) in [0i32, 1, -1, -1].into_iter().enumerate() {
        put(
            &mut bytes,
            0x5397ac - 0x520000 + 0x100 + i * 4,
            category as u32,
        );
    }
    bytes
}

struct SyntheticBlock {
    categories: [[u8; 380]; 52],
    buildings: [[u8; 916]; 3],
    businesses: [[u8; 544]; 3],
    clock: openmt2001::clock::Clock,
}
impl SyntheticBlock {
    fn new() -> Self {
        let mut block = Self {
            categories: [[0; 380]; 52],
            buildings: [[0; 916]; 3],
            businesses: [[0; 544]; 3],
            clock: openmt2001::clock::Clock {
                calendar: [6, 0, 0, 0, 0],
                timing: [62_500, 100, 0, 0, 0, 0],
            },
        };
        block.categories[0][5] = 2;
        put(&mut block.categories[0], 0x15c, 0x591318);
        for (slot, owner) in [1, 2, 0].into_iter().enumerate() {
            let building = &mut block.buildings[slot];
            put(building, 0x1c, slot as u32);
            put(building, 0x30, 100);
            put(building, 0x38, 1000f32.to_bits());
            put(building, 0x40, 0x617628);
            if slot < 2 {
                put(building, 0x44, 0x591318 + (slot as u32 + 1) * 916);
            }
            block.businesses[slot][8..10].copy_from_slice(&(slot as i16).to_le_bytes());
            block.businesses[slot][0xa] = owner;
        }
        block
    }
    fn report(&self, viewer: u8, image: &PeImage<'_>) -> Result<Report, String> {
        let memberships = crate::block_information::land_rent::runtime_memberships(
            &self.categories,
            &self.buildings,
        )?;
        Report::from_memberships(
            &SavedInputs {
                categories: &self.categories,
                buildings: &self.buildings,
                businesses: &self.businesses,
                info: &[[0; 116]; 45],
                products: &[[[0; 2]; 6]; 45],
                clock: &self.clock,
            },
            2,
            viewer,
            image,
            &memberships,
        )
    }
}
fn money(report: &Report, slot: usize) -> f32 {
    report
        .rows(0, 4, false)
        .iter()
        .find_map(|row| match row {
            Row::Business {
                slot: actual,
                value: Value::Money(value),
                ..
            } if *actual == slot => Some(*value),
            _ => None,
        })
        .unwrap()
}

#[test]
fn own_business_uses_sale_while_rival_and_city_use_takeover_for_each_viewer() {
    let bytes = synthetic_image();
    let data = openmt2001::game_data::testing::authored_ai(&bytes).unwrap();
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let block = SyntheticBlock::new();
    for (viewer, expected) in [(0, [400., 2000., 2000.]), (1, [2000., 400., 2000.])] {
        let report = block.report(viewer, &image).unwrap();
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|slot| money(&report, slot)),
            expected
        );
    }
    assert!(block.report(2, &image).is_err());
}

#[test]
fn takeover_decay_uses_normal_ticks_at_the_625_tick_boundary() {
    let bytes = synthetic_image();
    let data = openmt2001::game_data::testing::authored_ai(&bytes).unwrap();
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let mut block = SyntheticBlock::new();
    for normal in [100, 724, 725] {
        block.clock.timing[1] = normal;
        for total in [normal, 62_500, 125_000] {
            block.clock.timing[0] = total;
            let report = block.report(1, &image).unwrap();
            assert_eq!(money(&report, 1), 400.);
            for slot in [0, 2] {
                let expected = if normal < 725 { 2000. } else { 1980.1 };
                // The original keeps binary32 intermediates in its decay premium.
                assert!(
                    (money(&report, slot) - expected).abs() < 0.0002,
                    "slot{slot}, total{total}, normal{normal}"
                );
            }
        }
    }
}

#[test]
fn takeover_rows_keep_location_premium_and_complete_group_discount() {
    let bytes = synthetic_image();
    let data = openmt2001::game_data::testing::authored_ai(&bytes).unwrap();
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let mut block = SyntheticBlock::new();
    put(&mut block.categories[0], 0x84, 1f32.to_bits());
    let report = block.report(1, &image).unwrap();
    assert_eq!(money(&report, 0), 2500.);
    assert_eq!(money(&report, 1), 400.);
    assert_eq!(money(&report, 2), 2500.);

    block.categories[1][5] = 2;
    let report = block.report(1, &image).unwrap();
    assert_eq!(money(&report, 0), 600.);
    assert_eq!(money(&report, 1), 400.);
    assert_eq!(money(&report, 2), 600.);
}
