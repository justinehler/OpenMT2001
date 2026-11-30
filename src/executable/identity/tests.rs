use super::*;
use crate::{
    executable::{
        ExecutableData,
        raw_pe::RawPe,
        resolver::{Binding, BindingSource, Resolution},
        schema::*,
    },
    player_manager::{Auxiliary, Manager, Player, RandomRegistry, put, word},
};

fn identities(vtables: [u32; 2], targets: [[u32; 2]; 2]) -> Vec<IdentityBinding> {
    [Controller::Human, Controller::Ai]
        .into_iter()
        .enumerate()
        .flat_map(|(index, controller)| {
            [
                IdentityBinding {
                    native: UserVa(vtables[index]),
                    canonical: CanonicalVa(controller.vtable()),
                    len: 12,
                    role: if controller == Controller::Human {
                        PointerRole::HumanController
                    } else {
                        PointerRole::AiController
                    },
                },
                IdentityBinding {
                    native: UserVa(targets[index][0]),
                    canonical: CanonicalVa(controller.commands().callback()),
                    len: 1,
                    role: PointerRole::Function,
                },
                IdentityBinding {
                    native: UserVa(targets[index][1]),
                    canonical: CanonicalVa(controller.periodic().callback()),
                    len: 1,
                    role: PointerRole::Function,
                },
            ]
        })
        .collect()
}

fn synthetic() -> ExecutableData {
    // Invented PE, unrelated native table/target numbers, and zero-valued
    // constructor inputs. No canonical vtable span exists in this view.
    let mut bytes = vec![0; 0x2400];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x900000);
    for (at, value) in [
        (0xc0, 0x2000),
        (0xc4, 0x1000),
        (0xc8, 0x2000),
        (0xcc, 0x400),
    ] {
        put(&mut bytes, at, value);
    }
    for (at, targets) in [(0x500, [0x901220, 0x901260]), (0x520, [0x9012a0, 0x9012e0])] {
        put(&mut bytes, at + 4, targets[0]);
        put(&mut bytes, at + 8, targets[1]);
    }
    let bindings = [
        (0x525040, 4, 0x600),
        (0x541c80, 32, 0x620),
        (0x53edb8, 0x104, 0x700),
        (0x53fa18, 0x108, 0x900),
        (0x540570, 0x108, 0xb00),
        (0x5397ac, 720, 0xd00),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (address, len, offset))| Binding {
        schema: Schema {
            id: SchemaId(index as u16),
            span: CanonicalSpan {
                start: CanonicalVa(address),
                len,
            },
            kind: SchemaKind::Bytes,
        },
        source: BindingSource::Raw(SourceSpan {
            offset: FileOffset(offset),
            len: len as usize,
        }),
    })
    .collect();
    let data = ExecutableData::resolve(
        bytes,
        Resolution::new(
            bindings,
            identities(
                [0x901100, 0x901120],
                [[0x901220, 0x901260], [0x9012a0, 0x9012e0]],
            ),
        )
        .unwrap(),
    )
    .unwrap();
    let named = crate::game_data::testing::authored_ai_reset(&data.view()).unwrap();
    assert!(data.named_data.set(Ok(named)).is_ok());
    data
}

fn construct(image: &crate::pe::PeImage<'_>, kind: i32) -> Player {
    let mut player = Player {
        reference: 0x100000 + kind as u32 * 0x10000,
        bytes: vec![0xa5; if kind == 0 { 0x224 } else { 0x1e50 }],
        auxiliaries: vec![],
    };
    let mut registry = RandomRegistry {
        process: [7, 0x343fd, 0x269ec3],
        head: 0,
        tail: 0,
    };
    let mut reset = 0;
    let mut next = player.reference + 0x3000;
    crate::player_constructor::Construction {
        image,
        registry: &mut registry,
        global_reset: &mut reset,
        allocate: &mut || {
            next += 0x100;
            Ok(Some(Auxiliary {
                reference: next,
                bytes: [0; 48],
            }))
        },
        link_tail: &mut |_, _| Ok(()),
    }
    .initialize(&mut player, kind)
    .unwrap();
    player
}

#[test]
fn moved_native_identities_construct_and_dispatch_engine_handlers() {
    let data = synthetic();
    let image = data.view();
    let mut manager = Manager::initialize([0; 40]);
    for (kind, native) in [(0, 0x901100), (1, 0x901120), (2, 0x901120)] {
        let controller = Controller::from_native(&data, UserVa(native)).unwrap();
        let mut player = construct(&image, kind);
        assert_eq!(Controller::from_record(&player.bytes).unwrap(), controller);
        assert_eq!(word(&player.bytes, 0), controller.vtable());
        assert_ne!(word(&player.bytes, 0), native);
        put(&mut player.bytes, 0x154, kind as u32);
        manager.players.push(player);
    }
    let mut seen = vec![];
    crate::player_tick::advance(
        &mut manager,
        &mut crate::player_tick::Controls {
            network_enabled: false,
            network_override: false,
            current_player: 0,
        },
        &image,
        |event, _, _| {
            if let crate::player_tick::Event::Controller { controller, .. } = event {
                seen.push(controller);
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, [Controller::Human, Controller::Ai, Controller::Ai]);

    crate::player_tick::advance_human(&mut manager.players[0], |_| panic!("empty human queue"))
        .unwrap();
    for player in &mut manager.players[1..] {
        // Keep the outer controller's normal scheduling; suppress only the
        // decision branch so this test isolates the final virtual+4 callback.
        player.bytes[0x1df8] = 1;
        let mut calls = vec![];
        crate::ai_tick::advance(
            player,
            &mut [],
            &mut crate::ai_tick::Controls {
                normal_tick: 0,
                day_tick: 0,
                event_gate: false,
            },
            &image,
            |call, _, _, _| {
                calls.push(call.address);
                Ok(0)
            },
        )
        .unwrap();
        assert_eq!(calls, [0x466fa0, ControllerHandler::AiCommands.callback()]);
    }
    assert_eq!(
        ControllerHandler::from_native(&data, UserVa(0x9012a0)).unwrap(),
        ControllerHandler::AiCommands
    );
    assert!(Controller::from_native(&data, UserVa(0x901101)).is_err());
    assert!(ControllerHandler::from_native(&data, UserVa(0x9012a1)).is_err());
    assert!(Controller::from_record(&[0; 4]).is_err());
}

#[test]
fn callback_mutations_choose_the_next_live_controller_role() {
    let data = synthetic();
    let mut manager = Manager::initialize([0; 40]);
    for (reference, role) in [(1, Controller::Human), (2, Controller::Ai)] {
        let mut bytes = vec![0; 0x224];
        put(&mut bytes, 0, role.vtable());
        bytes[0x10] = 1;
        manager.players.push(Player {
            reference,
            bytes,
            auxiliaries: vec![],
        });
    }
    let mut seen = vec![];
    crate::player_tick::advance(
        &mut manager,
        &mut crate::player_tick::Controls {
            network_enabled: false,
            network_override: false,
            current_player: 0,
        },
        &data.view(),
        |event, manager, _| {
            if let crate::player_tick::Event::Controller { player, controller } = event {
                seen.push((player, controller));
                if player == 1 {
                    put(&mut manager.players[1].bytes, 0, Controller::Human.vtable());
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, [(1, Controller::Human), (2, Controller::Human)]);
}

#[test]
#[ignore = "requires genuine 1.3 and 1.4 executables (EXE_V13 and EXE fixtures)"]
fn original_controller_identities_v13_and_v14() {
    for (fixture, vtables, targets) in [
        (
            "EXE_V13",
            [0x523df4, 0x523c78],
            [[0x48b840, 0x48bd10], [0x468e30, 0x4668c0]],
        ),
        (
            "EXE",
            [0x525e04, 0x525c88],
            [[0x48bc70, 0x48c140], [0x469210, 0x466ca0]],
        ),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        for (index, &vtable) in vtables.iter().enumerate() {
            let slots = raw.at(UserVa(vtable + 4), 8).unwrap();
            assert_eq!(
                [word(slots, 0), word(slots, 4)],
                targets[index],
                "{fixture}"
            );
        }
        let data = ExecutableData::resolve(
            bytes,
            Resolution::new(vec![], identities(vtables, targets)).unwrap(),
        )
        .unwrap();
        for (index, controller) in [Controller::Human, Controller::Ai].into_iter().enumerate() {
            assert_eq!(
                Controller::from_native(&data, UserVa(vtables[index])).unwrap(),
                controller
            );
            for (native, expected) in targets[index]
                .into_iter()
                .zip([controller.commands(), controller.periodic()])
            {
                assert_eq!(
                    ControllerHandler::from_native(&data, UserVa(native)).unwrap(),
                    expected
                );
            }
        }
    }
}

#[test]
fn native_roles_reject_conflicts_and_wrong_method_bindings() {
    let mut bindings = identities(
        [0x901100, 0x901100],
        [[0x901220, 0x901260], [0x9012a0, 0x9012e0]],
    );
    let data = synthetic();
    let bytes = data
        .raw()
        .file_at(SourceSpan {
            offset: FileOffset(0),
            len: 0x2400,
        })
        .unwrap()
        .to_vec();
    let resolver = ExecutableData::resolve(
        bytes.clone(),
        Resolution::new(vec![], bindings.clone()).unwrap(),
    )
    .unwrap();
    // Different typed roles must not turn one native object into two controllers.
    assert!(Controller::from_native(&resolver, UserVa(0x901100)).is_err());
    bindings[1].canonical = CanonicalVa(0x12345);
    let resolver =
        ExecutableData::resolve(bytes, Resolution::new(vec![], bindings).unwrap()).unwrap();
    assert!(ControllerHandler::from_native(&resolver, UserVa(0x901220)).is_err());
}

#[test]
fn v14_record_and_save_runtime_bytes_remain_canonical() {
    let data = synthetic();
    let mut bytes = vec![0; 0x50400];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    for (at, value) in [
        (0xc0, 0x50000),
        (0xc4, 0x100000),
        (0xc8, 0x50000),
        (0xcc, 0x400),
    ] {
        put(&mut bytes, at, value);
    }
    let legacy = crate::pe::PeImage::parse(&bytes).unwrap();
    let named = crate::game_data::testing::authored_ai_reset(&legacy).unwrap();
    let legacy = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for kind in 0..=2 {
        let old = construct(&legacy, kind);
        let mut adapted = construct(&data.view(), kind);
        assert_eq!(old.bytes, adapted.bytes);
        assert_eq!(
            word(&adapted.bytes, 0),
            if kind == 0 { 0x525e04 } else { 0x525c88 }
        );
        // Original tag 0x40 writes runtime+4..+1bc. V2 also writes the
        // complete allocation including the marker. Compare both representations.
        assert_eq!(&old.bytes[4..444], &adapted.bytes[4..444]);
        for auction in [false, true] {
            crate::session_save::restore_player_runtime(&mut adapted, &old.bytes, auction).unwrap();
            assert_eq!(adapted.bytes, old.bytes);
            assert_eq!(
                Controller::from_record(&adapted.bytes).unwrap(),
                if kind == 0 {
                    Controller::Human
                } else {
                    Controller::Ai
                }
            );
        }
        assert_eq!(old.auxiliaries.len(), adapted.auxiliaries.len());
        for (old, adapted) in old.auxiliaries.iter().zip(&adapted.auxiliaries) {
            assert_eq!(old.reference, adapted.reference);
            assert_eq!(old.bytes, adapted.bytes);
        }
    }
}

#[test]
fn ai_final_dispatch_rereads_the_role_after_callbacks() {
    let data = synthetic();
    let mut player = construct(&data.view(), 1);
    player.bytes[0x1df8] = 1;
    let mut calls = vec![];
    crate::ai_tick::advance(
        &mut player,
        &mut [],
        &mut crate::ai_tick::Controls {
            normal_tick: 0,
            day_tick: 0,
            event_gate: false,
        },
        &data.view(),
        |call, player, _, _| {
            calls.push(call.address);
            if call.address == 0x466fa0 {
                put(&mut player.bytes, 0, Controller::Human.vtable());
            }
            Ok(0)
        },
    )
    .unwrap();
    assert_eq!(
        calls,
        [0x466fa0, ControllerHandler::HumanCommands.callback()]
    );
}

#[test]
fn base_player_dispatch_preserves_abstract_callback_and_live_ui_mutations() {
    let data = synthetic();
    let named = crate::game_data::test_support::session_defaults();
    let image = crate::pe::PeImage::with_game_data(data.raw().file_bytes(), &named).unwrap();
    let mut manager = Manager::initialize([0; 40]);
    let mut bytes = vec![0; 0x224];
    put(&mut bytes, 0, 0x525dc8);
    put(&mut bytes, 0x1c0, 20f32.to_bits());
    bytes[0x10] = 1;
    manager.players.push(Player {
        reference: 1,
        bytes,
        auxiliaries: vec![],
    });
    let mut trace = vec![];
    crate::player_tick::advance(
        &mut manager,
        &mut crate::player_tick::Controls {
            network_enabled: false,
            network_override: false,
            current_player: 1,
        },
        &image,
        |event, manager, _| {
            match event {
                crate::player_tick::Event::Controller { controller, .. } => {
                    assert_eq!(controller, Controller::Base);
                    trace.push(controller.periodic().callback());
                    put(&mut manager.players[0].bytes, 4, (-3f32).to_bits());
                }
                crate::player_tick::Event::Ui { address, .. } => {
                    trace.push(address);
                    // The final cash snapshot must reflect UI callback effects.
                    put(&mut manager.players[0].bytes, 4, 7f32.to_bits());
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        trace,
        [
            0x50ea4f, 0x43be20, 0x429af0, 0x429820, 0x429820, 0x429a60, 0x4298b0
        ]
    );
    assert_eq!(word(&manager.players[0].bytes, 0x1c0), 7f32.to_bits());
}
