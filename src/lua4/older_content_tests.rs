use super::{Runtime, Value};

fn runtime() -> Runtime {
    let mut vm = Runtime::new().unwrap();
    vm.register_coerced("CreatePrompt", 45, "n").unwrap();
    vm.register_coerced("C_PlaySound", 46, "S").unwrap();
    vm.execute(
        "synthetic older callback",
        br#"
        writes=0
        function EVENT_BusinessIntro1940()
            writes=writes+1; CreatePrompt(9); C_PlaySound('synthetic.wav'); return 7
        end
        function Ordinary() CreatePrompt(9); C_PlaySound('synthetic.wav') end
    "#,
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    vm
}

#[test]
fn older_content_era_bypass_preserves_writes_returns_and_event_identity() {
    let mut vm = runtime();
    let reference = vm
        .reference_function("EVENT_BusinessIntro1940")
        .unwrap()
        .unwrap();
    let before = vm.event_reference_identity(reference).unwrap();
    let mut calls = vec![];
    let mut host = |id, args: &[Value]| {
        calls.push((id, args.to_vec()));
        Ok(None)
    };
    // Lua4 nil means ordinary presentation; every numeric bypass means silent.
    vm.call("EVENT_BusinessIntro1940", &[], &mut host).unwrap();
    assert_eq!(
        vm.call_number("EVENT_BusinessIntro1940", &[0.], &mut host)
            .unwrap(),
        7.
    );
    assert_eq!(
        vm.call_reference(reference, 1, &mut host).unwrap(),
        Some(7.)
    );
    vm.call("Ordinary", &[], &mut host).unwrap();
    assert_eq!(calls.len(), 4);
    assert_eq!(vm.number("writes").unwrap(), Some(3.));
    assert_eq!(vm.event_reference_identity(reference).unwrap(), before);
    vm.assert_no_warnings();
    vm.release_reference(reference).unwrap();
}

#[test]
fn older_content_nested_trigger_and_error_restore_presentation_gate() {
    let mut vm = runtime();
    vm.register_event_triggers(70).unwrap();
    let mut calls = vec![];
    vm.execute(
        "immediate event",
        b"C_TriggerEvent('BusinessIntro1940',0,0)",
        &mut |id, _| {
            calls.push(id);
            Ok(None)
        },
    )
    .unwrap();
    assert_eq!(calls, [71]); // return 7 retains a scheduled reference callback
    vm.execute(
        "failing older handler",
        b"function EVENT_BusinessIntro1940() BadMissingFunction() end",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    assert!(
        vm.call("EVENT_BusinessIntro1940", &[0.], &mut |_, _| unreachable!())
            .is_err()
    );
    let mut observed = 0;
    vm.call("Ordinary", &[], &mut |_, _| {
        observed += 1;
        Ok(None)
    })
    .unwrap();
    assert_eq!(observed, 2);
}
