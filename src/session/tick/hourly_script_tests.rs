//! Original-backed coverage of the hourly script callbacks (BlockUnlock and
//! the other level script handlers) against the resident topology (#1642).
use super::Policy as Ticks;
use crate::{
    fixtures,
    game_data::ai::{HourlyCallback, SCRIPT_CALLBACKS},
    session::{CommandAssets, Inputs, Policy, Session, load_era_styles},
};

fn one_tick() -> Ticks {
    use crate::{hourly, scheduler};
    Ticks {
        scheduler: scheduler::Controls {
            iterations: 1,
            abort: false,
            alternate_script_active: false,
            network_enabled: false,
            network_override: false,
            deadline: u32::MAX,
            gate_32: false,
            gate_32_offset: false,
            before_six_sound: 0,
        },
        calendar: crate::clock::Controls {
            years_per_day: 0,
            suppress_rollover_query: false,
            rollover_events_enabled: false,
            autosave_disabled: true,
        },
        hourly: hourly::Controls {
            suppressed: false,
            world_mode: 1,
            before_six_sound: 0,
            network_enabled: false,
            network_override: false,
        },
        camera: [0., 20., 0.],
        distance_disabled: false,
        notifications: false,
        effect_model: 0,
        market_share_prior: [0.; 6],
        player_message_prior: [0; 48],
        ai_event_gate: false,
    }
}

/// The era callback (BlockUnlock) runs at 10:00, after that hour's category
/// pass has already rebuilt the resident topology. What it builds must be
/// visible to residents as soon as it returns, not an hour later.
#[test]
#[ignore = "requires supplied v1.4 level scripts, archive, models and parameters"]
fn building_added_by_the_era_callback_reaches_the_resident_topology_at_once() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let read = |key| std::fs::read(fixtures::path(key)).unwrap();
            let executable = read("EXE");
            let directory = read("ARCHIVE_DIR");
            let archive = read("ARCHIVE_BIN");
            let build = read("BUILD_FILE");
            let parameters = read("PARAMETERS");
            let timetable = read("TIMETABLE");
            let image = crate::pe::PeImage::parse(&executable).unwrap();
            let board = crate::board::Board::from_v14(&image).unwrap();
            let file = crate::build_file::BuildFile::parse(&build).unwrap();
            let index =
                crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let default = fixtures::path("DEFAULT_SETTINGS");
            let scripts = default.parent().unwrap().parent().unwrap();
            let names = std::array::from_fn(|_| Vec::new());
            let inputs = Inputs {
                tree_locators: None,
                image: &image,
                board: &board,
                file: &file,
                people: crate::people::PeopleModels::load(&image, &index, &archive).unwrap(),
                vehicle_models: crate::traffic::road::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                transport_models: crate::traffic::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                road_routes: read("ROAD_ROUTE_TABLE"),
                scripts,
                parameters: std::str::from_utf8(&parameters).unwrap(),
                era_styles: load_era_styles(fixtures::path("PARAMETERS").parent().unwrap())
                    .unwrap(),
                timetable: std::str::from_utf8(&timetable).unwrap(),
                scenario: "SCENARIO3",
                difficulty: 0,
                selected_character: 4,
                profile_name: b"Era callback test",
                character_names: &names,
            };
            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let mut session = Session::initialize(
                inputs,
                Policy {
                    seed: 0x1234_5678,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
            )
            .unwrap();

            // A block with a free edge cell, and the name the script resolves
            // back to that block (the original keeps the last duplicate name).
            let map_names = image.world_map_names().unwrap();
            let (category, x, y) = (0..52)
                .find_map(|category| {
                    let name = &map_names.categories[category];
                    let last = map_names
                        .categories
                        .iter()
                        .rposition(|other| other.eq_ignore_ascii_case(name));
                    if name.is_empty() || last != Some(category) {
                        return None;
                    }
                    let occupancy: &[u8; 49] = session.world.categories[category][0x9c..0xcd]
                        .try_into()
                        .unwrap();
                    (0..7)
                        .flat_map(|x| (0..7).map(move |y| (x, y)))
                        .find(|&(x, y)| crate::building_pool::can_place(occupancy, [x, y, x, y]))
                        .map(|(x, y)| (category, x, y))
                })
                .expect("a stock city keeps a free edge cell in some block");
            let era = image
                .game_data()
                .unwrap()
                .get(SCRIPT_CALLBACKS)
                .unwrap()
                .name(HourlyCallback::Era)
                .to_owned();
            assert_eq!(era, "BlockUnlock");
            session
                .scripts
                .runtime
                .execute(
                    "era callback",
                    format!(
                        "calls=0; slot=-2; \
                         function CATCHEVENT_{era}(a) \
                           calls=calls+1; \
                           slot=AddBuilding('{}',{x},{y},1,1,3,'RESIDENTIAL',176,'high'); \
                           AddBusiness(slot,'apartments') \
                         end",
                        map_names.categories[category]
                    )
                    .as_bytes(),
                    &mut |_, _| Err("declaration called host".into()),
                )
                .unwrap();

            let before = session.population.shopping.nodes[category].len();
            // 09:59 on the last tick of the hour: this batch crosses to 10:00.
            session.world.pause.bytes = [0; 9];
            session.world.clock.calendar[0] = 9;
            session.world.clock.timing[1] = 624;
            session.world.clock.timing[2] = 624;
            session.world.clock.timing[5] = 1;
            let mut ticks = one_tick();
            session
                .advance_session(&assets, &mut ticks, |_, _| Ok(0))
                .unwrap();
            assert_eq!(session.world.clock.hour(), 10);

            assert_eq!(session.scripts.runtime.number("calls").unwrap(), Some(1.));
            let slot = session.scripts.runtime.number("slot").unwrap().unwrap();
            assert!(slot >= 0., "AddBuilding refused the free cell: {slot}");
            let slot = slot as usize;
            let topology = &session.population.shopping;
            assert_eq!(topology.nodes[category].len(), before + 1);
            assert!(
                topology.nodes[category]
                    .iter()
                    .any(|node| node.building == slot as i32),
                "the new building is missing from the category's resident nodes"
            );
            assert_eq!(topology.building_categories[slot], category as i16);
            assert!(topology.building_businesses[slot].is_some());
            // The session's hooks lack the business-notification binding the
            // preview frontend supplies; that is the only script complaint.
            let warnings = session.scripts.runtime.warnings();
            assert!(
                warnings
                    .messages
                    .iter()
                    .all(|m| m.contains("NotifyBusiness")),
                "{warnings:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
