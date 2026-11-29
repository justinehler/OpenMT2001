//! Shared Lua Random.ZeroTo binding and its caller-owned static stream.
use crate::lua4::{Runtime, Value};
use std::cell::RefCell;

pub(super) fn register(vm: &mut Runtime) -> Result<(), String> {
    vm.register_coerced("C_RandomZeroTo", 708, "L")?;
    vm.execute(
        "Random bindings",
        b"Random={ZeroTo=C_RandomZeroTo}",
        &mut |_, _| Err("unexpected Random registration callback".into()),
    )
}

pub(super) fn handle(owner: Option<&RefCell<&mut u32>>, args: &[Value]) -> Result<f64, String> {
    let owner = owner.ok_or("Random.ZeroTo requires its live script RNG owner")?;
    let mut state = owner
        .try_borrow_mut()
        .map_err(|_| "script RNG is already borrowed")?;
    zero_to(&mut state, args)
}

/// Original4db450: numeric upper bound is truncated by50e928, the separate
/// static RNG at93aee8 advances once, then signed division returns 0..upper.
/// Larger uses are bounded here because native `inc ecx` overflows at i32::MAX.
pub fn zero_to(state: &mut u32, args: &[Value]) -> Result<f64, String> {
    let [Value::Number(upper)] = args else {
        return Err("Random.ZeroTo requires one numeric upper bound".into());
    };
    if !upper.is_finite() || *upper < 0. || *upper >= i32::MAX as f64 {
        return Err("Random.ZeroTo upper bound leaves supported native range".into());
    }
    let divisor = (*upper as i32 + 1) as u32;
    *state = state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    let value = ((*state >> 16) & 0x7fff) % divisor;
    Ok(f64::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_native_static_stream() {
        // 4db450 uses node93aee8, not the process RNG. Check two consecutive
        // calls and the full saved LCG word so a reseed cannot masquerade as
        // an independent draw.
        let mut state = 0x1234_5678;
        assert_eq!(zero_to(&mut state, &[Value::Number(2.)]).unwrap(), 2.);
        assert_eq!(state, 0xb3e9_7b5b);
        assert_eq!(zero_to(&mut state, &[Value::Number(2.)]).unwrap(), 1.);
        assert_eq!(state, 0x5b3f_58b2);
    }

    #[test]
    fn ordinary_lua_initializers_catches_nested_and_scheduled_calls_share_owner() {
        let mut vm = Runtime::new().unwrap();
        register(&mut vm).unwrap();
        vm.register_event_triggers(7).unwrap();
        vm.register_script_loader("C_RunScript").unwrap();
        vm.script_buffer("nested.lua", b"nested=Random.ZeroTo('2.9')")
            .unwrap();
        let mut word = 0x1234_5678;
        let owner = RefCell::new(&mut word);
        let mut events = crate::script_events::Events::default();
        let mut callback = |id, args: &[Value], events: &mut crate::script_events::Events| match id
        {
            708 => handle(Some(&owner), args).map(Some),
            7 => Ok(Some(0.)),
            8 => {
                let [
                    Value::Number(reference),
                    Value::Number(delay),
                    Value::Number(argument),
                ] = args
                else {
                    panic!("unexpected trigger arguments")
                };
                events.append(crate::script_events::Event {
                    reference: *reference as u32,
                    remaining: *delay as u32,
                    argument: *argument as i32,
                });
                Ok(None)
            }
            _ => panic!("unexpected callback {id}"),
        };
        vm.execute(
            "ordinary level",
            br#"
            function EVENTINITIALISE_Level() initial=Random.ZeroTo(2) end
            function CATCHEVENT_Test() C_RunScript('nested.lua'); caught=Random.ZeroTo(0) end
            function EVENT_Later() scheduled=Random.ZeroTo(10); return 0 end
        "#,
            &mut |id, args| callback(id, args, &mut events),
        )
        .unwrap();
        vm.call("EVENTINITIALISE_Level", &[], &mut |id, args| {
            callback(id, args, &mut events)
        })
        .unwrap();
        assert_eq!(**owner.borrow(), 0xb3e9_7b5b);
        let reference = vm.reference_function("CATCHEVENT_Test").unwrap().unwrap();
        vm.call_reference(reference, 0, &mut |id, args| {
            callback(id, args, &mut events)
        })
        .unwrap();
        vm.release_reference(reference).unwrap();
        assert_eq!(**owner.borrow(), 0xcc0d_dcad);
        vm.execute(
            "admit event",
            b"C_TriggerEvent('Later',1,0)",
            &mut |id, args| callback(id, args, &mut events),
        )
        .unwrap();
        vm.tick_events(&mut events, &mut callback).unwrap();
        assert_eq!(**owner.borrow(), 0xe0a1_fcbc);
        for (key, value) in [
            ("initial", 2.),
            ("nested", 1.),
            ("caught", 0.),
            ("scheduled", 9.),
        ] {
            assert_eq!(vm.number(key).unwrap(), Some(value), "{key}");
        }
        assert!(events.pending().is_empty());
    }

    #[test]
    fn native_lua_conversion_and_inclusive_bounds_advance_even_for_zero() {
        let mut vm = Runtime::new().unwrap();
        register(&mut vm).unwrap();
        for (input, expected) in [
            ("'2.9'", 2.),
            ("0", 0.),
            ("nil", 0.),
            ("'bad'", 0.),
            ("{}", 0.),
            ("99,2.9", 2.),
        ] {
            let mut word = 0x1234_5678;
            let owner = RefCell::new(&mut word);
            vm.execute(
                "conversion",
                format!("draw=Random.ZeroTo({input})").as_bytes(),
                &mut |id, args| {
                    assert_eq!(id, 708);
                    handle(Some(&owner), args).map(Some)
                },
            )
            .unwrap();
            assert_eq!(vm.number("draw").unwrap(), Some(expected), "{input}");
            assert_eq!(**owner.borrow(), 0xb3e9_7b5b, "{input}");
        }
        let mut word = 0x1234_5678;
        let owner = RefCell::new(&mut word);
        assert!(handle(Some(&owner), &[Value::Number(-1.)]).is_err());
        assert_eq!(**owner.borrow(), 0x1234_5678);
        assert!(handle(None, &[Value::Number(2.)]).is_err());
    }
}
