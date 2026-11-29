use super::*;
use crate::script_events::{Event, Events, Host, Owner};
use std::{cell::RefCell, rc::Rc};

struct Trace<H> {
    host: H,
    calls: Rc<RefCell<Vec<(Owner, i32)>>>,
}
impl<H: Host> Host for Trace<H> {
    fn invoke(&mut self, event: Event, events: &mut Events) -> Result<Option<f64>, String> {
        self.calls.borrow_mut().push((Owner::Ai, event.argument));
        self.host.invoke(event, events)
    }
    fn release(&mut self, reference: u32) -> Result<(), String> {
        self.host.release(reference)
    }
}

#[test]
fn timetable_delay_repeats_at_countdown_ticks_and_releases_in_owning_vm() {
    for (returns, expected_ticks) in [("2,0", vec![2]), ("2,1,3,0", vec![2, 3, 6])] {
        let mut script = AiScript::new().unwrap();
        let mut profiles = [[0; 0x650]; 10];
        let mut players = vec![];
        let source = format!(
            r#"
            calls=0; initializers=0; delays={{{returns}}}
            function EVENTINITIALISE_Test(a) initializers=initializers+1 end
            function EVENT_Test(a)
                calls=calls+1; argument=a
                AiChars[a]:SetBaseValMultiplier(calls)
                return delays[calls]
            end
        "#
        );
        script
            .load(&mut profiles, &mut players, source.as_bytes(), None, 0)
            .unwrap();
        let mut level = Runtime::new().unwrap();
        let mut events = Events::default();
        script
            .trigger_timetable(&mut events, &mut profiles, &mut players, "Test", 2, 0)
            .unwrap();
        let reference = events.pending()[0].reference;
        assert_eq!(events.pending_owned()[0].0, Owner::Ai);
        assert_eq!(script.runtime.number("calls").unwrap(), Some(1.));
        let mut fired = vec![];
        let mut clock = crate::clock::Clock {
            calendar: [0; 5],
            timing: [0, 0, 0, 0, 0, 1],
        };
        let mut controls = crate::scheduler::Controls {
            iterations: 1,
            abort: false,
            alternate_script_active: false,
            network_enabled: false,
            network_override: false,
            deadline: 0,
            gate_32: false,
            gate_32_offset: false,
            before_six_sound: 0,
        };
        for tick in 1..=7 {
            let before = script.runtime.number("calls").unwrap();
            crate::scheduler::advance(&mut clock, &mut controls, |event, clock, _| {
                if matches!(event, crate::scheduler::Event::Helper(0x4d5b40)) {
                    level.tick_events_with_ai(
                        &mut events,
                        &mut |_, _, _| panic!("AI reference routed to level VM"),
                        &mut script.event_host(&mut profiles, &mut players, clock.hour() as i32),
                    )?;
                }
                Ok(0)
            })
            .unwrap();
            if script.runtime.number("calls").unwrap() != before {
                fired.push(tick);
            }
        }
        assert_eq!(fired, expected_ticks);
        assert_eq!(script.runtime.number("argument").unwrap(), Some(2.));
        assert_eq!(script.runtime.number("initializers").unwrap(), Some(1.));
        assert!(events.pending().is_empty());
        assert!(
            script
                .runtime
                .event_reference_identity(reference)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn timetable_and_level_events_share_insertion_order_with_colliding_references() {
    let mut script = AiScript::new().unwrap();
    let mut profiles = [[0; 0x650]; 10];
    let mut players = vec![];
    script.load(&mut profiles, &mut players,
        b"calls=0; function EVENT_Test(a) calls=calls+1; if calls==1 then return 2 end return 0 end", None, 0).unwrap();
    let mut level = Runtime::new().unwrap();
    level
        .execute(
            "synthetic level",
            b"function EVENT_Test(a) return 0 end",
            &mut |_, _| Ok(None),
        )
        .unwrap();
    let mut events = Events::default();
    let reference = level.reference_function("EVENT_Test").unwrap().unwrap();
    events.append(Event {
        reference,
        remaining: 2,
        argument: 11,
    });
    script
        .trigger_timetable(&mut events, &mut profiles, &mut players, "Test", 2, 0)
        .unwrap();
    assert_eq!(
        reference,
        events.pending()[1].reference,
        "VM-local handles must be allowed to collide"
    );
    // Lua weak-reference allocation can recycle a zero-return trigger's handle;
    // neither immediate callback should add a node to the shared list.
    script
        .runtime
        .execute(
            "immediate",
            b"function EVENT_Stop(a) return 0 end",
            &mut |_, _| Ok(None),
        )
        .unwrap();
    script
        .trigger_timetable(&mut events, &mut profiles, &mut players, "Stop", 3, 0)
        .unwrap();
    assert_eq!(events.pending().len(), 2);
    let after = level.reference_function("EVENT_Test").unwrap().unwrap();
    events.append(Event {
        reference: after,
        remaining: 2,
        argument: 33,
    });
    let calls = Rc::new(RefCell::new(vec![]));
    for _ in 0..2 {
        let mut host = Trace {
            host: script.event_host(&mut profiles, &mut players, 0),
            calls: calls.clone(),
        };
        level
            .tick_events_with_ai(
                &mut events,
                &mut |vm, event, _| {
                    calls.borrow_mut().push((Owner::Level, event.argument));
                    vm.call_reference(event.reference, event.argument, &mut |_, _| Ok(None))
                },
                &mut host,
            )
            .unwrap();
    }
    assert_eq!(
        *calls.borrow(),
        [(Owner::Level, 11), (Owner::Ai, 2), (Owner::Level, 33)]
    );
    assert!(events.pending().is_empty());
    assert!(level.event_reference_identity(reference).unwrap().is_none());
    assert!(level.event_reference_identity(after).unwrap().is_none());
}
