//! Local planner membership (0x424170/0x420d00). The optional row follows the
//! 600 indexed records so existing property-chain consumers see the same node,
//! without allocating a real building or adding a business to the simulation.
use crate::{building_pool as pool, construction::Command};

const BASE: u32 = 0x591318;
const PREVIEW: usize = pool::COUNT;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn take(
    categories: &mut [[u8; 380]; 52],
    records: &mut Vec<[u8; 916]>,
) -> Result<Option<[u8; 916]>, String> {
    if !pool::valid_storage(records) {
        return Err("invalid planner building storage".into());
    }
    let Some(record) = records.get(PREVIEW).copied() else {
        return Ok(None);
    };
    let category = category(&record)?;
    let row = &mut categories[category];
    let previous = word(&record, 0x48);
    let next = word(&record, 0x44);
    let slot = |reference: u32| -> Result<usize, String> {
        let offset = reference
            .checked_sub(BASE)
            .ok_or("preview link before pool")?;
        if !offset.is_multiple_of(916) || offset / 916 >= 600 {
            return Err("preview link outside indexed pool".into());
        }
        Ok(offset as usize / 916)
    };
    if previous == 0 {
        put(row, 0x15c, next);
    } else {
        put(&mut records[slot(previous)?], 0x44, next);
    }
    if next == 0 {
        put(row, 0x160, previous);
    } else {
        put(&mut records[slot(next)?], 0x48, previous);
    }
    let count = word(row, 8).wrapping_sub(1);
    put(row, 8, count);
    pool::fill_occupancy(
        (&mut row[0x9c..0xcd]).try_into().unwrap(),
        std::array::from_fn(|i| i32::from(record[4 + i])),
        0,
    )?;
    records.pop();
    Ok(Some(record))
}

pub fn category(record: &[u8; 916]) -> Result<usize, String> {
    let offset = word(record, 0x40)
        .checked_sub(0x617628)
        .ok_or("preview category before pool")?;
    if !offset.is_multiple_of(380) || offset / 380 >= 52 {
        return Err("preview category outside pool".into());
    }
    Ok(offset as usize / 380)
}

pub fn restore(
    categories: &mut [[u8; 380]; 52],
    records: &mut Vec<[u8; 916]>,
    record: [u8; 916],
) -> Result<(), String> {
    if records.len() != PREVIEW {
        return Err("planner already has a temporary building".into());
    }
    let row = &mut categories[category(&record)?];
    let rectangle = std::array::from_fn(|i| i32::from(record[4 + i]));
    if !pool::can_place(row[0x9c..0xcd].try_into().unwrap(), rectangle) {
        return Err("planner footprint changed before attachment".into());
    }
    let next = word(&record, 0x44);
    let previous = word(&record, 0x48);
    records.push(record);
    if next == 0 {
        pool::append_category(row, records, PREVIEW, BASE)?;
    } else {
        // Save temporarily detaches the node. Restore its exact list position,
        // including when a real building joined the property after the preview.
        let resolve = |reference: u32| -> Result<usize, String> {
            let offset = reference
                .checked_sub(BASE)
                .ok_or("preview saved link before pool")?;
            if !offset.is_multiple_of(916) || offset / 916 >= 600 {
                return Err("preview saved link outside pool".into());
            }
            Ok(offset as usize / 916)
        };
        let reference = BASE + PREVIEW as u32 * 916;
        if previous == 0 {
            put(row, 0x15c, reference);
        } else {
            put(&mut records[resolve(previous)?], 0x44, reference);
        }
        put(&mut records[resolve(next)?], 0x48, reference);
        let count = word(row, 8).wrapping_add(1);
        put(row, 8, count);
    }
    pool::fill_occupancy(
        (&mut row[0x9c..0xcd]).try_into().unwrap(),
        rectangle,
        record[8],
    )
}

pub fn reserve(
    categories: &mut [[u8; 380]; 52],
    records: &mut Vec<[u8; 916]>,
    command: &Command,
    max_y: f32,
) -> Result<(), String> {
    if !(0..52).contains(&command.category) || !max_y.is_finite() {
        return Err("invalid planner category or model bound".into());
    }
    let mut record = [0; 916];
    put(&mut record, 0, u32::MAX);
    for (to, value) in record[4..8].iter_mut().zip(command.rectangle) {
        *to = value as u8;
    }
    record[8] = command.height as u8;
    put(&mut record, 0x14, 6);
    put(&mut record, 0x1c, u32::MAX);
    put(&mut record, 0x20, command.variation);
    put(&mut record, 0x24, command.kind);
    record[0x2c] = command.quality as u8;
    record[0x2d] = command.owner as u8;
    put(&mut record, 0x40, 0x617628 + command.category as u32 * 380);
    put(&mut record, 0x168, max_y.to_bits());
    // This row is outside the indexed pool. The zero active byte also keeps
    // generic scans from treating it as a completed/constructing real building.
    restore(categories, records, record)
}

/// Retain the same geometry-derived positions as the visible preview, without
/// registering it in the renderer's indexed building/model pools.
pub(crate) fn reserve_scene(
    categories: &mut [[u8; 380]; 52],
    records: &mut Vec<[u8; 916]>,
    command: &Command,
    scene: &crate::scene::SceneBuilding,
    parameters: &crate::building_parameters::BuildingKinds,
    date: [u8; 2],
) -> Result<(), String> {
    let row = categories
        .get(command.category as usize)
        .ok_or("preview category outside pool")?;
    let center = std::array::from_fn(|i| f32::from_bits(word(row, 0xe0 + i * 4)));
    let entrances = scene.entrance_positions(center)?;
    if entrances.len() > crate::building_geometry::MAX_ENTRANCES {
        return Err("preview entrances exceed building storage".into());
    }
    let prepared = crate::geometry::prepare(&scene.layers);
    let max_y = crate::geometry::facade_positions(&prepared)
        .into_iter()
        .chain(crate::roof::mesh(&prepared).positions)
        .map(|p| scene.local_position(p)[1])
        .fold(0_f32, f32::max);
    // Validate configured kind before attaching the temporary node.
    parameters.row(command.kind)?;
    reserve(categories, records, command, max_y)?;
    let record = &mut records[PREVIEW];
    pool::initialize_with_parameters(
        record,
        &pool::Initialization {
            rectangle: command.rectangle.map(i32::from),
            height: command.height as u32,
            center: scene.center,
            variation: command.variation,
            kind: command.kind,
            quality: command.quality,
            total_cost: 0,
            date,
        },
        parameters,
    )?;
    record[0x3f] = 0;
    record[0x2d] = command.owner as u8;
    put(record, 0x220, entrances.len() as u32);
    for (i, point) in entrances.into_iter().enumerate() {
        for (axis, value) in point.into_iter().enumerate() {
            put(record, 0x224 + i * 12 + axis * 4, value.to_bits());
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "lua4"))]
mod tests {
    use super::*;
    use crate::{ai_messages::offers::execution, ai_strategy_queries, construction, economy};

    fn command(rectangle: [i8; 4]) -> Command {
        Command {
            category: 0,
            rectangle,
            height: 3,
            kind: 0,
            business: 7,
            variation: 0,
            quality: 0,
            owner: 1,
            components: [10., 20., 30., 40.],
        }
    }
    fn records() -> Vec<[u8; 916]> {
        let mut records = vec![[0; 916]; 600];
        pool::reset(&mut records, &mut [0; 916]).unwrap();
        records
    }
    fn available(categories: &[[u8; 380]; 52], x: u32, y: u32) -> bool {
        execution::placement(&categories[0], [x, y, 2, 2])
    }

    #[test]
    fn preview_blocks_live_ai_and_admission_without_allocating_a_real_slot() {
        let mut records = records();
        let mut categories = [[0; 380]; 52];
        // The original temporary node works even with all indexed slots in use.
        for row in &mut records {
            row[0x3f] = 1;
        }
        reserve(&mut categories, &mut records, &command([0, 0, 1, 1]), 35.).unwrap();
        assert_eq!(pool::first_free(&records).unwrap(), None);
        assert_eq!(pool::indexed(&records).len(), 600);
        assert_eq!(word(&categories[0], 8), 1);
        assert_eq!(
            pool::category_chains(&categories, &records, BASE).unwrap()[0],
            [600]
        );
        assert_eq!(
            ai_strategy_queries::occupied_area(&categories[0], &records).unwrap(),
            4
        );
        assert!(!available(&categories, 0, 0));
        assert!(!construction::reserve(&command([0, 0, 1, 1]), &mut categories).unwrap());
        assert!(available(&categories, 0, 4));
        assert_eq!(word(&records[600], 0x1c), u32::MAX);
        assert_eq!(records[600][0x3f], 0);
    }

    #[test]
    fn replace_releases_first_including_an_invalid_replacement_and_cancel() {
        let mut records = records();
        let mut categories = [[0; 380]; 52];
        reserve(&mut categories, &mut records, &command([0, 0, 1, 1]), 35.).unwrap();
        take(&mut categories, &mut records).unwrap();
        // A partially overlapping new rectangle is valid once the old one leaves.
        reserve(&mut categories, &mut records, &command([0, 1, 1, 2]), 35.).unwrap();
        assert_eq!(categories[0][0x9c], 0);
        assert!(!execution::placement(&categories[0], [0, 1, 2, 2]));
        take(&mut categories, &mut records).unwrap();
        assert!(reserve(&mut categories, &mut records, &command([2, 2, 3, 3]), 35.).is_err());
        assert!(available(&categories, 0, 0));
        assert_eq!(word(&categories[0], 8), 0);
        assert_eq!(word(&categories[0], 0x15c), 0);
        assert_eq!(word(&categories[0], 0x160), 0);
        assert!(take(&mut categories, &mut records).unwrap().is_none());
    }

    struct Geometry;
    impl pool::GeometryBinding for Geometry {
        fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
            Ok(())
        }
        fn model_height(&mut self, _: u32) -> Result<f32, String> {
            Ok(10.)
        }
    }
    fn image_bytes() -> Vec<u8> {
        let mut bytes = vec![0; 0x200200];
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, 0x400000);
        put(&mut bytes, 0xc8, 0x200000);
        put(&mut bytes, 0xcc, 0x200);
        synthetic_economy::complete_defaults(&mut bytes);
        bytes
    }

    #[test]
    fn confirmation_queues_one_real_build_and_only_due_application_posts_cash() {
        let data = image_bytes();
        let image = crate::pe::PeImage::parse(&data).unwrap();
        let mut records = records();
        let mut categories = [[0; 380]; 52];
        let mut account = [0; 0x224];
        put(&mut account, 4, 1000f32.to_bits());
        let mut players = vec![economy::PlayerAccount::from_runtime(&account).unwrap()];
        let command = command([0, 0, 1, 1]);
        reserve(&mut categories, &mut records, &command, 35.).unwrap();
        assert_eq!(players[0].cash, 1000.);
        take(&mut categories, &mut records).unwrap();
        assert!(construction::reserve(&command, &mut categories).unwrap());
        let mut queue = crate::live_commands::Queue::default();
        queue
            .submit_with_delay(
                crate::live_commands::Command::Build(command),
                100,
                true,
                0,
                |_| panic!("construction applied at confirmation"),
            )
            .unwrap();
        assert_eq!(players[0].cash, 1000.);
        let mut pending = crate::pending_world::State::from_bytes(&[0; 3588]).unwrap();
        let context = construction::Context {
            image: &image,
            building_parameters: crate::building_parameters::BuildingKinds::from_image(&image)
                .unwrap(),
            building_base: BASE,
            category_base: 0x617628,
            date: [0, 0],
            ownership_timestamp: 100,
        };
        let mut applied = 0;
        let mut apply = |command: &crate::live_commands::Command| {
            let crate::live_commands::Command::Build(command) = command else {
                panic!("wrong packet")
            };
            construction::apply(
                command,
                &mut construction::World {
                    buildings: &mut records,
                    categories: &mut categories,
                    pending: &mut pending,
                    players: &mut players,
                },
                &context,
                &mut Geometry,
                |_, _| Ok(()),
            )?;
            applied += 1;
            Ok(())
        };
        queue.drain(&mut [124, 124], &mut apply).unwrap();
        queue.drain(&mut [127, 127], &mut apply).unwrap();
        queue.drain(&mut [200, 200], &mut apply).unwrap();
        assert_eq!(applied, 1);
        assert_eq!(players[0].cash, 900.);
        assert_eq!(records.len(), 600);
        assert_eq!(word(&categories[0], 8), 1);
        assert_eq!(
            pool::category_chains(&categories, &records, BASE).unwrap()[0],
            [0]
        );
        assert_eq!(records.iter().filter(|r| r[0x3f] != 0).count(), 1);
        assert!(!available(&categories, 0, 0));
    }

    #[test]
    fn temporary_membership_does_not_change_housing_rent_or_resident_counts() {
        let mut records = records();
        let mut categories = [[0; 380]; 52];
        records[0][0x3f] = 1;
        records[0][4..8].copy_from_slice(&[0, 4, 1, 5]);
        records[0][8] = 2;
        put(&mut records[0], 0x1c, 0);
        put(&mut categories[0], 0x88, 12);
        pool::append_category(&mut categories[0], &mut records, 0, BASE).unwrap();
        let mut businesses = vec![[0; 544]; 600];
        put(&mut businesses[0], 0, 1);
        businesses[0][0xe..0x10].copy_from_slice(&10u16.to_le_bytes());
        put(&mut businesses[0], 0x1dc, 50f32.to_bits());
        reserve(&mut categories, &mut records, &command([0, 0, 1, 1]), 35.).unwrap();
        let housing = crate::housing::Topology::from_runtime(&records, &categories, BASE).unwrap();
        assert_eq!(housing.average_rent(&businesses).unwrap(), 50.);
        assert_eq!(housing.categories[0].buildings, [0, 600]);
        assert_eq!(housing.categories[0].resident_counter, 12);
        let prefixes: Vec<[u8; 64]> = records
            .iter()
            .map(|r| r[..64].try_into().unwrap())
            .collect();
        let catalogs = crate::shopping::Catalogs {
            commodities: std::array::from_fn(|_| vec![]),
            fractions: std::array::from_fn(|_| vec![]),
        };
        let mut market = crate::market::Cache {
            dirty: true,
            prices: [0.; 32],
            rent: 0.,
        };
        assert_eq!(
            market
                .residential_rent(&crate::market::Inputs {
                    buildings: &prefixes,
                    businesses: &businesses,
                    catalogs: &catalogs,
                    commodities: &[crate::resident::Commodity::default(); 32],
                })
                .unwrap(),
            50.
        );
    }

    #[test]
    fn cancel_unlinks_a_preview_even_when_a_live_build_was_appended_after_it() {
        let mut records = records();
        let mut categories = [[0; 380]; 52];
        reserve(&mut categories, &mut records, &command([0, 0, 1, 1]), 35.).unwrap();
        records[0][4..8].copy_from_slice(&[0, 4, 1, 5]);
        records[0][8] = 2;
        pool::bind_category(
            &mut categories[0],
            &mut records,
            0,
            BASE,
            0x617628,
            &mut Geometry,
        )
        .unwrap();
        let before_categories = categories;
        let before_records = records.clone();
        let saved = take(&mut categories, &mut records).unwrap().unwrap();
        restore(&mut categories, &mut records, saved).unwrap();
        assert_eq!(categories, before_categories);
        assert_eq!(records, before_records);
        take(&mut categories, &mut records).unwrap();
        assert_eq!(word(&categories[0], 8), 1);
        assert_eq!(
            pool::category_chains(&categories, &records, BASE).unwrap()[0],
            [0]
        );
        assert_eq!(word(&records[0], 0x48), 0);
        assert!(available(&categories, 0, 0));
        assert!(!available(&categories, 0, 4));
    }
}

#[cfg(test)]
mod synthetic_economy {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/economy_code.rs"
    ));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/economy_defaults.rs"
    ));
}
