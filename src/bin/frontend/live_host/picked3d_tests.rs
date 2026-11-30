use super::*;
use openmt2001::tutorial_two_interaction::{Pick, State};

fn dispatch(host: &Host, vm: &mut openmt2001::lua4::Runtime, pick: Pick) -> bool {
    host.dispatch_picked3d(pick, 0, |value| {
        // Use the session's native catch boundary: absence and recovered Lua
        // errors both leave the admitted camera/UI suffix enabled (#881).
        vm.dispatch_catch("CATCHEVENT_Picked3D", value, &mut |_, _| Ok(None))?;
        Ok(())
    })
    .unwrap()
}

#[test]
fn picked3d_host_dispatches_all_four_values_before_camera_and_ui_suffix() {
    for result in ["nil", "0", "27", "missing_function()"] {
        let mut vm = openmt2001::lua4::Runtime::new().unwrap();
        vm.execute("pick catch", format!(
            "trace=0; camera=12; panel=0; function CATCHEVENT_Picked3D(a) trace=trace*10+a+1; seen_camera=camera; seen_panel=panel; return {result} end"
        ).as_bytes(), &mut |_, _| Ok(None)).unwrap();
        let mut host = Host::new([0.; 3]);
        for (pick, expected) in [
            (Pick::Block { category_id: 8 }, 1.),
            (Pick::BlockEntry { category_id: 8 }, 12.),
            (Pick::Building { slot: 7 }, 123.),
            (Pick::BuildingAction { slot: 7 }, 1234.),
        ] {
            match pick {
                Pick::Block { .. } | Pick::BlockEntry { .. } => {
                    host.tutorial_interaction.enable_block_picking(Some(8));
                }
                _ => host.tutorial_interaction.enable_building_picking(Some(7)),
            }
            assert!(dispatch(&host, &mut vm, pick));
            assert_eq!(vm.number("trace").unwrap(), Some(expected));
            assert_eq!(vm.number("seen_camera").unwrap(), Some(12.));
            assert_eq!(vm.number("seen_panel").unwrap(), Some(0.));
        }
        vm.execute("native suffix", b"camera=13; panel=2", &mut |_, _| Ok(None))
            .unwrap();
        assert_eq!(vm.number("camera").unwrap(), Some(13.));
        assert_eq!(vm.number("panel").unwrap(), Some(2.));
    }
}

#[test]
fn picked3d_host_rechecks_common_type_and_target_gates() {
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.execute(
        "pick catch",
        b"calls=0; function CATCHEVENT_Picked3D(a) calls=calls+1 end",
        &mut |_, _| Ok(None),
    )
    .unwrap();
    let mut host = Host::new([0.; 3]);
    let picks = [
        Pick::Block { category_id: 8 },
        Pick::BlockEntry { category_id: 8 },
        Pick::Building { slot: 7 },
        Pick::BuildingAction { slot: 7 },
        Pick::BlockPavement { category_id: 8 },
        Pick::BlockAction { category_id: 8 },
    ];
    for pick in picks {
        host.tutorial_interaction = State::default();
        host.tutorial_controls.picking_disabled = true;
        assert!(!dispatch(&host, &mut vm, pick));
        host.tutorial_controls.picking_disabled = false;
        host.tutorial_interaction.disable_all_picking();
        assert!(!dispatch(&host, &mut vm, pick));
        host.tutorial_interaction.enable_block_picking(Some(99));
        assert!(!dispatch(&host, &mut vm, pick));
        if !matches!(pick, Pick::Block { .. } | Pick::BlockEntry { .. }) {
            host.tutorial_interaction.enable_building_picking(Some(99));
            assert!(!dispatch(&host, &mut vm, pick));
        }
    }
    assert_eq!(vm.number("calls").unwrap(), Some(0.));
    host.tutorial_interaction.enable_building_picking(None);
    assert!(dispatch(&host, &mut vm, Pick::BuildingAction { slot: 7 }));
    // A selection handler may close admission before the queued double-click.
    host.tutorial_interaction.disable_all_picking();
    assert!(!dispatch(&host, &mut vm, Pick::BuildingAction { slot: 7 }));
    assert_eq!(vm.number("calls").unwrap(), Some(1.));
}

#[test]
fn picked3d_missing_handler_does_not_cancel_native_suffix() {
    let host = Host::new([0.; 3]);
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    assert!(dispatch(&host, &mut vm, Pick::BuildingAction { slot: 1 }));
}

#[test]
fn picked3d_end_retires_lua_and_closes_following_pick_admission() {
    let mut host = Host::new([0.; 3]);
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.register_coerced("End", 707, "E").unwrap();
    vm.retire_on_end(true);
    vm.execute(
        "ending pick",
        b"calls=0; function CATCHEVENT_Picked3D(a) calls=calls+1; End(1,0); after=1 end",
        &mut |_, _| Ok(None),
    )
    .unwrap();
    let mut endings = Vec::new();
    assert!(
        host.dispatch_picked3d(Pick::BuildingAction { slot: 7 }, 0, |value| {
            vm.dispatch_catch("CATCHEVENT_Picked3D", value, &mut |id, args| {
                assert_eq!(id, 707);
                endings.push(args.to_vec());
                Ok(None)
            })?;
            Ok(())
        })
        .unwrap()
    );
    assert!(vm.session_ended());
    assert_eq!(vm.number("calls").unwrap(), Some(1.));
    assert_eq!(vm.number("after").unwrap(), None);
    assert_eq!(endings.len(), 1);
    // The real host collects End after dispatch, before the camera/UI suffix.
    host.observe_direct_end(&endings[0]);
    assert!(host.direct_end_started());
    for pick in [
        Pick::Block { category_id: 8 },
        Pick::BuildingAction { slot: 7 },
    ] {
        assert!(!dispatch(&host, &mut vm, pick));
    }
    assert_eq!(vm.number("calls").unwrap(), Some(1.));
}

#[test]
fn picked3d_action_pause_is_signed_and_does_not_gate_selection() {
    let host = Host::new([0.; 3]);
    for pick in [Pick::Block { category_id: 8 }, Pick::Building { slot: 7 }] {
        for reason3 in [i8::MIN, -1, 0, 1, i8::MAX] {
            let mut values = Vec::new();
            assert!(
                host.dispatch_picked3d(pick, reason3, |value| {
                    values.push(value);
                    Ok(())
                })
                .unwrap()
            );
            let admitted = host
                .dispatch_picked3d(pick.action(), reason3, |value| {
                    values.push(value);
                    Ok(())
                })
                .unwrap();
            assert_eq!(admitted, reason3 <= 0);
            assert_eq!(values.len(), if admitted { 2 } else { 1 });
        }
    }
}

#[test]
fn picked3d_ordinary_block_filter_without_an_id_dispatches_zero_and_one() {
    let mut host = Host::new([0.; 3]);
    host.tutorial_interaction.enable_block_picking(None);
    let mut values = Vec::new();
    for pick in [
        Pick::BlockPavement { category_id: 8 },
        Pick::BlockAction { category_id: 8 },
    ] {
        assert!(
            host.dispatch_picked3d(pick, 0, |value| {
                values.push(value);
                Ok(())
            })
            .unwrap()
        );
    }
    assert_eq!(values, [0, 1]);
    assert_eq!(
        host.tutorial_pick_callback(Pick::Block { category_id: 8 }),
        None
    );
}
