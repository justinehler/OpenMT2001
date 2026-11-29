use super::*;
use crate::{
    camera::{
        bank::Bank,
        script_api::{Paths, Request},
    },
    level_script::Hooks,
};
use std::sync::{Arc, Mutex};

type State = Arc<Mutex<(Bank, Paths, Vec<Request>)>>;
fn vm() -> (Runtime, crate::session::Hooks, State) {
    let mut runtime = Runtime::new().unwrap();
    register(&mut runtime).unwrap();
    let state = Arc::new(Mutex::new((
        Bank::loader_zero_storage(),
        Paths::default(),
        Vec::new(),
    )));
    let owner = state.clone();
    let mut hooks = crate::session::Hooks::new();
    hooks.script_camera = Some(Box::new(move |request| {
        let mut state = owner.lock().unwrap();
        state.2.push(request.clone());
        if let Request::ActorPosition { actor, component } = request {
            assert_eq!(actor, -1);
            return Ok(Some([11.25, -3.5, 9.][component]));
        }
        if matches!(request, Request::Mode { .. } | Request::View(_)) {
            return Ok(None);
        }
        let (bank, paths, _) = &mut *state;
        paths.apply(bank, request)
    }));
    (runtime, hooks, state)
}
pub(super) fn invoke(
    hooks: &mut crate::session::Hooks,
    id: u32,
    args: &[Value],
) -> Result<Option<f64>, String> {
    match id {
        701 => {
            hooks.camera_mode(args)?;
            Ok(None)
        }
        787 | 788 => {
            hooks.camera_view(id == 788)?;
            Ok(None)
        }
        700 => {
            hooks.command(Command::ResultFlyby, args)?;
            Ok(None)
        }
        _ => handle(id, args, hooks),
    }
}
#[test]
fn fixed_signatures_coerce_in_lua_then_store_native_widths() {
    let (mut runtime, mut hooks, state) = vm();
    runtime
        .execute(
            "camera conversions",
            br#"
        Camera.SetPositionPath('16777217', nil, {}, function() end, '5',6,7,8,9,10,11,12,999)
        Camera.SetLookatPath('1',2,3)
        Camera.BezCalcPosition('0.25', {})
        Camera.BezCalcLookat(nil)
        Camera.x='16777217'; Camera.y=nil; Camera.z={}
        Camera.lx='-2.5'; Camera.ly=3; Camera.lz=4
        Camera.inertiavalue=4294967295
        Camera.posinertia='-0.5'; Camera.targinertia='bad'
        X=Camera.x; Y=Camera.y; Z=Camera.z; LX=Camera.lx; LY=Camera.ly; LZ=Camera.lz
        I=Camera.inertiavalue; P=Camera.posinertia; T=Camera.targinertia
        Camera.SetFlybyMode('route', 'ignored')
        Camera.SetCityView({},1); Camera.SetPlanView('ignored')
    "#,
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    for (name, expected) in [
        ("X", 16777216.),
        ("Y", 0.),
        ("Z", 0.),
        ("LX", -2.5),
        ("LY", 3.),
        ("LZ", 4.),
        ("I", -1.),
        ("P", 1.),
        ("T", 0.),
    ] {
        assert_eq!(runtime.number(name).unwrap(), Some(expected), "{name}");
    }
    let state = state.lock().unwrap();
    assert_eq!(
        state.2[0],
        Request::SetPositionPath(
            [16777216., 0., 0., 0., 5., 6., 7., 8., 9., 10., 11., 12.].map(f32::to_bits)
        )
    );
    assert_eq!(
        state.2[1],
        Request::SetLookatPath([1., 2., 3., 0., 0., 0., 0., 0., 0., 0., 0., 0.].map(f32::to_bits))
    );
    assert_eq!(state.2[2], Request::CalculatePosition(0.25f32.to_bits()));
    assert_eq!(state.2[3], Request::CalculateLookat(0));
    assert_eq!(hooks.commands[0].1, [Value::Bytes(b"route".to_vec())]);
}
#[test]
fn actor_query_returns_exactly_three_values_in_lookup_order() {
    let (mut runtime, mut hooks, state) = vm();
    runtime
        .execute(
            "actor tuple",
            b"X,Y,Z,W=Camera.GetActorPosition('4294967295.75',{},99)",
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    for (name, expected) in [
        ("X", Some(11.25)),
        ("Y", Some(-3.5)),
        ("Z", Some(9.)),
        ("W", None),
    ] {
        assert_eq!(runtime.number(name).unwrap(), expected);
    }
    assert_eq!(
        state.lock().unwrap().2,
        (0..3)
            .map(|component| Request::ActorPosition {
                actor: -1,
                component
            })
            .collect::<Vec<_>>()
    );
}
#[test]
fn bezier_updates_requested_vectors_and_extrapolates() {
    let (mut runtime, mut hooks, state) = vm();
    runtime.execute("paths", b"Camera.SetPositionPath(0,1,2, 1,2,3, 2,3,4, 3,4,5); Camera.SetLookatPath(3,6,9, 3,6,9, 3,6,9, 3,6,9); Camera.BezCalcPosition(2); Camera.BezCalcLookat(0.5); X=Camera.x; Y=Camera.y; Z=Camera.z; LX=Camera.lx; LY=Camera.ly; LZ=Camera.lz", &mut |id,args| invoke(&mut hooks,id,args)).unwrap();
    for (name, expected) in [
        ("X", 6.),
        ("Y", 7.),
        ("Z", 8.),
        ("LX", 3.),
        ("LY", 6.),
        ("LZ", 9.),
    ] {
        assert_eq!(runtime.number(name).unwrap(), Some(expected));
    }
    let state = state.lock().unwrap();
    assert_eq!(&state.0.primary()[4..0x34], &[0; 48]);
    assert_eq!(state.0.secondary(), &[0; 196]);
}
#[test]
fn tutorial_raw_aliases_and_result_adapter_remain_callable() {
    let (mut runtime, mut hooks, _) = vm();
    runtime
        .register_coerced("TutorialSetCameraMode", 728, "nn")
        .unwrap();
    runtime
        .alias_function("Camera", "SetMode", "TutorialSetCameraMode")
        .unwrap();
    runtime
        .execute(
            "tutorial alias",
            b"Camera.SetMode(12,7)",
            &mut |id, args| {
                assert_eq!(id, 728);
                assert_eq!(args, [Value::Number(12.), Value::Number(7.)]);
                Ok(None)
            },
        )
        .unwrap();
    runtime
        .alias_function("Camera", "SetMode", "C_ResultCameraMode")
        .unwrap();
    hooks.script_camera_result = true;
    runtime
        .execute("result adapter", b"Camera.SetMode(3)", &mut |id, args| {
            invoke(&mut hooks, id, args)
        })
        .unwrap();
    assert!(matches!(hooks.commands[0].0, Command::ResultCameraMode));
    assert_eq!(hooks.commands[0].1, [Value::Number(3.)]);
}
#[test]
#[ignore = "requires original SCRIPTS fixture"]
fn shipped_auction_camera_script_runs_without_lua_error() {
    let (mut runtime, mut hooks, _) = vm();
    let path = crate::fixtures::path("SCRIPTS").join("DEFAULT/auctioncamera.lua");
    let source = std::fs::read(path).unwrap();
    hooks.script_camera = Some(Box::new({
        let mut bank = Bank::loader_zero_storage();
        let mut paths = Paths::default();
        move |request| match request {
            Request::ActorPosition { .. } => Ok(Some(0.)),
            Request::Mode { .. } | Request::View(_) => Ok(None),
            request => paths.apply(&mut bank, request),
        }
    }));
    runtime
        .execute("auction camera", &source, &mut |id, args| {
            invoke(&mut hooks, id, args)
        })
        .unwrap();
    runtime.set_number("FALSE", 0.).unwrap();
    runtime
        .call(
            "EVENTINITIALISE_AuctionIntroCamera",
            &[],
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    runtime
        .execute(
            "path branches",
            b"firsttime=1; LUA_AuctionIntro1(); firsttime=1; LUA_AuctionIntro2()",
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    runtime
        .call("EVENT_AuctionIntroCamera", &[], &mut |id, args| {
            invoke(&mut hooks, id, args)
        })
        .unwrap();
}

#[test]
fn missing_scene_preserves_defined_argument_suffix_and_rejects_invalid_stack() {
    let mut runtime = Runtime::new().unwrap();
    register(&mut runtime).unwrap();
    let mut hooks = crate::session::Hooks::new();
    runtime
        .execute(
            "no scene",
            b"X,Y,Z,W=Camera.GetActorPosition(7,8,9,10)",
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    for (name, value) in [
        ("X", Some(8.)),
        ("Y", Some(9.)),
        ("Z", Some(10.)),
        ("W", None),
    ] {
        assert_eq!(runtime.number(name).unwrap(), value);
    }
    let error = runtime
        .execute(
            "invalid original stack",
            b"Camera.GetActorPosition(0)",
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap_err();
    assert!(error.contains("invalid Lua stack"), "{error}");
    runtime
        .execute(
            "later valid call",
            b"Camera.x=12; X=Camera.x",
            &mut |id, args| invoke(&mut hooks, id, args),
        )
        .unwrap();
    assert_eq!(runtime.number("X").unwrap(), Some(12.));
}

#[test]
#[ignore = "requires original EXE fixture"]
fn headless_initial_camera_paths_come_from_the_executable() {
    let executable = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = crate::pe::PeImage::parse(&executable).unwrap();
    let mut runtime = Runtime::new().unwrap();
    register(&mut runtime).unwrap();
    let mut hooks = crate::session::Hooks::new();
    hooks.load_script_camera_paths(&image).unwrap();
    runtime.execute("initial curves without a window", b"Camera.BezCalcPosition(0); Camera.BezCalcLookat(0); X=Camera.x; Y=Camera.y; Z=Camera.z; LX=Camera.lx; LY=Camera.ly; LZ=Camera.lz",&mut |id,args| invoke(&mut hooks,id,args)).unwrap();
    for (address, names) in [(0x551dc8, ["X", "Y", "Z"]), (0x551df8, ["LX", "LY", "LZ"])] {
        for (name, bytes) in names
            .into_iter()
            .zip(image.at(address, 12).unwrap().chunks_exact(4))
        {
            assert_eq!(
                runtime.number(name).unwrap(),
                Some(f64::from(f32::from_le_bytes(bytes.try_into().unwrap())))
            );
        }
    }
}
