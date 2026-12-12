use super::*;
use crate::ai_messages::offers::auction::{State as Auction, activation};
use crate::player_manager::Player;
use crate::save::{SaveFile, extension};

fn mid_bidding(room: bool) -> Auction {
    let mut auction = Auction::default();
    let controller = &mut auction.controller;
    controller.reference = 0x7f4758;
    controller.active_count = 1;
    controller.record.fill(0xa5);
    for (at, value) in [
        (4, 1),
        (0x50, u32::MAX),
        (0x54, 1),
        (0x58, 0),
        (0x5c, 1),
        (0x60, 1),
        (0x64, 1),
        (0x68, 550),
        (0x6c, 2150),
        (0x74, 2),
        (0x78, 76),
        (0x80, 149),
        (0x84, 0),
        (0x88, 550),
        (0x150, 0),
    ] {
        put(&mut controller.record, at, value);
    }
    controller.record[0x70] = 0;
    controller.record[0x7c] = u8::from(room);
    controller.record[0x7d] = u8::from(!room);
    for i in 0..6 {
        controller.record[8 + i * 12] = u8::from(i < 2);
        put(
            &mut controller.record,
            12 + i * 12,
            if i == 1 { 2150 } else { 550 },
        );
        controller.record[16 + i * 12] = u8::from(i == 0);
        controller.record[17 + i * 12] = 0;
        controller.record[18 + i * 12] = u8::from(i == 2);
    }
    auction.presentation.countdown = 149;
    auction.presentation.countdown_last = 3;
    auction.presentation.visible = !room;
    auction.presentation.announcement = [1, 0, 550];
    auction
}

fn host(room: bool) -> AuctionHostState {
    let mut controls = State::default();
    controls.timer.remaining = 123;
    AuctionHostState {
        controls,
        visible: room,
        interface_ticks: 1000,
        announcement_seconds: Some(3),
        announcement_dispatch: Default::default(),
    }
}

fn save_bytes(source: &Auction, room: bool, engine: bool) -> Vec<u8> {
    let mode = if room { 2 } else { 1 };
    let mut bytes = Vec::new();
    for (tag, payload) in [
        (0x200u32, vec![0; 20]),
        (0x400, super::super::words([0, 0, 0, 0, 0, mode])),
        (0x8000, source.controller.record.to_vec()),
    ] {
        bytes.extend(tag.to_le_bytes());
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
    }
    bytes.extend(u32::MAX.to_le_bytes());
    bytes.extend([0; 4]);
    if engine {
        let continuation =
            AuctionContinuation::capture_state(source, 0, mode, Some(host(room)), 0).unwrap();
        extension::append_version(&mut bytes, &[(14, continuation.encode())], 2).unwrap();
    }
    bytes
}

fn players() -> Vec<Player> {
    (0..3)
        .map(|i| {
            let mut bytes = vec![0; 0x1e50];
            bytes[0x10] = 1;
            put(&mut bytes, 0x154, u32::from(i != 0));
            put(&mut bytes, 8, 17 + i);
            put(&mut bytes, 0x224, 0x1234_5678 + i);
            put(&mut bytes, 0x228, 214013);
            put(&mut bytes, 0x22c, 2531011);
            Player {
                reference: i + 1,
                bytes,
                auxiliaries: Vec::new(),
            }
        })
        .collect()
}

/// Use the save parser, native load callback and activation used by Session and
/// Host, then the same extension application used by the Load Game worker.
fn load(bytes: &[u8], mode: AuctionLoadMode) -> (Auction, Vec<Player>, Option<AuctionHostState>) {
    let save = SaveFile::parse(bytes).unwrap();
    let logic_mode = save.clock().unwrap().timing[5];
    let mut auction = Auction::default();
    let mut categories = vec![[0; 380]; 2];
    let mut players = players();
    let continuation = extension::Extension::parse(&save)
        .unwrap()
        .map(|extension| {
            let mut continuation =
                AuctionContinuation::decode(extension.required(14).unwrap()).unwrap();
            continuation.validate_native(&save).unwrap();
            // The runtime extension is restored before Host activates the room.
            continuation.activation_player_flags = players
                .iter()
                .filter(|p| word(&p.bytes, 0x154) == 1)
                .map(|p| (p.reference, p.bytes[0x1df8]))
                .collect();
            continuation
        });
    crate::auction_restore::restore(
        save.auction().unwrap().unwrap(),
        &mut auction,
        &mut categories,
        &[1; 3],
        0,
        logic_mode,
        |call, controller, presentation, categories| {
            if call == crate::auction_restore::Call::PrepareAuctionScene {
                activation::activate(
                    controller,
                    presentation,
                    &mut players,
                    categories,
                    false,
                    |call, _, _| {
                        Ok(match call {
                            activation::Call::CameraWord(i) => 0x1234_0000 + u32::from(i),
                            activation::Call::Camera => 99,
                            _ => 0,
                        })
                    },
                )?;
            }
            Ok(())
        },
    )
    .unwrap();
    let host = continuation.as_ref().and_then(|continuation| {
        continuation
            .apply_runtime(&mut auction, &mut players, Some(logic_mode), mode)
            .unwrap()
            .cloned()
    });
    (auction, players, host)
}

#[test]
fn native_validation_requires_matching_room_logic_mode() {
    let source = mid_bidding(true);
    let continuation =
        AuctionContinuation::capture_state(&source, 0, 2, Some(host(true)), 0).unwrap();
    for room in [false, true] {
        let bytes = save_bytes(&source, room, false);
        let save = SaveFile::parse(&bytes).unwrap();
        assert_eq!(save.auction().unwrap(), Some(&source.controller.record));
        assert_eq!(continuation.validate_native(&save).is_ok(), room);
    }
}

#[test]
fn room_load_restarts_original_and_engine_saves_and_exact_mode_is_explicit() {
    let source = mid_bidding(true);
    for engine in [false, true] {
        let bytes = save_bytes(&source, true, engine);
        let (restarted, bidders, widgets) = load(&bytes, AuctionLoadMode::default());
        let record = &restarted.controller.record;
        assert_eq!(word(record, 0x6c), 550);
        assert_eq!(word(record, 0x68), 550);
        assert_eq!(word(record, 0x74), 0);
        assert_eq!(word(record, 0x78), 0);
        assert_eq!(word(record, 0x60), u32::MAX);
        assert_eq!(word(record, 0x64), 0);
        assert_eq!(
            word(record, 0x58),
            1,
            "room setup rotates past the opening bidder"
        );
        assert_eq!((record[0x7c], record[0x7d], record[0x70]), (1, 0, 0));
        assert_eq!(restarted.controller.active_count, 1);
        for i in 0..6 {
            assert_eq!(record[8 + i * 12], u8::from(i < 3));
            assert_eq!(word(record, 12 + i * 12), if i == 0 { 550 } else { 0 });
            assert_eq!(&record[16 + i * 12..19 + i * 12], &[0; 3]);
            assert_eq!(&record[9 + i * 12..12 + i * 12], &[0xa5; 3]);
            assert_eq!(record[19 + i * 12], 0xa5);
        }
        for range in [0x71..0x74, 0x7e..0x84, 0x84..0x8c, 0x150..0x154] {
            assert_eq!(&record[range.clone()], &source.controller.record[range]);
        }
        assert_eq!(word(record, 0x8c), 0x1234_0000, "keep the activated camera");
        assert_eq!(word(record, 0x154), 99, "keep the activated transition");
        assert!(
            widgets.is_none(),
            "keep the freshly built 800-tick controls"
        );
        for (i, bidder) in bidders.iter().enumerate() {
            let mut expected = players().remove(i).bytes;
            expected[0x1df8] = u8::from(i != 0);
            assert_eq!(bidder.bytes, expected, "only the AI joined byte changes");
        }
        if engine {
            let (exact, bidders, widgets) = load(&bytes, AuctionLoadMode::ExactContinuation);
            let mut expected = source.controller.record;
            put(&mut expected, 0x154, 99);
            assert_eq!(exact.controller.record, expected);
            assert_eq!(widgets.unwrap().controls.timer.remaining, 123);
            assert!(bidders.iter().all(|p| p.bytes[0x1df8] == 0));
        }
    }
}

#[test]
fn announcement_load_is_identical_in_both_modes() {
    let source = mid_bidding(false);
    let bytes = save_bytes(&source, false, true);
    let (ordinary, bidders, ordinary_host) = load(&bytes, AuctionLoadMode::default());
    let (exact, exact_bidders, exact_host) = load(&bytes, AuctionLoadMode::ExactContinuation);
    assert_eq!(ordinary.controller.record, source.controller.record);
    assert_eq!(ordinary.controller.record, exact.controller.record);
    assert_eq!(
        ordinary.presentation.countdown, 100,
        "native whole-second rounding"
    );
    assert_eq!(
        ordinary.presentation.countdown,
        exact.presentation.countdown
    );
    assert_eq!(
        ordinary.presentation.countdown_last,
        source.presentation.countdown_last
    );
    assert_eq!(
        ordinary_host.unwrap().controls,
        exact_host.unwrap().controls
    );
    assert!(
        bidders
            .iter()
            .zip(exact_bidders)
            .all(|(a, b)| a.bytes == b.bytes)
    );
}

#[test]
fn dispatch_suffix_round_trips_all_orders_and_pending_promotions() {
    let source = mid_bidding(false);
    for flags in 0..8 {
        let mut host = host(false);
        host.announcement_dispatch = Dispatch::from_save_word(flags).unwrap();
        let saved = AuctionContinuation::capture_state(&source, 0, 1, Some(host), 0).unwrap();
        let loaded = AuctionContinuation::decode(&saved.encode()).unwrap();
        assert_eq!(
            loaded.host.unwrap().announcement_dispatch.save_word(),
            flags
        );
    }
}

#[test]
fn legacy_auction_payload_uses_native_show_promotion() {
    for room in [false, true] {
        let source = mid_bidding(room);
        let mode = if room { 2 } else { 1 };
        let saved =
            AuctionContinuation::capture_state(&source, 0, mode, Some(host(room)), 0).unwrap();
        let mut bytes = saved.encode();
        bytes.truncate(bytes.len() - 8); // Original unversioned section14 layout.
        let loaded = AuctionContinuation::decode(&bytes).unwrap();
        let dispatch = loaded.host.unwrap().announcement_dispatch;
        assert_eq!(dispatch, Dispatch::for_native_load(!room));
        assert_eq!(loaded.countdown, source.presentation.countdown);
    }
}

#[test]
fn malformed_dispatch_suffix_is_rejected() {
    let source = mid_bidding(false);
    let saved = AuctionContinuation::capture_state(&source, 0, 1, Some(host(false)), 0).unwrap();
    let bytes = saved.encode();
    let end = bytes.len();
    for missing in 1..8 {
        assert!(AuctionContinuation::decode(&bytes[..end - missing]).is_err());
    }
    let mut bad = bytes.clone();
    put(&mut bad, end - 8, 2);
    assert!(AuctionContinuation::decode(&bad).is_err());
    let mut bad = bytes;
    put(&mut bad, end - 4, 8);
    assert!(AuctionContinuation::decode(&bad).is_err());
}

#[test]
fn tutorial_settled_and_pending_auctions_capture_and_round_trip() {
    // Tutorial 13 settles an auction controller and keeps it dormant past midnight.
    let mut settled = Auction::default();
    settled.controller.reference = 0x7f4758;
    settled.controller.record[0x7c] = 0;
    settled.controller.record[0x7d] = 0;
    settled.controller.active_count = 0;
    put(&mut settled.controller.record, 4, 1);
    let captured = AuctionContinuation::capture_state(&settled, 1, 1, Some(host(false)), 0)
        .expect("settled tutorial auction must save cleanly at midnight");
    let mut dormant_save = Vec::new();
    for (tag, payload) in [
        (0x200u32, vec![0; 20]),
        (0x400, super::super::words([0, 0, 0, 0, 0, 1])),
    ] {
        dormant_save.extend(tag.to_le_bytes());
        dormant_save.extend((payload.len() as u32).to_le_bytes());
        dormant_save.extend(payload);
    }
    dormant_save.extend(u32::MAX.to_le_bytes());
    dormant_save.extend([0; 4]);
    extension::append_version(&mut dormant_save, &[(14, captured.encode())], 2).unwrap();
    let parsed = SaveFile::parse(&dormant_save).unwrap();
    let ext = extension::Extension::parse(&parsed).unwrap().unwrap();
    let decoded = AuctionContinuation::decode(ext.required(14).unwrap()).unwrap();
    decoded.validate_native(&parsed).unwrap();
    let mut restored = Auction::default();
    let mut players = players();
    decoded
        .apply_runtime(
            &mut restored,
            &mut players,
            Some(1),
            AuctionLoadMode::RestartRoom,
        )
        .unwrap();
    assert_eq!(restored.controller.reference, 0x7f4758);
    assert_eq!(restored.controller.record, settled.controller.record);
    assert_eq!(restored.controller.active_count, 0);

    // Pending announcement in a tutorial also captures and validates natively.
    let pending = mid_bidding(false);
    let captured_pending = AuctionContinuation::capture_state(&pending, 1, 1, Some(host(false)), 0)
        .expect("pending tutorial auction announcement must save cleanly at midnight");
    let mut pending_save = Vec::new();
    for (tag, payload) in [
        (0x200u32, vec![0; 20]),
        (0x400, super::super::words([0, 0, 0, 0, 0, 1])),
        (0x8000, pending.controller.record.to_vec()),
    ] {
        pending_save.extend(tag.to_le_bytes());
        pending_save.extend((payload.len() as u32).to_le_bytes());
        pending_save.extend(payload);
    }
    pending_save.extend(u32::MAX.to_le_bytes());
    pending_save.extend([0; 4]);
    extension::append_version(&mut pending_save, &[(14, captured_pending.encode())], 2).unwrap();
    let parsed_pending = SaveFile::parse(&pending_save).unwrap();
    let decoded_pending = AuctionContinuation::decode(&captured_pending.encode()).unwrap();
    decoded_pending.validate_native(&parsed_pending).unwrap();

    // Out-of-range tutorial states stay rejected.
    assert!(AuctionContinuation::capture_state(&settled, 2, 1, Some(host(false)), 0).is_err());
}

#[cfg(feature = "lua4")]
#[test]
#[ignore = "requires supplied v1.4 scripts, archive, models and parameters"]
fn session_load_keeps_native_room_reset_and_checkpoint_can_continue() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            use crate::session::{Inputs, Policy};
            let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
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
            let default = crate::fixtures::path("DEFAULT_SETTINGS");
            let scripts = default.parent().unwrap().parent().unwrap();
            let names = std::array::from_fn(|_| Vec::new());
            let inputs = || Inputs {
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
                era_styles: crate::session::load_era_styles(
                    crate::fixtures::path("PARAMETERS").parent().unwrap(),
                )
                .unwrap(),
                timetable: std::str::from_utf8(&timetable).unwrap(),
                scenario: "SCENARIO1",
                difficulty: 0,
                selected_character: 4,
                profile_name: b"Auction load regression",
                character_names: &names,
            };
            let policy = || Policy {
                seed: 0x1234_5678,
                auxiliary_prior_bytes: [0; 284],
            };
            let mut source = Session::initialize(inputs(), policy()).unwrap();
            source.world.city.auction = mid_bidding(true);
            // This synthetic room bypasses the room-start command, which also
            // sets the logic mode saved in native timing section 0x400.
            source.world.clock.timing[5] = 2;
            let bytes = source
                .save_v2_with_auction_view(&image, [[0; 196]; 2], 2, Some(host(true)), 0)
                .unwrap();
            let save = SaveFile::parse(&bytes).unwrap();
            assert_eq!(save.clock().unwrap().timing[5], 2);
            for mode in [
                AuctionLoadMode::default(),
                AuctionLoadMode::ExactContinuation,
            ] {
                let mut loaded = Session::load_original(inputs(), policy(), &bytes).unwrap();
                let continuation = loaded
                    .restore_v2_extension_with_image(
                        &save,
                        &image,
                        crate::compatibility::Mode::Modern,
                    )
                    .unwrap()
                    .unwrap()
                    .auction
                    .unwrap();
                let native = loaded.world.auction.controller.record;
                assert_eq!(word(&native, 0x6c), 550);
                assert_eq!(word(&native, 0x74), 0);
                assert_eq!(word(&native, 0x78), 0);
                assert_eq!(word(&native, 0x60), u32::MAX);
                assert_eq!(native[18 + 2 * 12], 0);
                // Native Session has rebuilt the controller; Host's room activation
                // is exercised by the synthetic load test without a GPU dependency.
                let widgets = if mode == AuctionLoadMode::RestartRoom {
                    loaded.world.city.auction.controller.record[0x7c] = 1;
                    loaded.world.city.auction.controller.record[0x7d] = 0;
                    let rebuilt = loaded.world.auction.controller.record;
                    let widgets = continuation.apply(&mut loaded).unwrap();
                    assert_eq!(loaded.world.auction.controller.record, rebuilt);
                    widgets
                } else {
                    continuation.apply_with_mode(&mut loaded, mode).unwrap()
                };
                if mode == AuctionLoadMode::RestartRoom {
                    assert!(widgets.is_none());
                } else {
                    assert_eq!(word(&loaded.world.auction.controller.record, 0x6c), 2150);
                    assert_eq!(word(&loaded.world.auction.controller.record, 0x74), 2);
                    assert_eq!(word(&loaded.world.auction.controller.record, 0x64), 1);
                    assert_eq!(loaded.world.auction.controller.record[18 + 2 * 12], 1);
                    assert_eq!(widgets.unwrap().controls.timer.remaining, 123);
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn an_engine_room_save_carries_the_camera_the_room_retained() {
    use crate::save_menu::camera_records::{fresh_city, room_return};
    let city = fresh_city().unwrap()[0];
    let mut source = mid_bidding(true);
    source.controller.record[0x8c..0x150].copy_from_slice(&city);
    let continuation_of = |bytes: &[u8]| {
        let save = SaveFile::parse(bytes).unwrap();
        extension::Extension::parse(&save)
            .unwrap()
            .map(|extension| AuctionContinuation::decode(extension.required(14).unwrap()).unwrap())
    };
    let room = continuation_of(&save_bytes(&source, true, true)).unwrap();
    assert_eq!(room.retained_camera(), Some(city));
    // The load seam: the saved room camera gives way to the retained record.
    let mut room_camera = city;
    room_camera[..4].copy_from_slice(&16u32.to_le_bytes());
    let secondary = [0; 196];
    let mut cameras = [room_camera, secondary];
    assert!(room_return(&mut cameras, room.prior_mode, room.retained_camera()).unwrap());
    assert_eq!(cameras, [city, secondary]);
    // An announcement-phase save and an original-written save retain nothing.
    let announcing = continuation_of(&save_bytes(&mid_bidding(false), false, true)).unwrap();
    assert_eq!(announcing.retained_camera(), None);
    assert!(continuation_of(&save_bytes(&source, true, false)).is_none());
}
