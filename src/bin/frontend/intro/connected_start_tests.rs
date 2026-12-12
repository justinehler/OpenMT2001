use super::*;
use openmt2001::network::{
    Row,
    lobby::{Settings, Slot, Snapshot, worker::View},
};

#[test]
fn per_peer_economy_blanks_reported_byte241_and_cache_but_keeps_shared_fields() {
    let make = |cached_max: u32| {
        let mut record = vec![7; 80]; // Utility and property state.
        record.extend_from_slice(&[0; 9 + 12]); // Pause and frequency words.
        record.extend_from_slice(&100u32.to_le_bytes());
        record.extend_from_slice(&[3; 100]); // Five process timer records.
        record.extend_from_slice(&[5; 8]); // Building selection pair.
        record.extend_from_slice(&[9; 16]); // Construction quote scratch.
        for category in 0..52 {
            record.extend_from_slice(&1u32.to_le_bytes());
            let maximum = if category == 0 { 36 } else { cached_max };
            record.extend_from_slice(&maximum.to_le_bytes());
        }
        record
    };
    // This is the connected five-timer layout: byte 241 is the low byte
    // of category 1's maximum vacant area, not a utility/property balance.
    let (mut host, mut client) = (make(30), make(20));
    assert_eq!((host[241], client[241]), (30, 20));
    assert_eq!(
        host.iter().zip(&client).position(|(a, b)| a != b),
        Some(241)
    );
    per_peer_economy(&mut host, 80).unwrap();
    per_peer_economy(&mut client, 80).unwrap();
    assert_eq!(host, client);
    assert_eq!(&host[..80], &[7; 80]);
    let end = 80 + 9 + 12 + 4 + 100;
    assert_eq!(&host[end..end + 8], &[5; 8]);
    client[0] ^= 1;
    assert_ne!(host, client, "utility state must still be compared");
    client[0] ^= 1;
    client[end] ^= 1;
    assert_ne!(host, client, "building selection must still be compared");
}

#[test]
fn per_peer_economy_rejects_truncated_cache() {
    let mut record = vec![0; 80 + 9 + 12 + 4 + 24 + 52 * 8 - 1];
    assert!(per_peer_economy(&mut record, 80).is_err());
}

fn settings() -> Settings {
    Settings {
        name: b"Shared city".to_vec(),
        level: 300001,
        parameter_bits: 3500f32.to_bits(),
        difficulty: 1,
        map: b"empty.lua".to_vec(),
        map_checksum: 0,
        release: openmt2001::executable::release::Release::V1_4,
    }
}
fn ticket() -> Ticket {
    let mut snapshot = Snapshot::host(settings(), b"Host".to_vec(), 4).unwrap();
    // Gaps, transport peers and compact player slots are independent identities.
    snapshot.rows[2] = Slot {
        player: Row {
            kind: RowKind::Ai,
            token: 6,
            ready: true,
            name: b"Native AI".to_vec(),
        },
        peer: None,
        difficulty: 2,
    };
    snapshot.rows[4] = Slot {
        player: Row {
            kind: RowKind::Human,
            token: 3,
            ready: true,
            name: b"Client".to_vec(),
        },
        peer: Some(4),
        difficulty: 0,
    };
    Ticket {
        view: View {
            snapshot,
            local_peer: 0,
            host: true,
            address: "127.0.0.1:2300".parse().unwrap(),
        },
        seed: 0x12345678,
        expected: None,
    }
}
fn inputs() -> (openmt2001::fixtures::ScratchDirectory, Arc<SceneInputs>) {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
    let mut inputs = super::super::camera_producer_live_tests::inputs(scratch.0.clone());
    let (process, _) = crate::live_host::process_runtime::startup(&inputs.executable, "").unwrap();
    Arc::get_mut(&mut inputs).unwrap().process_runtime = Some(process);
    (scratch, inputs)
}
fn shared_state(
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
) -> Vec<Vec<u8>> {
    super::shared_state(session, image).unwrap()
}
#[test]
#[ignore = "requires original assets; real two-Session connected constructor and frame schedules"]
fn two_sessions_share_gameplay_and_live_rng_with_native_ai_and_distinct_local_humans() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let (_host_inputs_scratch, host_inputs) = inputs();
            let (_client_inputs_scratch, mut client_inputs) = inputs();
            let host_ticket = ticket();
            let host_stage = host_inputs.stage_connected(&host_ticket).unwrap();
            let mut client_ticket = host_ticket.clone();
            client_ticket.view.local_peer = 4;
            client_ticket.view.host = false;
            client_ticket.expected = Some(host_stage.content);
            let client_stage = client_inputs.stage_connected(&client_ticket).unwrap();
            assert_eq!(host_stage.content, client_stage.content);
            assert_eq!(host_stage.peers, [Some(0), None, Some(4)]);
            assert_eq!((host_stage.local_slot, client_stage.local_slot), (0, 2));
            // Execution must use the staged bytes even after the source paths
            // are unavailable. This changes no supplied file on disk.
            let unavailable = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
            let missing_root = unavailable.0.join("source-removed");
            assert!(!missing_root.exists());
            Arc::get_mut(&mut client_inputs).unwrap().maps = missing_root.join("MAPS");
            let mut host = host_inputs
                .construct_connected(&host_ticket, &host_stage, None)
                .unwrap();
            let mut client = client_inputs
                .construct_connected(&client_ticket, &client_stage, None)
                .unwrap();
            assert!(
                !missing_root.exists(),
                "construction must not recreate its source tree"
            );
            for inputs in [&host_inputs, &client_inputs] {
                let process = inputs.process_runtime.as_ref().unwrap();
                assert_eq!(process.last_city_seed().unwrap(), host_ticket.seed);
                assert!(
                    process.reseed_connected_city().is_err(),
                    "constructor must consume the process seed boundary exactly once"
                );
            }
            assert_eq!(host.roster.manager.players.len(), 3);
            assert_eq!(client.roster.manager.players.len(), 3);
            assert_eq!(host.roster.status.ai_count, 1);
            assert_eq!(
                host.roster.status.current_player,
                host.roster.manager.players[0].reference
            );
            assert_eq!(
                client.roster.status.current_player,
                client.roster.manager.players[2].reference
            );
            assert_eq!(host.saved_player_metadata, client.saved_player_metadata);
            let word = |b: &[u8], at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            for (slot, (kind, peer)) in [(0, 0), (1, u32::MAX), (0, 4)].into_iter().enumerate() {
                assert_eq!(word(&host.saved_player_metadata[slot], 4), kind);
                assert_eq!(word(&host.saved_player_metadata[slot], 40), peer);
                assert_eq!(word(&host.roster.manager.players[slot].bytes, 0x154), kind);
            }
            let image = openmt2001::pe::PeImage::parse(&host_inputs.executable).unwrap();
            let board = host_inputs.styled_board(&image).unwrap();
            let file = openmt2001::build_file::BuildFile::parse(&host_inputs.build_file).unwrap();
            let assets = crate::fresh_city::CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            for (tag, (left, right)) in (2..=13).chain([16, 17, 18]).zip(
                shared_state(&mut host, &image)
                    .into_iter()
                    .zip(shared_state(&mut client, &image)),
            ) {
                assert!(
                    left == right,
                    "Shared gameplay tag {tag} differs at {:?}",
                    left.iter().zip(&right).position(|(a, b)| a != b)
                );
            }
            let mut host_frame = crate::live_host::Host::new([100., 120., 100.]);
            let mut client_frame = crate::live_host::Host::new([120., 140., 120.]);
            for frame in [&mut host_frame, &mut client_frame] {
                frame.running = true;
                frame.policy.scheduler.network_enabled = true;
                frame.policy.scheduler.deadline = 25;
            }
            // Same 800 ms in forty short frames vs twenty longer frames.
            for _ in 0..20 {
                host_frame.frame(&mut host, &assets, 40);
            }
            for _ in 0..40 {
                client_frame.frame(&mut client, &assets, 20);
            }
            assert!(host_frame.failure.is_none(), "{:?}", host_frame.failure);
            assert!(client_frame.failure.is_none(), "{:?}", client_frame.failure);
            assert!(host.world.clock.timing[0] > 0);
            assert_eq!(host.world.clock, client.world.clock);
            for (tag, (left, right)) in (2..=13).chain([16, 17, 18]).zip(
                shared_state(&mut host, &image)
                    .into_iter()
                    .zip(shared_state(&mut client, &image)),
            ) {
                assert!(
                    left == right,
                    "Shared gameplay tag {tag} differs at {:?}",
                    left.iter().zip(&right).position(|(a, b)| a != b)
                );
            }
            assert_eq!(host.world.categories, client.world.categories);
            assert_eq!(
                host.world.ledgers.businesses,
                client.world.ledgers.businesses
            );
            assert_eq!(host.random_registry.process, client.random_registry.process);
            assert_eq!(
                (
                    host.random_registry.head,
                    host.random_registry.tail,
                    host.static_rng_tail_next
                ),
                (
                    client.random_registry.head,
                    client.random_registry.tail,
                    client.static_rng_tail_next
                )
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
#[ignore = "requires original assets; live tag-12 serializer and native-style samples"]
fn economy_cache_capture_preserves_live_state_saves_and_native_samples() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let (_inputs_scratch, inputs) = inputs();
            let ticket = ticket();
            let stage = inputs.stage_connected(&ticket).unwrap();
            let mut session = inputs.construct_connected(&ticket, &stage, None).unwrap();
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            let raw_economy = |session: &mut crate::fresh_city::Session<'_>| {
                let cameras = crate::save_menu::cameras(None, fresh_city_camera().0).unwrap();
                let bytes = session.save_v2(&image, cameras, 1).unwrap();
                let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
                openmt2001::save::extension::Extension::parse(&save)
                    .unwrap()
                    .unwrap()
                    .required(12)
                    .unwrap()
                    .to_vec()
            };
            let native_sample = |session: &mut crate::fresh_city::Session<'_>| {
                openmt2001::network::synchronization::sample::capture(
                    0,
                    0,
                    &mut session.world.city,
                    &session.road_traffic,
                    &session.roster.manager.players,
                )
                .unwrap()
            };
            session.world.category_footprints[1][1] = 20;
            let raw_before = raw_economy(&mut session);
            let sample_before = native_sample(&mut session);
            let shared_before = shared_state(&mut session, &image);
            assert_eq!(session.world.category_footprints[1][1], 20);
            assert_eq!(raw_economy(&mut session), raw_before);

            session.world.category_footprints[1][1] = 30;
            let raw_after = raw_economy(&mut session);
            let mut input = openmt2001::session_save::Input::new(&raw_after[80..]);
            openmt2001::session_save::skip_saved_dispatch(&mut input).unwrap();
            let maximum = 80 + input.position() + 24 + 8 + 4;
            assert_eq!((raw_before[maximum], raw_after[maximum]), (20, 30));
            assert_eq!(
                raw_before.iter().zip(&raw_after).position(|(a, b)| a != b),
                Some(maximum)
            );
            assert_eq!(shared_state(&mut session, &image), shared_before);
            assert_eq!(native_sample(&mut session), sample_before);
            assert_eq!(session.world.category_footprints[1][1], 30);
            assert_eq!(raw_economy(&mut session), raw_after);

            session.hooks.utilities.totals[0] += 1.;
            assert_ne!(shared_state(&mut session, &image), shared_before);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original connected content validation"]
fn rejects_missing_map_bad_parameters_version_and_compact_registration_mismatch() {
    let (_inputs_scratch, inputs) = inputs();
    let original = ticket();
    let stage = inputs.stage_connected(&original).unwrap();
    let mut bad = original.clone();
    bad.view.snapshot.settings.map = b"does-not-exist.lua".to_vec();
    assert!(
        inputs
            .stage_connected(&bad)
            .err()
            .unwrap()
            .contains("map content")
    );
    let mut bad = original.clone();
    bad.view.snapshot.settings.parameter_bits = f32::NAN.to_bits();
    assert!(inputs.stage_connected(&bad).is_err());
    let mut bad = original.clone();
    bad.view.snapshot.settings.parameter_bits = 3500.5f32.to_bits();
    assert!(
        inputs
            .stage_connected(&bad)
            .err()
            .unwrap()
            .contains("parameter bits")
    );
    let mut bad = original.clone();
    bad.view.snapshot.settings.level = 200003;
    assert!(inputs.stage_connected(&bad).is_err());
    let mut bad = original.clone();
    bad.expected = Some(Content {
        fingerprint: [42; 32],
        ..stage.content
    });
    assert!(
        inputs
            .stage_connected(&bad)
            .err()
            .unwrap()
            .contains("digest mismatch")
    );
    let mut bad = original.clone();
    bad.expected = Some(stage.content);
    bad.view.snapshot.rows[4].player.name = b"Different admitted name".to_vec();
    assert!(
        inputs
            .stage_connected(&bad)
            .err()
            .unwrap()
            .contains("digest mismatch")
    );
    let mut bad = original;
    bad.view.snapshot.rows[4].peer = Some(0);
    assert!(inputs.stage_connected(&bad).is_err());
}

#[test]
fn connected_roster_does_not_weaken_offline_skirmish_validation() {
    use openmt2001::skirmish::roster::{Kind, Participant};
    let launch = crate::fresh_city::SkirmishLaunch {
        level_id: 300001,
        directory: "net1".into(),
        map: "empty.lua".into(),
        objective_kind: 6,
        target: 3500.,
        difficulty: 1,
        participants: [4, 3]
            .map(|token| Participant {
                kind: Kind::Human,
                token: Some(token),
                name: b"Human".to_vec(),
                ready: true,
                difficulty: 0,
            })
            .to_vec(),
    };
    assert!(launch.validate_roster(true).is_ok());
    assert!(launch.validate_roster(false).is_err());
}
/// Construct the staged host and client cities of `ticket()` and hand them,
/// with the host's command assets, to `body`.
fn with_connected_pair(
    body: impl for<'s> FnOnce(
        &mut crate::fresh_city::Session<'s>,
        &mut crate::fresh_city::Session<'s>,
        &crate::fresh_city::CommandAssets<'_, '_>,
        &openmt2001::pe::PeImage<'_>,
    ),
) {
    let (_host_inputs_scratch, host_inputs) = inputs();
    let (_client_inputs_scratch, client_inputs) = inputs();
    let host_ticket = ticket();
    let host_stage = host_inputs.stage_connected(&host_ticket).unwrap();
    let mut client_ticket = host_ticket.clone();
    client_ticket.view.local_peer = 4;
    client_ticket.view.host = false;
    client_ticket.expected = Some(host_stage.content);
    let client_stage = client_inputs.stage_connected(&client_ticket).unwrap();
    let mut host = host_inputs
        .construct_connected(&host_ticket, &host_stage, None)
        .unwrap();
    let mut client = client_inputs
        .construct_connected(&client_ticket, &client_stage, None)
        .unwrap();
    let image = openmt2001::pe::PeImage::parse(&host_inputs.executable).unwrap();
    let board = host_inputs.styled_board(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&host_inputs.build_file).unwrap();
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    body(&mut host, &mut client, &assets, &image);
}
#[test]
#[ignore = "requires original assets; real two-Session connected frames under an open Options menu"]
fn open_options_keeps_both_connected_cities_ticking_and_never_saves() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_connected_pair(|host, client, assets, image| {
                let scratch = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
                let saves = scratch.0.clone();
                std::fs::create_dir_all(saves.join("saves")).unwrap();
                let mut host_frame = crate::live_host::Host::new([100., 120., 100.]);
                let mut client_frame = crate::live_host::Host::new([120., 140., 120.]);
                for frame in [&mut host_frame, &mut client_frame] {
                    frame.running = true;
                    frame.policy.scheduler.network_enabled = true;
                    // No worker grants tick-ceiling windows here, so both
                    // peers start inside one wide window.
                    frame.policy.scheduler.deadline = 100_000;
                    frame.autosave_profile_root = Some(saves.clone());
                }
                for _ in 0..10 {
                    host_frame.frame(host, assets, 40);
                    client_frame.frame(client, assets, 40);
                }
                let opened_at = host.world.clock.timing[0];
                assert!(opened_at > 0);
                // Both peers open Options through the same Host operation the
                // menu's acknowledgement waits on.
                for (frame, session) in [
                    (&mut host_frame, &mut *host),
                    (&mut client_frame, &mut *client),
                ] {
                    frame
                        .options(&mut session.world.pause, &mut session.hooks.timers, true)
                        .unwrap();
                    assert!(frame.running);
                    assert_eq!(session.world.pause.bytes[0], 0);
                    assert!(frame.status(session).network_enabled);
                }
                // Fast speed stays refused while the menu is up.
                for frame in [&mut host_frame, &mut client_frame] {
                    frame.toggle_speed();
                    frame.set_fast(true);
                    assert_eq!(frame.policy.scheduler.iterations, 1);
                }
                // Both cities keep ticking in step under the open menu.
                for _ in 0..10 {
                    host_frame.frame(host, assets, 40);
                    client_frame.frame(client, assets, 40);
                }
                assert!(host.world.clock.timing[0] > opened_at);
                assert_eq!(host.world.clock, client.world.clock);
                for (tag, (left, right)) in (2..=13).chain([16, 17, 18]).zip(
                    shared_state(host, image)
                        .into_iter()
                        .zip(shared_state(client, image)),
                ) {
                    assert!(left == right, "Shared gameplay tag {tag} differs");
                }
                // Run both cities across a midnight with the menu open.
                for session in [&mut *host, &mut *client] {
                    let clock = &mut session.world.clock;
                    clock.calendar[0] = 23;
                    clock.calendar[3] = 23 + (clock.calendar[1] + clock.calendar[2] * 10) * 24;
                    // AdvanceHour follows the normal-tick word (timing 1).
                    clock.timing[1] = 620;
                    clock.timing[2] = 620;
                    clock.timing[3] = 14995;
                }
                let day = host.world.clock.calendar[4];
                for _ in 0..40 {
                    host_frame.frame(host, assets, 40);
                    client_frame.frame(client, assets, 40);
                }
                for frame in [&host_frame, &client_frame] {
                    assert!(frame.failure.is_none(), "{:?}", frame.failure);
                    assert!(frame.autosave_status.is_none());
                }
                assert_eq!(host.world.clock, client.world.clock);
                assert_ne!(host.world.clock.calendar[4], day, "no midnight passed");
                assert_eq!(std::fs::read_dir(saves.join("saves")).unwrap().count(), 0);
                // A manual save reaching the write is refused on both peers,
                // with Options open or closed.
                for (frame, session) in [
                    (&mut host_frame, &mut *host),
                    (&mut client_frame, &mut *client),
                ] {
                    assert!(
                        !frame.options_save_allowed(&session.world.pause, &session.hooks.timers)
                    );
                    assert!(frame.save_view(session).is_err());
                    frame
                        .options(&mut session.world.pause, &mut session.hooks.timers, false)
                        .unwrap();
                    assert!(frame.running);
                    assert!(frame.save_view(session).is_err());
                    assert_eq!(session.world.pause.bytes[0], 0);
                }
            });
        })
        .unwrap()
        .join()
        .unwrap();
}
/// Two peers' tag-2 rosters that differ only in what the original keeps per
/// peer (inbox words, held card, auxiliary descriptors) normalize to the same
/// bytes; any other player byte still differs.
#[test]
fn per_peer_player_state_is_blanked_and_shared_state_is_kept() {
    let roster = |held: u8, inbox: u8, auxiliaries: u32, cash: u8| {
        let mut record = 1u32.to_le_bytes().to_vec();
        record.extend_from_slice(&[0; 44]);
        let mut player = vec![0u8; 0x238];
        player[0x1b8] = held;
        player[0x214] = inbox;
        player[0x10] = cash;
        record.extend_from_slice(&7u32.to_le_bytes());
        record.extend_from_slice(&(player.len() as u32).to_le_bytes());
        record.extend_from_slice(&player);
        record.extend_from_slice(&auxiliaries.to_le_bytes());
        for index in 0..auxiliaries {
            record.extend_from_slice(&(0x2000_5000 + index).to_le_bytes());
            record.extend_from_slice(&[0x33; 48]);
        }
        record
    };
    let mut host = roster(0, 0, 1, 5);
    let mut client = roster(0x21, 2, 3, 5);
    per_peer_players(&mut host).unwrap();
    per_peer_players(&mut client).unwrap();
    assert_eq!(host, client);
    let mut other = roster(0, 0, 1, 6);
    per_peer_players(&mut other).unwrap();
    assert_ne!(host, other);
    let mut truncated = roster(0, 0, 1, 5);
    truncated.pop();
    assert!(per_peer_players(&mut truncated).is_err());
}

/// An authority-only offer writes the AI's command context, not a human's
/// +0x46c. Reproduce both #699 offsets with native-sized human/AI records.
#[test]
fn per_peer_ai_offer_context_is_blanked_and_accounts_are_kept() {
    use openmt2001::{ai_messages::offers::execution, player_manager::Player};

    fn put(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn roster(players: &[Player]) -> Vec<u8> {
        let mut record = (players.len() as u32).to_le_bytes().to_vec();
        record.extend_from_slice(&[0; 40]); // Manager bytes.
        record.extend_from_slice(&players[0].reference.to_le_bytes());
        for player in players {
            record.extend_from_slice(&player.reference.to_le_bytes());
            record.extend_from_slice(&(player.bytes.len() as u32).to_le_bytes());
            record.extend_from_slice(&player.bytes);
            record.extend_from_slice(&0u32.to_le_bytes()); // No auxiliaries.
        }
        record
    }

    for (ai_count, identity, offset) in [(1, 1, 1188), (2, 2, 8960)] {
        let mut players: Vec<_> = (0..2 + ai_count)
            .map(|slot| {
                let mut bytes = vec![0; if slot < 2 { 0x224 } else { 0x1e50 }];
                put(&mut bytes, 4, 1000f32.to_bits());
                put(&mut bytes, 12, u32::MAX);
                bytes[0x10] = 1;
                put(&mut bytes, 0x154, u32::from(slot >= 2));
                bytes[0x1bc] = slot as u8;
                Player {
                    reference: 0x1000_0000 + slot as u32 * 0x2000,
                    bytes,
                    auxiliaries: vec![],
                }
            })
            .collect();
        let slot = players.len() - 1;
        let player = &mut players[slot];
        put(&mut player.bytes, 0x248, identity);
        put(&mut player.bytes, 0x248 + 8, 1); // Ready offer.
        put(&mut player.bytes, 0x248 + 0x10, 1); // Buy property.
        put(&mut player.bytes, 0x248 + 0x60, 25f32.to_bits());
        let mut client = roster(&players);
        let player = &mut players[slot];
        let offer = player.reference + 0x248;
        let mut world = execution::World {
            category_owners: vec![0],
            buildings: &[],
            auction: None,
            colors: None,
            event_gate: false,
        };
        let mut submitted = 0;
        execution::execute(player, offer, &mut world, |call, player, _| {
            let execution::Call::Producer { address, .. } = call else {
                panic!("unexpected offer callback: {call:?}");
            };
            assert_eq!(address, 0x48a640);
            assert_eq!(player.bytes[12..16], identity.to_le_bytes());
            submitted += 1;
            Ok(execution::Reply::default())
        })
        .unwrap();
        assert_eq!(submitted, 1);
        let mut host = roster(&players);
        assert_eq!(
            host.iter().zip(&client).position(|(a, b)| a != b),
            Some(offset)
        );
        assert_eq!(&host[offset..offset + 4], &identity.to_le_bytes());
        assert_eq!(&client[offset..offset + 4], &u32::MAX.to_le_bytes());
        assert_eq!(&host[offset + 4..offset + 8], &1u32.to_le_bytes());
        per_peer_players(&mut host).unwrap();
        per_peer_players(&mut client).unwrap();
        assert_eq!(host, client);

        // Keep shared account/active bytes and human context visible.
        for (slot, at) in [(slot, 4), (slot, 0x10), (0, 12)] {
            players[slot].bytes[at] ^= 1;
            let mut changed = roster(&players);
            per_peer_players(&mut changed).unwrap();
            assert_ne!(changed, client, "player {slot}, field {at:#x}");
            players[slot].bytes[at] ^= 1;
        }
    }
}

/// A host and a client brought up through the real lobby over loopback and
/// linked as a connected start links them: host slot 0, client slot 1.
fn with_linked_pair(body: impl for<'s> FnOnce(&mut LinkedPair<'s, '_>)) {
    with_linked_peers(|[host, client], assets, image| {
        let mut frames = [
            crate::live_host::Host::new([100., 120., 100.]),
            crate::live_host::Host::new([120., 140., 120.]),
        ];
        for frame in &mut frames {
            frame.running = true;
            frame.policy.scheduler.network_enabled = true;
            frame.policy.scheduler.deadline = 25;
        }
        body(&mut LinkedPair {
            sessions: [host, client],
            frames,
            assets,
            image,
        });
    });
}

/// A host and `PEERS - 1` clients, each on its own transport owner as
/// separate processes would be, brought up through the real lobby over
/// loopback and linked as a connected start links them. Peer `n` is compact
/// player slot `n`; the host is peer 0.
fn with_linked_peers<const PEERS: usize>(
    body: impl for<'s> FnOnce(
        [crate::fresh_city::Session<'s>; PEERS],
        &crate::fresh_city::CommandAssets<'_, '_>,
        &openmt2001::pe::PeImage<'_>,
    ),
) {
    with_linked_peers_after_lobby(|_| {}, body);
}

fn with_linked_peers_after_lobby<const PEERS: usize>(
    before_start: impl FnOnce(&[Handle]),
    body: impl for<'s> FnOnce(
        [crate::fresh_city::Session<'s>; PEERS],
        &crate::fresh_city::CommandAssets<'_, '_>,
        &openmt2001::pe::PeImage<'_>,
    ),
) {
    let owned_inputs: [_; PEERS] = std::array::from_fn(|_| inputs());
    let inputs: [_; PEERS] = owned_inputs.each_ref().map(|(_, input)| Arc::clone(input));
    let sessions = linked_sessions(
        &inputs,
        transport_owners(),
        std::array::from_fn(|_| None),
        before_start,
    );
    let image = openmt2001::pe::PeImage::parse(&inputs[0].executable).unwrap();
    let board = inputs[0].styled_board(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&inputs[0].build_file).unwrap();
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    body(sessions, &assets, &image);
}

fn transport_owners<const PEERS: usize>() -> [&'static network::Owner; PEERS] {
    std::array::from_fn(|_| network::Owner::isolated_for_test().unwrap())
}

/// Retain each process's inputs and dispatch custody across city lifetimes.
fn linked_sessions<'s, const PEERS: usize>(
    inputs: &'s [Arc<SceneInputs>; PEERS],
    owners: [&'static network::Owner; PEERS],
    seeds: [Option<crate::process_dispatch::Seed>; PEERS],
    before_start: impl FnOnce(&[Handle]),
) -> [crate::fresh_city::Session<'s>; PEERS] {
    use openmt2001::network::lobby::{
        Action,
        worker::{Open, Update},
    };
    fn wait(worker: &Handle, mut accept: impl FnMut(&Update) -> bool) -> Update {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            while let Some(update) = worker.poll() {
                if let Update::Failed(error) = &update {
                    panic!("{error}");
                }
                if accept(&update) {
                    return update;
                }
            }
            assert!(std::time::Instant::now() < until, "lobby update never came");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let names: [Vec<u8>; 10] = std::array::from_fn(|i| format!("Character {i}").into_bytes());
    let host_worker = Handle::open_on_owner(
        owners[0],
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: Snapshot::host(settings(), b"Host".to_vec(), 4).unwrap(),
            token_names: names,
        },
    )
    .unwrap();
    let Update::Lobby(initial) = wait(&host_worker, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let mut workers = vec![host_worker];
    for (client, &owner) in owners.iter().enumerate().take(PEERS).skip(1) {
        let probe = Handle::open_on_owner(owner, Open::Probe(initial.address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            unreachable!()
        };
        drop(probe);
        let worker = Handle::open_on_owner(
            owner,
            Open::Join {
                selection,
                name: if client == 1 {
                    b"Client".to_vec()
                } else {
                    format!("Client {client}").into_bytes()
                },
                token: 4 - client as i8,
                release: openmt2001::executable::release::Release::V1_4,
            },
        )
        .unwrap();
        wait(&worker, |u| matches!(u, Update::Lobby(_)));
        worker.action(Action::Ready).unwrap();
        workers.push(worker);
    }
    wait(&workers[0], |u| {
        matches!(u, Update::Lobby(v)
            if v.snapshot.capacity().0 == PEERS && v.snapshot.start_enabled())
    });
    before_start(&workers);
    workers[0].action(Action::Start).unwrap();
    let staged: Vec<_> = workers
        .iter()
        .zip(inputs)
        .map(|(worker, inputs)| {
            let Update::Prepare(ticket) = wait(worker, |u| matches!(u, Update::Prepare(_))) else {
                unreachable!()
            };
            let stage = inputs.stage_connected(&ticket).unwrap();
            worker.prepared(Ok(stage.content)).unwrap();
            (ticket, stage)
        })
        .collect();
    for worker in &workers {
        wait(worker, |u| matches!(u, Update::Validated));
    }
    let mut peers = workers.into_iter().zip(staged).zip(inputs).zip(seeds);
    let sessions: [_; PEERS] = std::array::from_fn(|_| {
        let (((worker, (ticket, stage)), inputs), seed) = peers.next().unwrap();
        inputs
            .connect_joined(
                Prepared::Fresh {
                    ticket: Box::new(ticket),
                    worker,
                    stage: Box::new(stage),
                },
                seed,
            )
            .unwrap()
    });
    sessions
}

#[test]
#[ignore = "requires original assets; lobby chat through real connected Start and Sessions"]
fn connected_start_clears_lobby_chat_and_city_delivery_echo_survives_repaint() {
    fn wait_lines(worker: &Handle, expected: &[&[u8]]) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            worker.validate().unwrap();
            let view = worker.chat_view().unwrap();
            if view.lines.len() == expected.len() {
                assert_eq!(
                    view.lines
                        .iter()
                        .map(|l| l.text.as_slice())
                        .collect::<Vec<_>>(),
                    expected
                );
                return;
            }
            assert!(
                std::time::Instant::now() < until,
                "chat delivery timed out: {view:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_peers_after_lobby(
                |workers| {
                    assert!(workers[0].submit_chat(b"lobby".to_vec(), None).unwrap());
                    for worker in workers {
                        wait_lines(worker, &[b"Host: lobby"]);
                    }
                    assert!(workers[1].submit_chat(b"ready".to_vec(), None).unwrap());
                    for worker in workers {
                        wait_lines(worker, &[b"Host: lobby", b"Client: ready"]);
                    }
                },
                |sessions: [crate::fresh_city::Session<'_>; 2], _, _| {
                    let mut frames = std::array::from_fn::<_, 2, _>(|_| {
                        crate::live_host::Host::new([100., 120., 100.])
                    });
                    for (session, frame) in sessions.iter().zip(&mut frames) {
                        let connection = session.connected.as_ref().unwrap();
                        connection
                            .worker
                            .validate_binding(connection.binding)
                            .unwrap();
                        assert!(frame.status(session).chat.unwrap().lines.is_empty());
                    }
                    let mut recipients = network::chat::Recipients::default();
                    recipients.all();
                    assert!(
                        sessions[1]
                            .connected
                            .as_ref()
                            .unwrap()
                            .worker
                            .submit_chat(b"city".to_vec(), Some(recipients))
                            .unwrap()
                    );
                    for (session, frame) in sessions.iter().zip(&mut frames) {
                        wait_lines(
                            &session.connected.as_ref().unwrap().worker,
                            &[b"Client: city"],
                        );
                        for _ in 0..3 {
                            let chat = frame.status(session).chat.unwrap();
                            assert_eq!(chat.lines.len(), 1);
                            assert_eq!(chat.lines[0].text, b"Client: city");
                        }
                    }
                },
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original assets; two connected Sessions over the real loopback lobby"]
fn pending_demolition_mark_is_compared_except_on_the_requesting_owner() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_pair(|pair| {
                const BUILDING: usize = 5;
                const MARK: usize = 0x3c;
                // The client (player 1, owner byte 2) owns a standing business.
                for s in &mut pair.sessions {
                    let city = &mut s.world.city;
                    city.ledgers.businesses[0][0xa] = 2;
                    city.ledgers.businesses[0][0x21c] = 1;
                    let row = &mut city.buildings[BUILDING];
                    row[0x14..0x18].copy_from_slice(&4u32.to_le_bytes());
                    row[0x1c..0x20].copy_from_slice(&0u32.to_le_bytes());
                }
                let image = pair.image;
                let buildings = |s: &mut crate::fresh_city::Session<'_>| {
                    shared_state(s, image).remove(2) // Tag 4.
                };
                let [host, client] = &mut pair.sessions;
                assert!(buildings(host) == buildings(client), "before");

                // The panel marks the building on the requesting peer only.
                client.world.city.buildings[BUILDING][MARK] = 1;
                assert!(buildings(host) == buildings(client), "requester");
                assert_eq!(client.world.city.buildings[BUILDING][MARK], 1);

                // A mark on a peer that cannot have requested it is compared.
                client.world.city.buildings[BUILDING][MARK] = 0;
                host.world.city.buildings[BUILDING][MARK] = 1;
                assert!(buildings(host) != buildings(client), "other peer");
                host.world.city.buildings[BUILDING][MARK] = 0;

                // The command's apply clears the mark as the building leaves
                // standing status, so a mark surviving it is compared.
                for s in [&mut *host, &mut *client] {
                    s.world.city.buildings[BUILDING][0x14..0x18].fill(0);
                }
                client.world.city.buildings[BUILDING][MARK] = 1;
                assert!(buildings(host) != buildings(client), "after apply");
            });
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Record 12 without its activity timer list. Those timers accumulate each
/// peer's own frame time, and `LinkedPair::align` runs one peer's frames alone.
/// The list follows the utility and property words (80 bytes), the pause
/// bytes, and three frequency words, as a length-prefixed blob.
fn without_activity_timers(record: &[u8], pause: usize) -> Vec<u8> {
    let at = 80 + pause + 12;
    let len = u32::from_le_bytes(record[at..at + 4].try_into().unwrap()) as usize;
    [&record[..at], &record[at + 4 + len..]].concat()
}

/// Run `body` with each player's last consumed inbox message hidden: the
/// message reference at +0x20c and the +0x210 scratch record it was copied to
/// (0x48bc70). A peer consumes only its own human's messages (0x450a30), so
/// this is local state.
fn without_local_inbox<T>(
    session: &mut crate::fresh_city::Session<'_>,
    body: impl FnOnce(&mut crate::fresh_city::Session<'_>) -> T,
) -> T {
    let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let saved: Vec<_> = session
        .roster
        .manager
        .players
        .iter_mut()
        .map(|player| {
            let pending: [u8; 4] = player.bytes[0x20c..0x210].try_into().unwrap();
            player.bytes[0x20c..0x210].fill(0);
            let scratch = word(&player.bytes, 0x210);
            let record = player
                .auxiliaries
                .iter_mut()
                .find(|a| a.reference == scratch)
                .map(|a| std::mem::replace(&mut a.bytes, [0; 0x30]));
            (pending, scratch, record)
        })
        .collect();
    let result = body(session);
    for (player, (pending, scratch, record)) in session.roster.manager.players.iter_mut().zip(saved)
    {
        player.bytes[0x20c..0x210].copy_from_slice(&pending);
        if let Some(record) = record
            && let Some(a) = player
                .auxiliaries
                .iter_mut()
                .find(|a| a.reference == scratch)
        {
            a.bytes = record;
        }
    }
    result
}

/// Peer 0 is the host, peer 1 the client; each human is its peer's slot.
struct LinkedPair<'s, 'a> {
    sessions: [crate::fresh_city::Session<'s>; 2],
    frames: [crate::live_host::Host; 2],
    assets: &'a crate::fresh_city::CommandAssets<'a, 'a>,
    image: &'a openmt2001::pe::PeImage<'a>,
}
impl LinkedPair<'_, '_> {
    /// One frame on each peer. Returns the dialogs each peer raised.
    fn step(&mut self) -> [Vec<(u32, u32)>; 2] {
        for peer in 0..2 {
            self.frames[peer].frame(&mut self.sessions[peer], self.assets, 40);
            assert!(
                self.frames[peer].failure.is_none(),
                "peer {peer}: {:?}",
                self.frames[peer].failure
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        std::array::from_fn(|peer| {
            self.frames[peer]
                .take_prompts(&self.sessions[peer])
                .into_iter()
                .filter_map(|p| p.dialog)
                .map(|d| (d.callback, d.context))
                .collect()
        })
    }
    fn reply(&mut self, peer: usize, callback: u32, context: u32, button: u32) {
        let (frame, session) = (&mut self.frames[peer], &mut self.sessions[peer]);
        frame
            .human_dialog_reply(
                session,
                self.assets,
                openmt2001::human_dialog::Reply {
                    callback,
                    context,
                    button,
                },
            )
            .unwrap();
    }
    fn auctions(&self) -> [u32; 2] {
        self.sessions
            .each_ref()
            .map(|s| s.world.auction.controller.active_count)
    }
    /// Run only the peer that is behind until both reach the same tick. The
    /// host may run ahead of the client inside its granted window.
    fn align(&mut self, label: &str) {
        let mut frames = 0;
        loop {
            let ticks = self.sessions.each_ref().map(|s| s.world.clock.timing[0]);
            if ticks[0] == ticks[1] {
                return;
            }
            let behind = usize::from(ticks[1] < ticks[0]);
            self.frames[behind].frame(&mut self.sessions[behind], self.assets, 40);
            assert!(
                self.frames[behind].failure.is_none(),
                "peer {behind}: {:?}",
                self.frames[behind].failure
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
            frames += 1;
            assert!(
                frames < 2000,
                "{label}: peers never met at one tick {ticks:?}"
            );
        }
    }
    /// Compare the shared gameplay save sections of both peers at one tick and
    /// print the sample.
    fn sample(&mut self, label: &str) {
        self.align(label);
        let auctions = self.auctions();
        let [host, client] = &mut self.sessions;
        // The save writer refuses an auction whose bidding scene this
        // frame-only harness never builds, so while one is open the sample
        // compares the world it changes directly.
        let saved = auctions == [0, 0];
        if saved {
            let pause = host.world.pause.bytes.len();
            for (tag, (mut left, mut right)) in (2..=13).chain([16, 17, 18]).zip(
                without_local_inbox(host, |s| shared_state(s, self.image))
                    .into_iter()
                    .zip(without_local_inbox(client, |s| shared_state(s, self.image))),
            ) {
                if tag == 12 {
                    left = without_activity_timers(&left, pause);
                    right = without_activity_timers(&right, pause);
                }
                assert!(left == right, "{label}: shared gameplay tag {tag} differs");
            }
        }
        assert_eq!(host.world.clock, client.world.clock, "{label}");
        assert_eq!(host.world.categories, client.world.categories, "{label}");
        assert_eq!(
            host.world.auction.controller.record[..0x8c],
            client.world.auction.controller.record[..0x8c],
            "{label}: auction state differs"
        );
        println!(
            "{label}: tick {} on both peers, auctions {auctions:?}, {} identical",
            host.world.clock.timing[0],
            if saved {
                "shared gameplay sections"
            } else {
                "clock, categories and auction state"
            },
        );
    }
    /// The proposer's human offers, through the property panel, for the
    /// cheapest available property, which the other human owns. The owner's
    /// peer raises the offer modal (0x48bc70) and answers with `button`.
    fn offer(&mut self, proposer: usize, button: u32) -> Option<u32> {
        let owner = 1 - proposer;
        let image = self.image;
        let categories = &self.sessions[0].world.categories;
        let category = (0..52u32)
            .filter(|&c| {
                let row = &categories[c as usize];
                row[0x74] != 0 && row[0x6c] == 0 && row[5] == 0
            })
            .min_by_key(|&c| {
                openmt2001::ai_messages::offers::execution::category_value(
                    &categories[c as usize],
                    image,
                )
                .unwrap()
                .to_f64() as i64
            })
            .expect("an available property");
        for s in &mut self.sessions {
            s.world.categories[category as usize][5] = owner as u8 + 1;
        }
        self.sample("before the offer");
        let side = &mut self.sessions[proposer];
        let panel = side
            .inspect_property_offer(category, None, self.assets)
            .unwrap()
            .panel;
        if panel.visible == 0 {
            // A request or auction pending on any block closes the offer
            // controls of every block (#1490).
            let submitted = side
                .submit_property_offer(category, panel.minimum, self.assets, |_| Ok(()))
                .unwrap();
            assert!(!submitted.submitted, "a closed panel sent an offer");
            return None;
        }
        let submitted = side
            .submit_property_offer(category, panel.minimum, self.assets, |_| Ok(()))
            .unwrap();
        assert!(submitted.submitted, "offer for {category} not submitted");
        let mut frames = 0;
        while !self.step()[owner].contains(&(0x48b350, 0x23)) {
            frames += 1;
            assert!(
                frames < 2000,
                "offer for {category} never reached the owner"
            );
        }
        self.reply(owner, 0x48b350, 0x23, button);
        Some(category)
    }
}

#[test]
#[ignore = "requires original assets; two connected Sessions over the real loopback lobby"]
fn human_to_human_offers_accepted_and_rejected_match_on_both_peers() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_pair(|pair| {
                let word = |b: &[u8], at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
                let mut started = 0;
                while pair.sessions.iter().any(|s| s.world.clock.timing[0] < 50) {
                    pair.step();
                    started += 1;
                    assert!(started < 2000, "connected start never ran");
                }
                for (proposer, accept) in [(0, false), (1, false), (1, true), (0, true)] {
                    let label = format!(
                        "{} offer {}",
                        ["host->client", "client->host"][proposer],
                        if accept { "accepted" } else { "rejected" }
                    );
                    // While a lease request or auction is pending no block shows
                    // its Lease button (#1490): the panel offers nothing and
                    // nothing is sent. The harness cannot play an auction out
                    // (it builds no bidding scene), so this is the last offer.
                    let busy = pair.auctions()[0] != 0;
                    let Some(category) = pair.offer(proposer, u32::from(!accept)) else {
                        assert!(busy, "{label}: no offer was possible");
                        for _ in 0..40 {
                            pair.step();
                        }
                        assert_eq!(pair.auctions(), [1, 1], "{label}");
                        pair.sample(&label);
                        continue;
                    };
                    // A refusal is a kind-38 notice for the proposer only: one
                    // OK button and no callback (0x48bc70).
                    let notice = !accept;
                    let mut frames = 0;
                    loop {
                        let dialogs = pair.step();
                        if notice && dialogs[proposer].contains(&(0, 0)) {
                            pair.reply(proposer, 0, 0, 0);
                            break;
                        }
                        if !notice && pair.auctions() == [1, 1] {
                            break;
                        }
                        frames += 1;
                        assert!(frames < 2000, "{label}: answer never arrived");
                    }
                    // Let any scheduled command land on both peers.
                    for _ in 0..40 {
                        pair.step();
                    }
                    for s in &pair.sessions {
                        for player in &s.roster.manager.players {
                            assert_eq!(word(&player.bytes, 0x214), 0, "{label}: inbox left over");
                        }
                    }
                    assert_eq!(pair.auctions(), [u32::from(accept); 2], "{label}");
                    if accept {
                        let record = &pair.sessions[0].world.auction.controller.record;
                        assert_eq!(word(record, 4), category);
                        assert_eq!(word(record, 0x54), proposer as u32);
                    }
                    pair.sample(&label);
                }
            });
        })
        .unwrap()
        .join()
        .unwrap();
}

/// 0x41ffef -> 0x4050d0 in a connected game: each human activates building
/// rights for a property it owns through the live frame. The kind-25 request
/// goes to the authority, which schedules it at Total+25 (0x451720); both
/// Sessions' drains grant owner-only rights at that tick (0x450a30 case 25).
/// A human cannot activate them for the other human's property.
#[test]
#[ignore = "requires original assets; two connected Sessions over the real loopback lobby"]
fn building_rights_activated_by_either_peer_match_on_both_peers() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_pair(|pair| {
                let word = |b: &[u8], at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
                let mut started = 0;
                while pair.sessions.iter().any(|s| s.world.clock.timing[0] < 50) {
                    pair.step();
                    started += 1;
                    assert!(started < 2000, "connected start never ran");
                }
                // Two ownable properties without building rights.
                let categories = &pair.sessions[0].world.categories;
                let free: Vec<u32> = (0..52u32)
                    .filter(|&c| {
                        let row = &categories[c as usize];
                        row[0x74] != 0 && word(row, 0x78) == 0 && row[0x6d] == 0
                    })
                    .take(2)
                    .collect();
                let [first, second] = free[..] else {
                    panic!("ownable properties without rights: {free:?}");
                };
                for (landlord, category) in [(1, first), (0, second)] {
                    let label = format!("{} rights for {category}", ["host", "client"][landlord]);
                    for s in &mut pair.sessions {
                        s.world.categories[category as usize][5] = landlord as u8 + 1;
                    }
                    pair.sample(&format!("before {label}"));
                    // The other human sees no activation button and changes nothing.
                    let other = 1 - landlord;
                    let refused = pair.frames[other]
                        .property_rights(&mut pair.sessions[other], pair.assets, category, 0, true)
                        .unwrap();
                    assert!(!refused.activate_visible, "{label}: {refused:?}");
                    let (frame, session) =
                        (&mut pair.frames[landlord], &mut pair.sessions[landlord]);
                    let offered = frame
                        .property_rights(session, pair.assets, category, 0, false)
                        .unwrap();
                    assert!(offered.activate_visible, "{label}: {offered:?}");
                    let requested = session.world.clock.timing[0];
                    frame
                        .property_rights(session, pair.assets, category, 0, true)
                        .unwrap();
                    assert_eq!(session.world.categories[category as usize][0x6d], 1);
                    let mut granted = [None; 2];
                    let mut frames = 0;
                    while granted.iter().any(Option::is_none) {
                        pair.step();
                        for (peer, s) in pair.sessions.iter().enumerate() {
                            if granted[peer].is_none()
                                && word(&s.world.categories[category as usize], 0x78) == 1
                            {
                                granted[peer] = Some(s.world.clock.timing[0]);
                            }
                        }
                        frames += 1;
                        assert!(frames < 2000, "{label}: rights never granted {granted:?}");
                    }
                    println!("{label}: requested at {requested}, granted by {granted:?}");
                    for s in &pair.sessions {
                        let row = &s.world.categories[category as usize];
                        assert_eq!((word(row, 0x78), row[0x6d], word(row, 0x80)), (1, 0, 24));
                    }
                    pair.sample(&label);
                }
            });
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Frame every peer by the same 40 ms until `done` holds; any simulation
/// failure ends the test.
fn run_connected(
    sessions: &mut [crate::fresh_city::Session<'_>],
    frames: &mut [crate::live_host::Host],
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    label: &str,
    mut done: impl FnMut(&[crate::fresh_city::Session<'_>], &mut [crate::live_host::Host]) -> bool,
) {
    let start = std::time::Instant::now();
    while !done(sessions, frames) {
        let ticks: Vec<_> = sessions.iter().map(|s| s.world.clock.timing[0]).collect();
        assert!(
            start.elapsed() < std::time::Duration::from_secs(600),
            "{label}: never happened, peers at {ticks:?}"
        );
        for (peer, (frame, session)) in frames.iter_mut().zip(sessions.iter_mut()).enumerate() {
            frame.frame(session, assets, 40);
            assert!(frame.failure.is_none(), "peer {peer}: {:?}", frame.failure);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// 0x4e2740 -> 0x450670 during play, through the real lobby, transport and
/// Session drain: a client's connection ends mid-game. The host schedules
/// status (player, 3) and removal for one Total+25 tick; the host and the
/// remaining client both apply them there, show the "left the game" notice
/// (0x743/0x744), release the departed player's property, and play on.
#[test]
#[ignore = "requires original assets; three connected Sessions over the real loopback lobby"]
fn client_lost_mid_game_is_removed_at_the_same_tick_and_the_host_plays_on() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_peers(|sessions: [_; 3], assets, image| {
                use openmt2001::live_commands::Command;
                let mut sessions = Vec::from(sessions);
                let mut frames: Vec<_> = (0..3)
                    .map(|_| {
                        let mut frame = crate::live_host::Host::new([100., 120., 100.]);
                        frame.running = true;
                        frame
                    })
                    .collect();
                run_connected(&mut sessions, &mut frames, assets, "start", |sessions, _| {
                    sessions.iter().all(|s| s.world.clock.timing[0] > 200)
                });
                // Peer 1 departs; its human is compact slot 1 on every peer.
                const DEPARTED: usize = 1;
                const CATEGORY: usize = 7;
                let owner = sessions[DEPARTED].roster.manager.players[DEPARTED].bytes[0x1bc] + 1;
                // The departing human first gains a property through the
                // connected command path: the authority's scheduled transfer.
                let mut transfer = [0; 52];
                transfer[4..8].copy_from_slice(&0x16u32.to_le_bytes());
                transfer[16] = 1;
                transfer[20..24].copy_from_slice(&500u32.to_le_bytes());
                transfer[24..26].copy_from_slice(&(CATEGORY as u16).to_le_bytes());
                transfer[26] = owner;
                sessions[0]
                    .submit_command(
                        Command::Auction {
                            descriptor: transfer,
                        },
                        assets,
                        |_| Ok(()),
                    )
                    .unwrap();
                run_connected(&mut sessions, &mut frames, assets, "purchase", |sessions, _| {
                    sessions
                        .iter()
                        .all(|s| s.world.categories[CATEGORY][5] == owner)
                });
                // The departing client's process ends mid-game.
                drop(sessions.remove(DEPARTED));
                frames.remove(DEPARTED);
                let mut removal = [None; 2];
                let mut notice = [false; 2];
                run_connected(&mut sessions, &mut frames, assets, "removal", |sessions, frames| {
                    for (peer, (session, frame)) in
                        sessions.iter().zip(frames.iter_mut()).enumerate()
                    {
                        for (_, due, _, _, command) in session.live_commands.snapshot().unwrap() {
                            if matches!(command, Command::Eliminate { slot } if *slot == DEPARTED) {
                                removal[peer] = Some(due);
                            }
                        }
                        notice[peer] |= frame.status(session).prompts.iter().any(|request| {
                            request
                                .dialog
                                .as_ref()
                                .is_some_and(|d| (d.title, d.body) == (0x743, 0x744))
                        });
                    }
                    sessions
                        .iter()
                        .all(|s| s.roster.manager.players[DEPARTED].bytes[0x10] == 0)
                });
                // Host and remaining client scheduled the removal for one tick.
                assert!(removal[0].is_some(), "the host never queued the removal");
                assert_eq!(removal[0], removal[1]);
                let due = removal[0].unwrap();
                for session in &sessions {
                    assert!(session.world.clock.timing[0] >= due);
                    let player = &session.roster.manager.players[DEPARTED];
                    assert_eq!(player.bytes[0x10], 0);
                    assert_eq!(
                        u32::from_le_bytes(player.bytes[0x154..0x158].try_into().unwrap()),
                        2
                    );
                    assert!(
                        session
                            .world
                            .categories
                            .iter()
                            .all(|category| category[5] != owner),
                        "the departed player still owns land"
                    );
                }
                assert_eq!(notice, [true; 2], "the left-the-game notice was not shown");
                // The host plays on for at least one more game hour (625 ticks).
                let resumed = sessions[0].world.clock.timing[0];
                run_connected(&mut sessions, &mut frames, assets, "next hour", |sessions, _| {
                    sessions
                        .iter()
                        .all(|s| s.world.clock.timing[0] >= resumed + 625)
                });
                let client = sessions.pop().unwrap();
                let host = sessions.pop().unwrap();
                let client_frame = frames.pop().unwrap();
                let host_frame = frames.pop().unwrap();
                let mut pair = LinkedPair {
                    sessions: [host, client],
                    frames: [host_frame, client_frame],
                    assets,
                    image,
                };
                pair.sample("an hour after the removal");
                assert!(pair.frames.iter().all(|frame| frame.running));
            });
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Options > Quit > Yes (0x49e940 -> 0x4ba1d0 with completed=0) on a peer of
/// a connected game, through the real dialog reply.
fn options_quit(
    frame: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
) {
    // 0x4ba313..0x4ba385: a network game ends on the session list (#1451),
    // an offline Sandbox game on the main menu.
    let network = session.connected.is_some();
    frame
        .options(&mut session.world.pause, &mut session.hooks.timers, true)
        .unwrap();
    frame
        .human_dialog_reply(
            session,
            assets,
            openmt2001::human_dialog::Reply {
                callback: openmt2001::human_dialog::quit::CITY_CALLBACK,
                context: 0,
                button: 0,
            },
        )
        .unwrap();
    // The finish settled the network before anything else (0x4e10c0,
    // 0x450470): no link, and this peer's city goes to the session list when
    // it was a network game, else the main menu.
    assert!(session.connected.is_none(), "Options > Quit kept the link");
    assert!(!frame.policy.scheduler.network_enabled);
    assert_eq!(
        frame.status(session).result_review,
        Some(crate::live_host::ResultReview::Menu(if network {
            crate::live_host::ResultMenu::Sessions
        } else {
            crate::live_host::ResultMenu::Main
        }))
    );
}

/// A client quits from Options mid-game: the authority removes its player
/// exactly as for a lost connection (0x4e2740 -> 0x450670), at one Total+25
/// tick on the host and the remaining client. The quitting peer's city is
/// still alive, so it is the quit, not a dropped process, that closed the
/// link. Then the host quits, and the remaining human promotes and removes
/// the old host through the same departure path.
#[test]
#[ignore = "requires original assets; three connected Sessions over the real loopback lobby"]
fn options_quit_removes_a_client_then_promotes_the_sole_survivor() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            with_linked_peers(|sessions: [_; 3], assets, _| {
                use openmt2001::live_commands::Command;
                let mut sessions = Vec::from(sessions);
                let mut frames: Vec<_> = (0..3)
                    .map(|_| {
                        let mut frame = crate::live_host::Host::new([100., 120., 100.]);
                        frame.running = true;
                        frame
                    })
                    .collect();
                run_connected(&mut sessions, &mut frames, assets, "start", |sessions, _| {
                    sessions.iter().all(|s| s.world.clock.timing[0] > 200)
                });
                const QUITTER: usize = 1;
                options_quit(&mut frames[QUITTER], &mut sessions[QUITTER], assets);
                let mut quitter = (sessions.remove(QUITTER), frames.remove(QUITTER));
                let mut removal = [None; 2];
                run_connected(&mut sessions, &mut frames, assets, "removal", |sessions, _| {
                    for (peer, session) in sessions.iter().enumerate() {
                        for (_, due, _, _, command) in session.live_commands.snapshot().unwrap() {
                            if matches!(command, Command::Eliminate { slot } if *slot == QUITTER) {
                                removal[peer] = Some(due);
                            }
                        }
                    }
                    sessions
                        .iter()
                        .all(|s| s.roster.manager.players[QUITTER].bytes[0x10] == 0)
                });
                assert!(removal[0].is_some(), "the host never queued the removal");
                assert_eq!(removal[0], removal[1]);
                for session in &sessions {
                    let player = &session.roster.manager.players[QUITTER];
                    assert_eq!(player.bytes[0x10], 0);
                    assert_eq!(
                        u32::from_le_bytes(player.bytes[0x154..0x158].try_into().unwrap()),
                        2
                    );
                }
                // The quitting peer's city stays stopped; its frames do nothing.
                let stopped = quitter.0.world.clock.timing[0];
                quitter.1.frame(&mut quitter.0, assets, 40);
                assert_eq!(quitter.0.world.clock.timing[0], stopped);

                options_quit(&mut frames[0], &mut sessions[0], assets);
                let start = std::time::Instant::now();
                let (frame, session) = (&mut frames[1], &mut sessions[1]);
                while session.roster.manager.players[0].bytes[0x10] != 0 {
                    assert!(start.elapsed() < std::time::Duration::from_secs(120));
                    frame.frame(session, assets, 40);
                    assert!(frame.failure.is_none(), "{:?}", frame.failure);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                assert!(!session.connected_host_lost());
                assert!(session.connected.as_ref().unwrap().commands.is_host());
                assert!(frame.policy.scheduler.network_override);
            });
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original assets; departed-host shared capture and ended-save guard"]
fn shared_capture_after_host_removal_preserves_the_local_ended_save_guard() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let (_inputs_scratch, inputs) = inputs();
            let host_ticket = ticket();
            let host_stage = inputs.stage_connected(&host_ticket).unwrap();
            let mut client_ticket = host_ticket.clone();
            client_ticket.view.local_peer = 4;
            client_ticket.view.host = false;
            client_ticket.expected = Some(host_stage.content);
            let stage = inputs.stage_connected(&client_ticket).unwrap();
            let mut session = inputs
                .construct_connected(&client_ticket, &stage, None)
                .unwrap();
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            let local = session.roster.status.current_player;
            let cameras = crate::save_menu::cameras(None, fresh_city_camera().0).unwrap();
            // 48af20 keeps the departed player's table slot and changes these
            // fields in place. The remaining client's game has not ended.
            let host = &mut session.roster.manager.players[0];
            host.bytes[0x10] = 0;
            openmt2001::session_save::put(&mut host.bytes, 0x154, 2);
            let before = session.save_v2(&image, cameras, 1).unwrap();
            assert!(!session.world.city.result_notice);
            assert!(session.result_presentation.is_none());
            super::shared_state(&mut session, &image).unwrap();
            assert_eq!(session.roster.status.current_player, local);
            assert_eq!(session.save_v2(&image, cameras, 1).unwrap(), before);

            let client = &mut session.roster.manager.players[2];
            client.bytes[0x10] = 0;
            openmt2001::session_save::put(&mut client.bytes, 0x154, 2);
            assert_eq!(
                session.save_v2(&image, cameras, 1).unwrap_err(),
                openmt2001::session_save::ENDED_GAME_SAVE_ERROR
            );
            assert_eq!(session.roster.status.current_player, local);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn shared_capture_player_skips_departed_humans_and_computer_controllers() {
    let player = |reference, active, kind| {
        let mut bytes = vec![0; 0x224];
        bytes[0x10] = active;
        openmt2001::session_save::put(&mut bytes, 0x154, kind);
        openmt2001::player_manager::Player {
            reference,
            bytes,
            auxiliaries: vec![],
        }
    };
    let mut players = [
        player(10, 0, 2),
        player(20, 1, 1),
        player(30, 1, 0),
        player(40, 1, 0),
    ];
    assert_eq!(shared_current_player(&players), Some(30));
    players[2].bytes[0x10] = 0;
    openmt2001::session_save::put(&mut players[2].bytes, 0x154, 2);
    assert_eq!(shared_current_player(&players), Some(40));
    players[3].bytes[0x10] = 0;
    assert_eq!(shared_current_player(&players), None);
}

fn restart_frames() -> [crate::live_host::Host; 2] {
    std::array::from_fn(|_| {
        let mut frame = crate::live_host::Host::new([100., 120., 100.]);
        frame.running = true;
        frame
    })
}

fn return_dispatch(
    session: &mut crate::fresh_city::Session<'_>,
    timing: crate::process_dispatch::Timing,
) -> crate::process_dispatch::DispatchCustody {
    crate::process_dispatch::custody_from_session(session, timing).unwrap()
}

/// Both process runtimes and timer managers survive; worlds, lobbies, command
/// adapters, readiness barriers and presenters are reconstructed each time.
fn restart_connected_pair(host_quits_first: bool, swap_roles: bool, result: bool) {
    let [
        (_host_scratch, host_inputs),
        (_client_scratch, client_inputs),
    ] = [inputs(), inputs()];
    let mut inputs = [host_inputs, client_inputs];
    let mut owners = transport_owners();
    let mut attempts = [None; 2];
    let mut custody: [crate::process_dispatch::DispatchCustody; 2] = std::array::from_fn(|_| {
        crate::process_dispatch::DispatchCustody::startup(Default::default()).unwrap()
    });
    for game in 0..2 {
        if game == 1 && swap_roles {
            inputs.swap(0, 1);
            owners.swap(0, 1);
            attempts.swap(0, 1);
            custody.swap(0, 1);
        }
        let prepared = custody.map(|c| {
            let (seed, timing) = c.prepare_start(true).unwrap();
            (Some(seed), timing)
        });
        let (seeds, timing): (Vec<_>, Vec<_>) = prepared.into_iter().unzip();
        let mut sessions =
            linked_sessions(&inputs, owners, seeds.try_into().ok().unwrap(), |workers| {
                if host_quits_first {
                    // Keep a competitor after the host leaves, so takeover can
                    // continue playing rather than immediately win by survival.
                    workers[0]
                        .action(openmt2001::network::lobby::Action::Kind(2))
                        .unwrap();
                }
            });
        for (peer, session) in sessions.iter().enumerate() {
            let link = session.connected.as_ref().unwrap();
            let attempt = link.binding.attempt();
            assert_ne!(attempts[peer], Some(attempt));
            attempts[peer] = Some(attempt);
            assert!(link.worker.chat_view().unwrap().lines.is_empty());
            assert!(
                session
                    .roster
                    .manager
                    .players
                    .iter()
                    .all(|p| p.bytes[0x10] != 0)
            );
        }
        let image = openmt2001::pe::PeImage::parse(&inputs[0].executable).unwrap();
        let board = inputs[0].styled_board(&image).unwrap();
        let file = openmt2001::build_file::BuildFile::parse(&inputs[0].build_file).unwrap();
        let assets = crate::fresh_city::CommandAssets {
            image: &image,
            board: &board,
            file: &file,
        };
        let mut frames = restart_frames();
        assert!(sessions.iter().all(|s| s.world.clock.timing[0] == 0));
        assert!(
            sessions
                .iter()
                .all(|s| s.live_commands.snapshot().unwrap().is_empty())
        );
        assert!(
            sessions
                .iter()
                .all(|s| s.world.auction.controller.active_count == 0)
        );
        run_connected(
            &mut sessions,
            &mut frames,
            &assets,
            "restarted game advances",
            |sessions, _| sessions.iter().all(|s| s.world.clock.timing[0] >= 100),
        );
        println!(
            "game {} reached ticks {:?}",
            game + 1,
            sessions.each_ref().map(|s| s.world.clock.timing[0])
        );
        if game == 0 {
            let mut recipients = network::chat::Recipients::default();
            recipients.all();
            assert!(
                sessions[0]
                    .connected
                    .as_ref()
                    .unwrap()
                    .worker
                    .submit_chat(b"Previous city".to_vec(), Some(recipients))
                    .unwrap()
            );
            run_connected(
                &mut sessions,
                &mut frames,
                &assets,
                "city chat delivered",
                |sessions, _| {
                    sessions.iter().all(|s| {
                        !s.connected
                            .as_ref()
                            .unwrap()
                            .worker
                            .chat_view()
                            .unwrap()
                            .lines
                            .is_empty()
                    })
                },
            );
        }
        if result && game == 0 {
            sessions[0]
                .submit_command(
                    openmt2001::live_commands::Command::OutcomeNotice {
                        player: 0,
                        reason: 2,
                    },
                    &assets,
                    |_| Ok(()),
                )
                .unwrap();
            let mut contexts = [None; 2];
            run_connected(
                &mut sessions,
                &mut frames,
                &assets,
                "result notices",
                |sessions, frames| {
                    for peer in 0..2 {
                        for prompt in frames[peer].take_prompts(&sessions[peer]) {
                            if let Some(dialog) = prompt.dialog
                                && dialog.callback == 0x48b490
                            {
                                contexts[peer] = Some(dialog.context);
                            }
                        }
                    }
                    contexts.iter().all(Option::is_some)
                },
            );
            for peer in [1, 0] {
                let frame = &mut frames[peer];
                let session = &mut sessions[peer];
                frame
                    .human_dialog_reply(
                        session,
                        &assets,
                        openmt2001::human_dialog::Reply {
                            callback: 0x48b490,
                            context: contexts[peer].unwrap(),
                            button: 0,
                        },
                    )
                    .unwrap();
                frame
                    .dispatch_result_event(session, &assets, "FlybyEnded")
                    .unwrap();
                frame
                    .dispatch_result_event(session, &assets, "CutSceneEnded")
                    .unwrap();
                frame.complete_result_sequence(session).unwrap();
                assert!(session.connected.is_none());
            }
        } else {
            let first = usize::from(!host_quits_first);
            let second = 1 - first;
            options_quit(&mut frames[first], &mut sessions[first], &assets);
            if host_quits_first {
                run_connected(
                    &mut sessions[1..],
                    &mut frames[1..],
                    &assets,
                    "takeover",
                    |sessions, _| {
                        sessions[0]
                            .connected
                            .as_ref()
                            .is_some_and(|c| c.commands.is_host())
                            && sessions[0].roster.manager.players[0].bytes[0x10] == 0
                    },
                );
                let tick = sessions[1].world.clock.timing[0];
                run_connected(
                    &mut sessions[1..],
                    &mut frames[1..],
                    &assets,
                    "promoted host advances",
                    |sessions, _| sessions[0].world.clock.timing[0] >= tick + 50,
                );
            }
            options_quit(&mut frames[second], &mut sessions[second], &assets);
        }
        let mut timing = timing.into_iter();
        custody = sessions
            .each_mut()
            .map(|session| return_dispatch(session, timing.next().unwrap()));
        drop(sessions);
    }
}

fn restart_test(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original assets; two consecutive network games over TCP in the same processes"]
fn consecutive_network_games_after_client_quit() {
    restart_test(|| restart_connected_pair(false, false, false));
}

#[test]
#[ignore = "requires original assets; host takeover then another network game in the same processes"]
fn consecutive_network_games_after_takeover() {
    restart_test(|| restart_connected_pair(true, false, false));
}

#[test]
#[ignore = "requires original assets; host takeover then a second game with host and join roles swapped"]
fn consecutive_network_games_after_takeover_with_swapped_roles() {
    restart_test(|| restart_connected_pair(true, true, false));
}

#[test]
#[ignore = "requires original assets; result sequence then another network game in the same processes"]
fn consecutive_network_games_after_results() {
    restart_test(|| restart_connected_pair(false, false, true));
}

#[test]
#[ignore = "requires original assets; offline-network-offline cities retain the same process controllers"]
fn consecutive_offline_network_offline_games() {
    restart_test(|| {
        let [
            (_host_scratch, host_inputs),
            (_client_scratch, client_inputs),
        ] = [inputs(), inputs()];
        let mut inputs = [host_inputs, client_inputs];
        let scratch = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
        for (peer, input) in inputs.iter_mut().enumerate() {
            Arc::get_mut(input).unwrap().profile_root = scratch.0.join(peer.to_string());
        }
        let mut custody: [crate::process_dispatch::DispatchCustody; 2] =
            std::array::from_fn(|_| {
                crate::process_dispatch::DispatchCustody::startup(Default::default()).unwrap()
            });
        let image = openmt2001::pe::PeImage::parse(&inputs[0].executable).unwrap();
        let board = inputs[0].styled_board(&image).unwrap();
        let file = openmt2001::build_file::BuildFile::parse(&inputs[0].build_file).unwrap();
        let assets = crate::fresh_city::CommandAssets {
            image: &image,
            board: &board,
            file: &file,
        };
        for network in [false, true, false] {
            let prepared = custody.map(|c| c.prepare_start(true).unwrap());
            let (seeds, timing): (Vec<_>, Vec<_>) = prepared.into_iter().unzip();
            let mut seeds = seeds.into_iter();
            let mut sessions = if network {
                linked_sessions(
                    &inputs,
                    transport_owners(),
                    std::array::from_fn(|_| seeds.next()),
                    |_| {},
                )
            } else {
                std::array::from_fn(|peer| {
                    let mut setup = super::super::camera_producer_live_tests::setup(&inputs[peer]);
                    setup.preview = crate::singleplayer::Preview::Sandbox;
                    inputs[peer]
                        .fresh_preview_joined(
                            setup,
                            fresh_city_camera().0,
                            &mut SnapshotCache::default(),
                            seeds.next(),
                        )
                        .unwrap()
                        .1
                })
            };
            let mut frames = restart_frames();
            for _ in 0..2000 {
                for peer in 0..2 {
                    let frame = &mut frames[peer];
                    let session = &mut sessions[peer];
                    frame.frame(session, &assets, 40);
                    assert!(frame.failure.is_none(), "{:?}", frame.failure);
                    for prompt in frame.take_prompts(session) {
                        if let Some(dialog) = prompt.dialog {
                            frame
                                .human_dialog_reply(
                                    session,
                                    &assets,
                                    openmt2001::human_dialog::Reply {
                                        callback: dialog.callback,
                                        context: dialog.context,
                                        button: dialog.button_count.saturating_sub(1) as u32,
                                    },
                                )
                                .unwrap();
                        } else if prompt.dismissal_id != 0 {
                            session
                                .dispatch_session_event(
                                    "InterfacePromptDismiss",
                                    prompt.dismissal_id as i32,
                                    &assets,
                                    false,
                                )
                                .unwrap();
                        }
                    }
                }
                if sessions.iter().all(|s| s.world.clock.timing[0] >= 100) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(sessions.iter().all(|s| s.world.clock.timing[0] >= 100));
            println!(
                "network={network} reached {:?}",
                sessions.each_ref().map(|s| s.world.clock.timing[0])
            );
            // Sandbox and multiplayer both return to Main through Options.
            for peer in [1, 0] {
                options_quit(&mut frames[peer], &mut sessions[peer], &assets);
            }
            let mut timing = timing.into_iter();
            custody = sessions
                .each_mut()
                .map(|s| return_dispatch(s, timing.next().unwrap()));
            drop(sessions);
        }
    });
}
