// Synthetic level VM -> Bindings::handle -> Session hooks -> production camera
// request service -> the exact owner sampler consumed by city/auction rendering.
use super::*;
use openmt2001::{level_startup, lua4, pe::PeImage};
use std::sync::{Arc, Mutex};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn image_bytes() -> Vec<u8> {
    let mut bytes = vec![0; 0x200200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&4u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    // Structural readers distinguish code, numeric tables, callback stubs,
    // and writable VM/name data. All four sections are invented.
    for (at, rva, size, raw, flags) in [
        (0xb8, 0, 0x120000, 0x200, 0x60000020),
        (0xe0, 0x120000, 0xa0000, 0x120200, 0xc0000040),
        (0x108, 0x1c0000, 0x10000, 0x1c0200, 0x60000020),
        (0x130, 0x1d0000, 0x30000, 0x1d0200, 0xc0000040),
    ] {
        put(&mut bytes, at + 8, size);
        put(&mut bytes, at + 12, rva);
        put(&mut bytes, at + 16, size);
        put(&mut bytes, at + 20, raw);
        put(&mut bytes, at + 36, flags);
    }
    for y in 1..4 {
        for x in 1..3 {
            bytes[0x1368b8 + y * 113 + x] = b'+';
        }
    }
    openmt2001::executable::world::testing::write_catalogs(&mut bytes, 0x1e4000, 0x1e6000);
    // Authored names and inert instruction shapes for registration readers.
    // No original executable bytes or strings are fixtures.
    let offset = |address: u32| (address - 0x400000 + 0x200) as usize;
    // Authored numeric-binder roles, one instruction at a time: keep the
    // receiver in ESI, widen the stack float for the VM, call two helpers
    // with the VM pointer, and restore the caller's stack.
    // The fixture instructions are decoded only; no machine code executes.
    let call = |binder: &mut Vec<u8>, target: u32| {
        binder.push(0xe8);
        let end = 0x4d64a0 + binder.len() as u32 + 4;
        binder.extend_from_slice(&target.wrapping_sub(end).to_le_bytes());
    };
    let mut binder = Vec::new();
    binder.push(0x56); // push esi
    binder.push(0x53); // push ebx
    binder.extend([0x8b, 0xf1]); // mov esi, ecx
    binder.extend([0xd9, 0x44, 0x24, 12]); // fld dword [esp+12]
    binder.extend([0x83, 0xec, 16]); // sub esp, 16
    binder.push(0x90); // nop
    binder.extend([0xdd, 0x1c, 0x24]); // fstp qword [esp]
    binder.extend([0x8b, 0x16]); // mov edx, [esi]
    binder.push(0x52); // push edx
    call(&mut binder, 0x4d6500);
    binder.push(0x90); // nop
    binder.extend([0x8b, 0x06]); // mov eax, [esi]
    binder.push(0x50); // push eax
    binder.push(0x51); // push ecx
    call(&mut binder, 0x4d6510);
    binder.extend([0x83, 0xc4, 28]); // add esp, 28
    binder.push(0x5b); // pop ebx
    binder.push(0x5e); // pop esi
    binder.extend([0xc2, 8, 0]); // ret 8
    bytes[offset(0x4d64a0)..offset(0x4d64a0) + binder.len()].copy_from_slice(&binder);
    for id in 0..33u32 {
        let code = 0x5c0000 + id * 8;
        let name = 0x5d0000 + id * 64;
        put(&mut bytes, offset(0x4706e0 + id * 4), code);
        bytes[offset(code)] = 0xb8;
        put(&mut bytes, offset(code + 1), name);
        bytes[offset(code + 5)] = 0xc3;
        let text = format!("Commodity{id}");
        bytes[offset(name)..offset(name) + text.len()].copy_from_slice(text.as_bytes());
    }
    let mut address = 0x4d90a2;
    for id in 0..45u32 {
        let name = 0x5d1000 + id * 64;
        bytes[offset(address)] = 0x68;
        put(&mut bytes, offset(address + 1), name);
        bytes[offset(address + 5)] = 0x68;
        put(&mut bytes, offset(address + 6), (id as f32).to_bits());
        bytes[offset(address + 10)..offset(address + 16)]
            .copy_from_slice(&[0xb9, 0, 0, 0x5e, 0, 0xe8]);
        put(
            &mut bytes,
            offset(address + 16),
            0x4d64a0u32.wrapping_sub(address + 20),
        );
        let text = format!("Business{id}");
        bytes[offset(name)..offset(name) + text.len()].copy_from_slice(text.as_bytes());
        address += 20;
    }
    for (count, base, names) in [(52u32, 0x4d8254u32, 0x5d2000u32), (97, 0x4dc6f5, 0x5d3000)] {
        if count == 97 {
            // The language family follows a function binding on the same VM
            // receiver, switches binders, then terminates at RET.
            let at = base - 20;
            let name = 0x5d4f00;
            bytes[offset(at)] = 0x68;
            put(&mut bytes, offset(at + 1), name);
            bytes[offset(at + 5)] = 0x68;
            put(&mut bytes, offset(at + 6), 0x5c1000);
            bytes[offset(at + 10)..offset(at + 16)].copy_from_slice(&[0xb9, 0, 0, 0x5e, 0, 0xe8]);
            put(
                &mut bytes,
                offset(at + 16),
                0x5c1100u32.wrapping_sub(at + 20),
            );
            bytes[offset(0x5c1000)] = 0xc3;
            bytes[offset(0x5c1100)] = 0xc3;
            let text = b"InventedCallback";
            bytes[offset(name)..offset(name) + text.len()].copy_from_slice(text);
        }
        let mut address = base;
        for id in 0..count {
            let short = count == 52 && id == 0;
            let size = if short { 17 } else { 20 };
            let mov = if short { 7 } else { 10 };
            let name = names + id * 64;
            bytes[offset(address)] = 0x68;
            put(&mut bytes, offset(address + 1), name);
            bytes[offset(address + 5)] = if short { 0x6a } else { 0x68 };
            if !short {
                put(&mut bytes, offset(address + 6), (id as f32).to_bits());
            }
            bytes[offset(address + mov)..offset(address + mov + 6)]
                .copy_from_slice(&[0xb9, 0, 0, 0x5e, 0, 0xe8]);
            put(
                &mut bytes,
                offset(address + mov + 6),
                0x4d64a0u32.wrapping_sub(address + size),
            );
            let text = format!("Constant{count}_{id}");
            bytes[offset(name)..offset(name) + text.len()].copy_from_slice(text.as_bytes());
            address += size;
        }
        if count == 97 {
            bytes[offset(address)] = 0xc3;
        }
    }
    synthetic_economy::complete_defaults(&mut bytes);
    openmt2001::executable::world::testing::write_city_inputs(&mut bytes, 0x1368b8);
    openmt2001::executable::resident_testing::add_inputs(&mut bytes);
    bytes
}

mod synthetic_economy {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_code.rs"
    ));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_defaults.rs"
    ));
}
struct Geometry;
impl openmt2001::building_pool::GeometryBinding for Geometry {
    fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
        Err("unexpected geometry".into())
    }
    fn model_height(&mut self, _: u32) -> Result<f32, String> {
        Err("unexpected geometry".into())
    }
}

#[test]
fn production_level_camera_dispatch_moves_city_and_auction_samples_and_reloads_fixed()
-> Result<(), String> {
    let _warnings = lua4::deny_warnings();
    let bytes = image_bytes();
    let named =
        openmt2001::game_data::test_support::session_defaults_for_image(&PeImage::parse(&bytes)?);
    let image = PeImage::with_game_data(&bytes, &named)?;
    let board = openmt2001::board::Board::from_v14(&image)?;
    let timetable = [
        "ADULT",
        "UNHOUSED",
        "SENIOR_CITIZENS",
        "CHILDREN_SCHOOL",
        "TEENAGER_UNI",
        "TOURIST",
    ]
    .map(|name| format!("Add_Daily_Objective 0 {name}\n"))
    .concat();
    let config = openmt2001::resident::Configuration::before_defaults("", &timetable, &image)?;
    let creation = openmt2001::startup_rng::Snapshot::from_seed(17)
        .resident_creation(openmt2001::resident::AuxiliaryPool::for_residents());
    let mut world = level_startup::World::fresh(&image, &board, config, creation)?;
    // Live reciprocal identity; numeric camera operands come from these pools,
    // never the displayed scene. The asset identity below is synthetic.
    world.ledgers.businesses[0][0x21c] = 1;
    world.ledgers.businesses[0][8..10].copy_from_slice(&0i16.to_le_bytes());
    world.buildings[0][0x3f] = 1;
    put(&mut world.buildings[0], 0x1c, 0);
    put(
        &mut world.buildings[0],
        0x40,
        openmt2001::building_geometry::V14_CATEGORY_BASE,
    );
    put(&mut world.buildings[0], 0x44, 0);
    put(&mut world.buildings[0], 0x0c, 18f32.to_bits());
    put(&mut world.buildings[0], 0x10, 28f32.to_bits());
    put(&mut world.categories[0], 0, 0);
    put(&mut world.categories[0], 0x15c, 0x591318);
    let epoch = world.topology.epoch();
    let mut scripts = level_startup::Scripts::new(&image)?;
    let models = std::array::from_fn(|_| openmt2001::economy::ResidentModelBinding {
        reference: 0,
        definition: [0; 0x74],
    });
    let context = world.script_context(
        &image,
        &models,
        level_startup::HostContext {
            precision: openmt2001::x87::Precision::Pc53,
            difficulty: 0,
            notifications: false,
            accounting_enabled: false,
            auxiliary_template: [0; 0x11c],
            category_base: 0x617628,
            building_base: 0x591318,
        },
    )?;
    let mut owner = Some(new_process_owner()?);
    let initial = Initial::prepare(None, None, super::tests::fresh())?;
    let (publisher, _reader) = openmt2001::save_menu::camera_source::channel(epoch);
    let producer = Producer::attach(&mut owner, publisher, &initial)?;
    let view = View {
        active: initial.active,
        strategic: false,
        normal_return: None,
    };
    let selection = crate::selection::Assets::descriptor_test_assets(
        vec![openmt2001::board::Block {
            id: 0,
            name: "Synthetic block".into(),
            text_id: 0,
            kind: 1,
            center: [20., 30.],
            size: [10., 10.],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }],
        [0; 116],
    );
    let shared = Arc::new(Mutex::new((producer, view)));
    let camera = shared.clone();
    let mut hooks = openmt2001::session::Hooks::new();
    hooks.script_camera = Some(Box::new(move |request| {
        let mut camera = camera.lock().map_err(|_| "camera test poisoned")?;
        let (producer, view) = &mut *camera;
        if let openmt2001::camera::script_api::Request::Building(live) = request {
            assert_eq!(live.selected_xz_words, [18f32.to_bits(), 28f32.to_bits()]);
            producer.event(
                view,
                Event::Actor {
                    selected: crate::selection::Hit {
                        category: 0,
                        building: Some(0),
                    },
                    auto_rotate: false,
                    origin: ActorOrigin::Tutorial,
                },
                Resolved::Actor(live),
                &selection,
            )?;
            return Ok(None);
        }
        script::apply(
            producer,
            view,
            request,
            &selection,
            super::tests::fresh().camera,
        )
    }));
    let mut execute = |source: &[u8]| {
        scripts
            .runtime
            .execute("ordinary camera event", source, &mut |id, args| {
                scripts.bindings.handle(
                    id,
                    args,
                    &mut world.script_state(&[]),
                    &mut scripts.events,
                    &context,
                    &mut Geometry,
                    &mut hooks,
                )
            })
    };
    execute(b"Camera.SetMode(FREECAM); Camera.x=80; Camera.y=40; Camera.z=100; Camera.lx=1; Camera.ly=2; Camera.lz=3; Camera.posinertia=0; Camera.targinertia=0")?;
    let idle = || {
        script::input(
            super::super::CameraCallbackInput {
                keys: [false; 4],
                drag: [0; 2],
                buttons: [false; 2],
            },
            false,
            50,
            false,
            false,
        )
    };
    let before =
        crate::auction_scene::Assets::camera_matrix_for_pose(initial.active.camera, [1280., 960.])?;
    {
        let mut shared = shared.lock().unwrap();
        let (producer, view) = &mut *shared;
        assert!(producer.raw_camera_enabled(false));
        producer.raw_central(idle())?;
        producer.sample_camera(&mut view.active.camera, 0.5)?;
        assert_eq!(view.active.camera.eye, [80., 40., 100.]);
        assert_eq!(view.active.camera.target, [1., 2., 3.]);
        assert_ne!(
            crate::auction_scene::Assets::camera_matrix_for_pose(
                view.active.camera,
                [1280., 960.]
            )?,
            before
        );
        producer.commit(view.active.camera, 0)?;
    }
    execute(b"Camera.SetPositionPath(0,20,30, 0,20,30, 0,20,30, 0,20,30); Camera.BezCalcPosition(0.5); Camera.inertiavalue=4; Camera.posinertia=1; Camera.SetMode(FIXEDCAM)")?;
    {
        let mut shared = shared.lock().unwrap();
        let (producer, view) = &mut *shared;
        producer.raw_central(idle())?;
        producer.sample_camera(&mut view.active.camera, 0.)?;
        assert_eq!(view.active.camera.eye, [60., 35., 82.5]);
        producer.commit(view.active.camera, 0)?;
        let saved = producer.capture();
        for metadata in [Some(0), None] {
            let reloaded = Initial::prepare(Some(saved), metadata, super::tests::fresh())?;
            let mut next_owner = Some(new_process_owner()?);
            let (publisher, _) = openmt2001::save_menu::camera_source::channel(epoch);
            let loaded = Producer::attach(&mut next_owner, publisher, &reloaded)?;
            assert_eq!(loaded.kind(), 3);
            assert_eq!(loaded.capture(), saved);
            assert_eq!(reloaded.active.camera.eye, view.active.camera.eye);
        }
    }
    execute(b"Camera.SetMode(DISTRICTCAM, 1)")?;
    {
        let mut shared = shared.lock().unwrap();
        let (producer, view) = &mut *shared;
        assert_eq!(producer.kind(), 11);
        producer.raw_central(idle())?;
        producer.sample_camera(&mut view.active.camera, 0.)?;
        let state = openmt2001::camera::primary::Primary::decode(producer.capture().records()[0])
            .map_err(str::to_owned)?
            .view();
        assert_eq!(state.desired[1], [20., 0., 30.]);
        assert_eq!(state.desired[0][1], 200.);
        assert!((state.desired[0][2] + 70.).abs() < 0.0001);
        producer.commit(view.active.camera, 0)?;
    }
    execute(b"Camera.SetMode(ORBITCAM, 0)")?;
    {
        let mut shared = shared.lock().unwrap();
        let (producer, view) = &mut *shared;
        assert_eq!(producer.kind(), 15);
        producer.raw_central(idle())?;
        producer.sample_camera(&mut view.active.camera, 0.)?;
        let first = producer.capture();
        let state = openmt2001::camera::primary::Primary::decode(first.records()[0])
            .map_err(str::to_owned)?
            .view();
        assert_eq!(state.desired[1], [20., 0., 30.]);
        assert_eq!(state.desired[0][1], 100.);
        assert!((state.desired[0][2] - 80.).abs() < 0.0001);
        producer.raw_central(idle())?;
        let next = producer.capture();
        assert_ne!(
            first.records()[0][0x34..0x40],
            next.records()[0][0x34..0x40]
        );
        producer.sample_camera(&mut view.active.camera, 0.)?;
        producer.commit(view.active.camera, 0)?;
    }
    // 0x4d9d40 finishes selection before 0x4da030 changes the view.
    execute(b"Camera.SetMode(BLOCKCAM, 0); Camera.SetPlanView()")?;
    {
        let camera = shared.lock().unwrap();
        assert!(camera.1.strategic);
        assert_eq!(camera.0.kind(), 4);
    }
    execute(b"Camera.SetCityView(); Camera.SetMode(BLOCKCAM, 0)")?;
    {
        let camera = shared.lock().unwrap();
        assert!(!camera.1.strategic);
        assert_eq!(camera.0.kind(), 12);
        assert_eq!(camera.1.active.selected.unwrap().category, 0);
    }
    execute(b"Camera.SetMode(BUILDINGCAM, 0); Camera.SetPlanView(); Camera.SetCityView(); Camera.SetMode(BUILDINGCAM, 0)")?;
    {
        let camera = shared.lock().unwrap();
        assert_eq!(camera.0.kind(), 13);
        assert_eq!(camera.1.active.selected.unwrap().building, Some(0));
    }
    drop(execute);
    assert!(
        hooks.commands.is_empty(),
        "camera effects must use one ordered transport"
    );
    Ok(())
}

#[test]
fn camera_selection_and_script_calls_share_the_ordered_inbox() {
    use openmt2001::{
        camera::script_api::{Property, Request},
        level_script::Hooks as _,
    };
    let mut hooks = openmt2001::session::Hooks::new();
    let (handler, mut inbox) =
        crate::live_host::camera_bridge::script_channel(91, Default::default());
    hooks.script_camera = Some(handler);
    let caller = std::thread::spawn(move || {
        hooks
            .camera_mode(&[lua4::Value::Number(12.), lua4::Value::Number(8.)])
            .unwrap();
        hooks.camera_view(true).unwrap();
        hooks
            .camera(Request::Set(Property::X, 42f32.to_bits()))
            .unwrap();
        assert_eq!(hooks.camera(Request::Get(Property::X)).unwrap(), Some(42.));
        assert!(
            hooks.commands.is_empty(),
            "selection must not escape into a later Status batch"
        );
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut observed = Vec::new();
    while !caller.is_finished() {
        assert!(std::time::Instant::now() < deadline, "camera queue stalled");
        inbox
            .try_script(|request| {
                let result = matches!(request, Request::Get(_)).then_some(42.);
                if !matches!(request, Request::Adopt(_)) {
                    observed.push(request);
                }
                Ok(result)
            })
            .unwrap();
        std::thread::yield_now();
    }
    caller.join().unwrap();
    assert_eq!(
        observed,
        vec![
            Request::Mode {
                mode: 12,
                target: 8
            },
            Request::View(3),
            Request::Set(Property::X, 42f32.to_bits()),
            Request::Get(Property::X),
        ]
    );
}
