//! Production startup/writer/read code without a parallel model.
use super::*;
use crate::executable::process::ProcessSchema;
pub(super) fn loader() -> Vec<u8> {
    synthetic_loader()
}
pub(crate) fn fixture() -> Handle {
    test_fixture()
}
#[test]
fn actual_startup_loader_defaults_constructors_are_distinct_products() {
    let (p, activity) = startup(&loader(), "").unwrap();
    for byte in [
        Byte::QuitOnEscape8b23b9,
        Byte::Debug8b23c5,
        Byte::Test8b23bc,
        Byte::Network93bbb9,
        Byte::Alternative8fca96,
        Byte::Suppressed8b0700,
    ] {
        assert_eq!(p.byte(byte).unwrap(), 0);
    }
    assert_eq!(p.byte(Byte::Controller920888).unwrap(), 1);
    assert_eq!(
        p.picking_projection().unwrap(),
        PickingProjection {
            common: 1,
            camera: 1,
            block: 0,
            block_id: -1,
            building: 0,
            building_id: -1
        }
    );
    assert_eq!(p.count822d38().unwrap(), 0);
    assert_eq!((activity.a4(), activity.a8()), (0, 0));
    assert_eq!(
        p.media_producer().unwrap(),
        MediaProducer::Awaiting(MediaSite::Startup4b94eb)
    );
    assert_eq!(p.byte(Byte::Media8fca98), Err(Error::MediaProbeUnavailable));
}
#[test]
fn actual_native_parser_defaults_and_delimiters_retain_options_on_same_handle() {
    let (p, _) = startup(&loader(), " -debugstuff,+TeStMoDe\tignored\n").unwrap();
    assert_eq!(p.byte(Byte::Debug8b23c5).unwrap(), 1);
    assert_eq!(p.byte(Byte::Test8b23bc).unwrap(), 1);
    assert_eq!(p.with(|r| Ok(r.options.test_b)).unwrap(), 1);
    let retained = p.clone();
    assert!(Arc::ptr_eq(&p.0, &retained.0));
    p.world_controller_reset4c2b80().unwrap();
    p.world_reset_post_camera4b9eb1().unwrap();
    assert_eq!(retained.byte(Byte::Debug8b23c5).unwrap(), 1);
    assert_eq!(retained.byte(Byte::Test8b23bc).unwrap(), 1);
    assert!(startup(&loader(), "HOST").is_err());
    let (p, _) = startup(&loader(), "DEBUGSTUFF\0TESTMODE").unwrap();
    assert_eq!(p.byte(Byte::Test8b23bc).unwrap(), 0);
}
#[test]
fn actual_loader_rejects_missing_and_nonzero_preimages() {
    assert!(startup(&[], "").is_err());
    let mut cells = Cells::process_allocation(&loader()).unwrap();
    cells.set_byte(0x8fca96, 7).unwrap();
    assert!(startup_from_loader(&cells, "").is_err());
}
#[test]
fn count_wraps_once_and_only_recovered_camera_reset_resets_it() {
    let p = fixture();
    p.with(|r| {
        r.count = u32::MAX;
        Ok(())
    })
    .unwrap();
    p.increment_count4ba580().unwrap();
    assert_eq!(p.count822d38().unwrap(), 0);
    p.increment_count4ba580().unwrap();
    assert_eq!(p.count822d38().unwrap(), 1);
    p.world_controller_reset4c2b80().unwrap();
    assert_eq!(p.count822d38().unwrap(), 1);
    p.world_reset_post_camera4b9eb1().unwrap();
    assert_eq!(p.count822d38().unwrap(), 0);
}
#[test]
fn production_picking_writer_preserves_common_camera_block_building_domains() {
    let p = fixture();
    p.picking_write(PickingWrite::DisableAll).unwrap();
    assert_eq!(p.picking_projection().unwrap().common, 0);
    assert_eq!(p.picking_projection().unwrap().camera, 1);
    p.picking_write(PickingWrite::CameraDisable).unwrap();
    assert_eq!(p.picking_projection().unwrap().camera, 0);
    p.picking_write(PickingWrite::Block(Some(-2))).unwrap();
    let x = p.picking_projection().unwrap();
    assert_eq!((x.common, x.block, x.block_id, x.building), (1, 1, -2, 0));
    p.picking_write(PickingWrite::Building(None)).unwrap();
    let x = p.picking_projection().unwrap();
    assert_eq!(
        (x.common, x.block, x.block_id, x.building, x.building_id),
        (1, 0, -2, 1, -1)
    );
    p.picking_write(PickingWrite::DisableAll).unwrap();
    p.picking_write(PickingWrite::EnableAll).unwrap();
    assert_eq!(p.byte(Byte::Controller920888).unwrap(), 1);
}
#[test]
fn network_teardown_does_not_rederive_city_entry_b9() {
    let p = fixture();
    //Native connected constructor completion is not an admitted production
    //network transport. Exercise the separated city-entry writer in this unit
    //fixture, then the actual admitted teardown writer.
    p.with(|r| {
        r.network.enabled = 1;
        r.city_main_entry();
        Ok(())
    })
    .unwrap();
    assert_eq!(p.byte(Byte::QuitOnEscape8b23b9).unwrap(), 1);
    p.network_teardown4e1c50().unwrap();
    assert_eq!(p.byte(Byte::Network93bbb9).unwrap(), 0);
    assert_eq!(p.byte(Byte::QuitOnEscape8b23b9).unwrap(), 1);
}
#[test]
fn failed_media_probe_commits_clear_without_mutex_loan_or_success() {
    let p = fixture();
    p.validate_media(MediaSite::Startup4b94eb, || {
        assert!(p.mutex_available());
        Ok(MediaOutcome::OriginalBypass)
    })
    .unwrap();
    assert_eq!(p.byte(Byte::Media8fca98).unwrap(), 1);
    let error = p
        .validate_media(MediaSite::Periodic4b921d, || {
            assert!(p.mutex_available());
            assert_eq!(p.with(|r| Ok(r.media.byte)).unwrap(), 0);
            Err(Error::MediaProbeUnavailable)
        })
        .unwrap_err();
    assert_eq!(error, Error::MediaProbeUnavailable);
    assert_eq!(p.byte(Byte::Media8fca98), Err(error));
}
#[test]
fn sequence_producer_absent_and_reached_callback_fail_without_result_alias() {
    let p = fixture();
    assert_eq!(
        p.reached_sequence4b1980(),
        Err(Error::SequenceCallbackUnavailable)
    );
    p.with(|r| {
        r.sequence = None;
        Ok(())
    })
    .unwrap();
    assert_eq!(p.byte(Byte::Suppressed8b0700), Err(Error::UnbornSequence));
}
#[test]
fn activity_has_one_ui_owner_survives_world_reset_and_stores_in_source_order() {
    let (p, mut activity) = startup(&loader(), "").unwrap();
    activity.store_a4(1);
    assert_eq!((activity.presentation4c2bdc(), activity.a8()), (1, 0));
    activity.store_a8(1);
    p.world_controller_reset4c2b80().unwrap();
    p.world_reset_post_camera4b9eb1().unwrap();
    let retained = activity;
    assert_eq!((retained.a4(), retained.a8()), (1, 1));
}
#[test]
fn quit_is_retained_on_failure_and_is_not_tail_ack() {
    let p = fixture();
    let token = p.begin_central(CentralIdentity::new(1, 1)).unwrap();
    let old = token.0;
    p.request_quit(QuitWriter::Central).unwrap();
    assert_eq!(p.quit_requested().unwrap(), 1);
    assert!(!p.exit_ready().unwrap());
    p.fail_central(token).unwrap();
    assert!(!p.exit_ready().unwrap());
    p.request_quit(QuitWriter::Window).unwrap();
    assert!(!p.exit_ready().unwrap());
    let next = p.begin_central(CentralIdentity::new(2, 1)).unwrap();
    p.complete_central_tail(next).unwrap();
    assert!(
        !p.exit_ready().unwrap(),
        "new Host/operation cannot discharge failed prior quit"
    );
    assert_eq!(
        p.complete_central_tail(CentralToken(old)),
        Err(Error::CentralTokenMismatch)
    );
    let p = fixture();
    p.request_quit(QuitWriter::Menu).unwrap();
    assert!(p.exit_ready().unwrap());
}
#[test]
fn only_matching_active_operation_completes_its_quit_tail() {
    let p = fixture();
    assert_eq!(
        p.request_quit(QuitWriter::Central),
        Err(Error::NoActiveCentral)
    );
    let token = p.begin_central(CentralIdentity::new(3, 7)).unwrap();
    let wrong = CentralToken(CentralId {
        serial: token.0.serial,
        operation: CentralIdentity::new(3, 8),
    });
    p.request_quit(QuitWriter::Central).unwrap();
    assert_eq!(
        p.complete_central_tail(wrong),
        Err(Error::CentralTokenMismatch)
    );
    assert!(!p.exit_ready().unwrap());
    p.complete_central_tail(token).unwrap();
    assert!(p.exit_ready().unwrap());
}
#[test]
fn duplicate_begin_and_internal_lease_exhaustion_do_not_authorize_or_reuse_work() {
    let p = fixture();
    let token = p.begin_central(CentralIdentity::new(4, 2)).unwrap();
    assert_eq!(
        p.begin_central(CentralIdentity::new(4, 3)).err(),
        Some(Error::CentralAlreadyActive)
    );
    p.fail_central(token).unwrap();
    p.with(|r| {
        r.quit.next_serial = u64::MAX;
        Ok(())
    })
    .unwrap();
    assert_eq!(
        p.begin_central(CentralIdentity::new(4, 3)).err(),
        Some(Error::CentralTokenExhausted)
    );
    assert_eq!(p.quit_requested().unwrap(), 0);
    assert!(!p.exit_ready().unwrap());
}

#[test]
fn legacy_saved_scene_remains_unavailable_instead_of_mode_inference() {
    let p = fixture();
    p.source_load_unjoined().unwrap();
    assert_eq!(p.scene_available(), Err(Error::SourceLoadOrderUnavailable));
    p.source_timing_mode_unjoined().unwrap();
    assert_eq!(
        p.scene_available(),
        Err(Error::TimingModeCallbackUnavailable)
    );
    p.source_fresh_world().unwrap();
    p.scene_available().unwrap();
}

#[test]
fn performance_constructor_graphics_writers_and_world_lifetimes_are_distinct() {
    let p = fixture();
    let retained = p.clone();
    assert_eq!(p.performance8b26cc().unwrap(), 2);
    assert_eq!(
        p.performance_producer().unwrap(),
        PerformanceProducer::Constructor4b91c3
    );
    p.set_performance8b26cc(1).unwrap();
    p.graphics_construction4c6810(OriginalGraphicsPolicy::NormalD3d)
        .unwrap();
    assert_eq!(
        retained.performance8b26cc().unwrap(),
        1,
        "D3D retains a prior Lua integer"
    );
    p.graphics_construction4c6810(OriginalGraphicsPolicy::SoftwareKind2Or3)
        .unwrap();
    assert_eq!(retained.performance8b26cc().unwrap(), 0);
    assert_eq!(
        p.performance_producer().unwrap(),
        PerformanceProducer::Software4c684a
    );
    p.graphics_construction4c6810(OriginalGraphicsPolicy::NormalD3d)
        .unwrap();
    assert_eq!(
        p.performance8b26cc().unwrap(),
        0,
        "D3D does not reinitialize after Software/Test"
    );
    p.set_performance8b26cc(-7).unwrap();
    p.world_reset_post_camera4b9eb1().unwrap();
    p.world_controller_reset4c2b80().unwrap();
    p.source_fresh_world().unwrap();
    assert_eq!(
        retained.performance8b26cc().unwrap(),
        -7,
        "World reset is not process birth"
    );
    assert!(
        retained.performance_nonzero().unwrap(),
        "camera uses signed-word nonzero, not quality enum"
    );
    assert_eq!(
        p.performance_producer().unwrap(),
        PerformanceProducer::Lua4d6980
    );
    let mut cells = Cells::process_allocation(&loader()).unwrap();
    cells.set_word(0x8b26cc, 1).unwrap();
    assert!(
        startup_from_loader(&cells, "").is_err(),
        "verify loader preimage before constructor store"
    );
}
#[test]
fn performance_poison_is_an_error_not_a_high_default() {
    let p = fixture();
    let other = p.clone();
    let _ = std::thread::spawn(move || {
        let _guard = other.0.lock().unwrap();
        panic!("intentional process poison");
    })
    .join();
    assert_eq!(p.performance8b26cc(), Err(Error::Poisoned));
    assert_eq!(p.set_performance8b26cc(2), Err(Error::Poisoned));
    assert_eq!(p.performance_nonzero(), Err(Error::Poisoned));
}

#[test]
fn ordinary_frontend_receipt_is_single_use_and_rejects_changed_loader_mode() {
    let (_, mut activity) = startup(&loader(), "").unwrap();
    let receipt = activity.take_frontend_startup().unwrap();
    assert_eq!(
        (
            receipt.disable_sound,
            receipt.disable_music,
            receipt.sound,
            receipt.suspended
        ),
        (0, 0, 1, 0)
    );
    assert_eq!(receipt.input.input_enabled, 1);
    assert_eq!(receipt.pause.bytes, [0; 9]);
    assert!(activity.take_frontend_startup().is_err());
    let mut cells = Cells::process_allocation(&loader()).unwrap();
    cells.set_byte(0x8af23b, 1).unwrap();
    assert!(startup_from_loader(&cells, "").is_err());
}

/// Reads private inputs only; no extracted bytes or short fingerprints are
/// stored in the test. Compare the 1.4 fast path and general discovery.
#[test]
#[ignore = "requires private executable fixture"]
fn original_process_schema_startup_products() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    check_original_process_schema(&bytes, true);
}

#[test]
#[ignore = "requires private reconstructed 1.3 executable fixture"]
fn original_process_schema_v13_startup_products() {
    let bytes = std::fs::read(crate::fixtures::path("EXE_13")).unwrap();
    check_original_process_schema(&bytes, false);
}

fn check_original_process_schema(bytes: &[u8], expected_canonical: bool) {
    let raw = RawPe::parse(bytes).unwrap();
    let schema = ProcessSchema::discover(&raw).unwrap();
    assert_eq!(
        schema.bindings().len(),
        crate::executable::process::ROOTS.len()
    );
    assert_eq!(schema, ProcessSchema::discover_references(&raw).unwrap());
    let products = schema.products(&raw).unwrap();
    // Removing the directory/COFF marker in memory leaves the known supplied
    // code and its field references unchanged. The source file is never edited.
    let mut stripped = bytes.to_vec();
    let pe = u32::from_le_bytes(stripped[0x3c..0x40].try_into().unwrap()) as usize;
    stripped[pe + 22] |= 1;
    let directory = pe + 24 + 96 + 5 * 8;
    stripped[directory..directory + 8].fill(0);
    let stripped_raw = RawPe::parse(&stripped).unwrap();
    assert!(stripped_raw.relocations().is_empty());
    assert_eq!(schema, ProcessSchema::discover(&stripped_raw).unwrap());
    assert_eq!(products, schema.products(&stripped_raw).unwrap());
    assert!(ProcessSchema::discover_references(&stripped_raw).is_err());
    // The previous loader path is the independent oracle for a canonical 1.4
    // image. Other layouts compare to the same already-owned startup contracts.
    let canonical = schema
        .bindings()
        .iter()
        .all(|binding| binding.canonical == binding.native.0);
    assert_eq!(canonical, expected_canonical);
    if canonical {
        let old = Cells::process_allocation(bytes).unwrap();
        assert_eq!(products, LoaderProducts::read(&old).unwrap());
        for binding in schema.bindings() {
            assert_eq!(
                schema
                    .loader_cells(&raw)
                    .unwrap()
                    .read(binding.canonical, binding.len as usize)
                    .unwrap(),
                old.read(binding.canonical, binding.len as usize).unwrap()
            );
        }
    }
    for command in ["", "-debugstuff -testmode"] {
        let (actual, mut activity) = startup(bytes, command).unwrap();
        let (stripped_process, _) = startup(&stripped, command).unwrap();
        let (expected, mut expected_activity) = startup(&synthetic_loader(), command).unwrap();
        let snapshot = |process: &Handle| {
            process
                .with(|r| {
                    let sequence = r.sequence.as_ref().ok_or(Error::UnbornSequence)?;
                    Ok((
                        [
                            r.options.quit_on_escape,
                            r.options.debug,
                            r.options.test,
                            r.options.test_b,
                            r.network.enabled,
                            r.alternative,
                            r.media.byte,
                            r.quit.requested,
                        ],
                        [
                            sequence.active,
                            sequence.second,
                            sequence.bypass,
                            sequence.bypass_tail,
                        ],
                        r.performance.value,
                        r.performance.producer,
                        r.picking,
                        r.count,
                        r.media.producer,
                    ))
                })
                .unwrap()
        };
        assert_eq!(snapshot(&actual), snapshot(&expected));
        assert_eq!(snapshot(&stripped_process), snapshot(&expected));
        assert_eq!(
            (activity.a4(), activity.a8()),
            (expected_activity.a4(), expected_activity.a8())
        );
        let frontend = activity.take_frontend_startup().unwrap();
        let expected_frontend = expected_activity.take_frontend_startup().unwrap();
        assert_eq!(frontend.input, expected_frontend.input);
        assert_eq!(frontend.pause, expected_frontend.pause);
        assert_eq!(
            (
                frontend.suspended,
                frontend.disable_sound,
                frontend.disable_music,
                frontend.sound
            ),
            (
                expected_frontend.suspended,
                expected_frontend.disable_sound,
                expected_frontend.disable_music,
                expected_frontend.sound
            )
        );
        actual.set_performance8b26cc(-7).unwrap();
        actual
            .with(|r| {
                r.sequence.as_mut().unwrap().active = 1;
                Ok(())
            })
            .unwrap();
        let retained = actual.clone();
        actual.world_controller_reset4c2b80().unwrap();
        actual.world_reset_post_camera4b9eb1().unwrap();
        actual.source_fresh_world().unwrap();
        assert_eq!(
            retained.byte(Byte::Debug8b23c5).unwrap(),
            u8::from(!command.is_empty())
        );
        assert_eq!(retained.byte(Byte::Suppressed8b0700).unwrap(), 1);
        assert_eq!(retained.performance8b26cc().unwrap(), -7);
    }
    eprintln!(
        "resolved 22 process loader fields; canonical layout: {canonical}; typed constructor and retained-owner products match"
    );
}

#[test]
fn second_game_in_one_process_steps_master_rng_past_leftover_players() {
    let process = fixture();
    // Game 1 (fresh process): 0 leftover player nodes, matches Snapshot::from_seed.
    let game1 = process.reseed_city(42).unwrap();
    let fresh = crate::startup_rng::Snapshot::from_seed(42);
    assert_eq!(game1.process, fresh.process);
    assert_eq!(game1.states, fresh.states);
    // Suppose Game 1 had 1 human (1 node) + 2 AI (4 nodes) = 5 player RNG nodes.
    process.set_live_player_rng_nodes(5).unwrap();

    // Game 2 in the same process: reseed walks those 5 leftover player nodes
    // before world reset destroys them, so players register after 5 extra steps
    // while the 29 non-process static streams stay identical to Game 1.
    let game2 = process.reseed_city(42).unwrap();
    let expected2 = crate::startup_rng::Snapshot::from_seed_with_extra_nodes(42, 5);
    assert_eq!(game2.process, expected2.process);
    assert_ne!(game2.process[0], fresh.process[0]);
    for &reference in &crate::startup_rng::REFERENCES {
        if reference != crate::startup_rng::PROCESS {
            assert_eq!(game2.state(reference), fresh.state(reference));
        }
    }
    // Suppose Game 2 had 1 human + 1 AI = 3 player RNG nodes.
    process.set_live_player_rng_nodes(3).unwrap();

    // Game 3 (connected path): depends only on Game 2's 3 nodes, not Game 1's 5.
    process.select_connected_seed(42).unwrap();
    let game3 = process.reseed_connected_city().unwrap();
    let expected3 = crate::startup_rng::Snapshot::from_seed_with_extra_nodes(42, 3);
    assert_eq!(game3.process, expected3.process);
    assert_ne!(game3.process[0], game2.process[0]);

    // If Game 3 failed before constructing players, the next start sees 0 nodes.
    let game4 = process.reseed_city(42).unwrap();
    assert_eq!(game4.process, fresh.process);
}
