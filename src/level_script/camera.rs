//! Original Camera registration and retained level-VM adapters.
use super::{Command, Runtime, Value};

pub fn register(vm: &mut Runtime) -> Result<(), String> {
    vm.register_number_properties("Camera", 780)?;
    for (member, id, shape) in [
        ("SetPositionPath", 782, "nnnnnnnnnnnn"), // 4d9f40
        ("SetLookatPath", 783, "nnnnnnnnnnnn"),   // 4d9f70
        ("BezCalcPosition", 784, "n"),            // 4d9ea0
        ("BezCalcLookat", 785, "n"),              // 4d9ef0
        ("SetPlanView", 788, ""),                 // 4da030
        ("SetCityView", 787, ""),                 // 4da060
        ("SetFlybyMode", 700, "s"),               // 4da040: first argument
    ] {
        let function = format!("C_Camera{member}");
        vm.register_coerced(&function, id, shape)?;
        vm.alias_function("Camera", member, &function)?;
    }
    vm.register_number_results("C_CameraActorPosition", 786, 3)?;
    vm.alias_function("Camera", "GetActorPosition", "C_CameraActorPosition")?;
    for (name, value) in [
        ("BLOCKCAM", 12),
        ("ORBITCAM", 15),
        ("FREECAM", 6),
        ("DISTRICTCAM", 11),
        ("BUILDINGCAM", 13),
        ("FIXEDCAM", 3),
        ("ORIENTAL_DISTRICT", 1),
        ("KENTUCKY_DISTRICT", 2),
        ("TENNESSEE_DISTRICT", 3),
        ("PACIFIC_DISTRICT", 4),
        ("STATES_DISTRICT", 5),
        ("VENTNOR_DISTRICT", 6),
        ("BOARDWALK_DISTRICT", 7),
        ("BALTIC_DISTRICT", 8),
        ("DOCKS_DISTRICT", 9),
    ] {
        vm.set_number(name, f64::from(value))?;
    }
    // 4d9d40 reads both arguments. Retain the descriptor instead of dropping
    // it at the result-only adapter before ordinary level events can select it.
    vm.register_coerced("C_ResultCameraMode", 701, "nn")?;
    vm.alias_function("Camera", "SetMode", "C_ResultCameraMode")
}

pub fn command(arguments: &[Value]) -> Result<(Command, &[Value]), String> {
    let [Value::Number(mode), Value::Number(_)] = arguments else {
        return Err("Camera.SetMode requires its coerced mode and target".into());
    };
    if matches!(crate::economy::ftol_low_word(*mode), 11 | 12 | 13 | 15) {
        // The presentation owner already sends this through ordinary block
        // selection, including the selected block and its information panel.
        Ok((Command::TutorialCameraMode, arguments))
    } else {
        // Preserve the result-sequence adapter's one-argument contract.
        Ok((Command::ResultCameraMode, &arguments[..1]))
    }
}

/// Convert after Lua's own tonumber, matching the native FTOL/FSTP stores.
/// Three actor components remain separate calls, as at 4d9fa0.
pub fn handle(
    id: u32,
    args: &[Value],
    hooks: &mut impl super::Hooks,
) -> Result<Option<f64>, String> {
    use crate::camera::script_api::{Property, Request};
    let number = |index| match args.get(index) {
        Some(Value::Number(value)) => Ok(*value),
        _ => Err("Camera binding requires coerced numeric arguments".to_owned()),
    };
    let request = match id {
        780 | 781 => {
            let Some(Value::Bytes(key)) = args.first() else {
                return Ok(None);
            };
            let Some(property) = Property::named(key) else {
                return Ok(None);
            };
            if id == 780 {
                Request::Get(property)
            } else {
                Request::Set(property, property.encode(number(1)?))
            }
        }
        782 | 783 => {
            let mut path = [0; 12];
            for (i, word) in path.iter_mut().enumerate() {
                *word = (number(i)? as f32).to_bits();
            }
            if id == 782 {
                Request::SetPositionPath(path)
            } else {
                Request::SetLookatPath(path)
            }
        }
        784 => Request::CalculatePosition((number(0)? as f32).to_bits()),
        785 => Request::CalculateLookat((number(0)? as f32).to_bits()),
        786 => Request::ActorPosition {
            actor: crate::economy::ftol_low_word(number(0)?),
            component: number(1)? as usize,
        },
        _ => return Err("unknown Camera binding".into()),
    };
    hooks.camera(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_level_mode_keeps_block_target_and_result_contract() {
        let mut vm = Runtime::new().unwrap();
        vm.execute("Camera table", b"Camera={}", &mut |_, _| unreachable!())
            .unwrap();
        register(&mut vm).unwrap();
        vm.execute(
            "ordinary level event",
            b"function EVENT_Level() Camera.SetMode(12, 7) end",
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        let mut calls = Vec::new();
        let mut handler = |id, args: &[Value]| {
            assert_eq!(id, 701);
            let (command, args) = command(args)?;
            calls.push((command, args.to_vec()));
            Ok(None)
        };
        vm.call("EVENT_Level", &[0.], &mut handler).unwrap();
        vm.execute("result camera", b"Camera.SetMode(3)", &mut handler)
            .unwrap();
        assert!(matches!(calls[0].0, Command::TutorialCameraMode));
        assert_eq!(calls[0].1, [Value::Number(12.), Value::Number(7.)]);
        assert!(matches!(calls[1].0, Command::ResultCameraMode));
        assert_eq!(calls[1].1, [Value::Number(3.)]);
    }
}

#[cfg(test)]
#[path = "camera/tests.rs"]
mod api_tests;
