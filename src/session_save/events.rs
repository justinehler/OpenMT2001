//! Portable named callbacks, in their shared traversal order. The high bit of
//! the bounded count marks owner-tagged entries; legacy lists belong to Level.
use super::{Input, Output};
use crate::{
    lua4::Runtime,
    script_events::{Event, Events, Owner},
};

const OWNERS: u32 = 1 << 31;

fn runtime<'a>(owner: Owner, level: &'a mut Runtime, ai: &'a mut Runtime) -> &'a mut Runtime {
    match owner {
        Owner::Level => level,
        Owner::Ai => ai,
    }
}

pub(super) fn encode(
    events: &Events,
    level: &mut Runtime,
    ai: &mut Runtime,
    tutorial: bool,
) -> Result<Vec<u8>, String> {
    let pending = if tutorial {
        Vec::new()
    } else {
        events.pending_owned()
    };
    if pending.len() > 4096 {
        return Err("V2 script callback queue exceeds retained bound".into());
    }
    let tagged = pending.iter().any(|(owner, _)| *owner == Owner::Ai);
    let mut output = Output(vec![]);
    output.word(pending.len() as u32 | if tagged { OWNERS } else { 0 });
    for (owner, event) in pending {
        if tagged {
            output.word(u32::from(owner == Owner::Ai));
        }
        let (name, body) = runtime(owner, level, ai)
            .event_reference_identity(event.reference)?
            .ok_or("Cannot save an anonymous, collected or replaced script callback")?;
        output.blob(name.as_bytes())?;
        output.blob(&body)?;
        output.word(event.remaining);
        output.word(event.argument as u32);
    }
    Ok(output.0)
}

/// Tutorial extensions intentionally omit progress. Native load has already
/// restarted Level before restoring world records, so keep its new queue.
/// StrictV14 also ignores saved callback remainders to match native
/// restart-in-full.
pub(super) fn restore_session(
    bytes: &[u8],
    events: &mut Events,
    level: &mut Runtime,
    ai: &mut Runtime,
    tutorial: bool,
    mode: crate::compatibility::Mode,
) -> Result<(), String> {
    if tutorial {
        let mut input = Input::new(bytes);
        if input.word()? & !OWNERS != 0 {
            return Err("Tutorial save contains script callback progress".into());
        }
        input.end()
    } else if mode == crate::compatibility::Mode::Modern {
        restore(bytes, events, level, ai)
    } else {
        Ok(())
    }
}

pub(super) fn restore(
    bytes: &[u8],
    events: &mut Events,
    level: &mut Runtime,
    ai: &mut Runtime,
) -> Result<(), String> {
    let mut input = Input::new(bytes);
    let header = input.word()?;
    let tagged = header & OWNERS != 0;
    let count = header & !OWNERS;
    if count > 4096 {
        return Err("V2 script callback count invalid".into());
    }
    let mut restored = Vec::new();
    let result = (|| {
        for _ in 0..count {
            let owner = if tagged {
                match input.word()? {
                    0 => Owner::Level,
                    1 => Owner::Ai,
                    _ => return Err("V2 script callback owner invalid".into()),
                }
            } else {
                Owner::Level
            };
            let name = std::str::from_utf8(input.blob()?)
                .map_err(|_| "V2 script callback name is not UTF-8")?;
            if !name.starts_with("EVENT_") || name.len() > 4096 {
                return Err("V2 script callback is not a named original event".into());
            }
            let expected = input.blob()?;
            let remaining = input.word()?;
            let argument = input.word()? as i32;
            let vm = runtime(owner, level, ai);
            let reference = vm
                .reference_function(name)?
                .ok_or("Saved script callback is absent from replayed original scripts")?;
            restored.push((
                owner,
                Event {
                    reference,
                    remaining,
                    argument,
                },
            ));
            let (bound, body) = vm
                .event_reference_identity(reference)?
                .ok_or("Replayed script callback has no portable identity")?;
            if bound != name || body != expected {
                return Err(format!(
                    "Saved script callback {name} differs from original replayed body"
                ));
            }
        }
        input.end()
    })();
    if let Err(error) = result {
        for (owner, event) in restored {
            runtime(owner, level, ai).release_reference(event.reference)?;
        }
        return Err(error);
    }
    for (owner, event) in events.pending_owned() {
        runtime(owner, level, ai).release_reference(event.reference)?;
    }
    *events = Events::default();
    for (owner, event) in restored {
        events.append_owned(owner, event);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tutorial_extension_keeps_restarted_level_queue() {
        let mut level = Runtime::new().unwrap();
        let mut ai = Runtime::new().unwrap();
        level
            .execute(
                "synthetic camera",
                b"function EVENT_Camera(a) seen=a end",
                &mut |_, _| Ok(None),
            )
            .unwrap();
        let reference = level.reference_function("EVENT_Camera").unwrap().unwrap();
        let mut events = Events::default();
        let entry = Event {
            reference,
            remaining: 1,
            argument: 17,
        };
        events.append(entry);
        let bytes = encode(&events, &mut level, &mut ai, true).unwrap();
        restore_session(
            &bytes,
            &mut events,
            &mut level,
            &mut ai,
            true,
            crate::compatibility::Mode::Modern,
        )
        .unwrap();
        assert_eq!(events.pending(), vec![entry]);
        level
            .call_reference(reference, 17, &mut |_, _| Ok(None))
            .unwrap();
        assert_eq!(level.number("seen").unwrap(), Some(17.));
        for invalid in [vec![], vec![0; 3], vec![0; 5], 1u32.to_le_bytes().to_vec()] {
            assert!(
                restore_session(
                    &invalid,
                    &mut events,
                    &mut level,
                    &mut ai,
                    true,
                    crate::compatibility::Mode::Modern,
                )
                .is_err()
            );
            assert_eq!(events.pending(), vec![entry]);
        }
        restore_session(
            &bytes,
            &mut events,
            &mut level,
            &mut ai,
            false,
            crate::compatibility::Mode::Modern,
        )
        .unwrap();
        assert!(
            events.pending().is_empty(),
            "ordinary extensions replace the startup queue"
        );
    }

    #[test]
    fn compatibility_mode_controls_saved_timer_remainder_restore() {
        let mut level = Runtime::new().unwrap();
        let mut ai = Runtime::new().unwrap();
        level
            .execute(
                "synthetic timer",
                b"function EVENT_TimerCheck(a) seen=a end",
                &mut |_, _| Ok(None),
            )
            .unwrap();
        let mut saved_events = Events::default();
        let saved_ref = level
            .reference_function("EVENT_TimerCheck")
            .unwrap()
            .unwrap();
        saved_events.append(Event {
            reference: saved_ref,
            remaining: 3,
            argument: 11,
        });
        let bytes = encode(&saved_events, &mut level, &mut ai, false).unwrap();

        let mut modern_events = Events::default();
        let modern_full = Event {
            reference: level
                .reference_function("EVENT_TimerCheck")
                .unwrap()
                .unwrap(),
            remaining: 10,
            argument: 11,
        };
        modern_events.append(modern_full);
        restore_session(
            &bytes,
            &mut modern_events,
            &mut level,
            &mut ai,
            false,
            crate::compatibility::Mode::Modern,
        )
        .unwrap();
        let modern_restored: Vec<_> = modern_events
            .pending_owned()
            .into_iter()
            .map(|(owner, e)| (owner, e.remaining, e.argument))
            .collect();
        assert_eq!(modern_restored, [(Owner::Level, 3, 11)]);

        let mut strict_events = Events::default();
        let strict_full = Event {
            reference: level
                .reference_function("EVENT_TimerCheck")
                .unwrap()
                .unwrap(),
            remaining: 10,
            argument: 11,
        };
        strict_events.append(strict_full);
        restore_session(
            &bytes,
            &mut strict_events,
            &mut level,
            &mut ai,
            false,
            crate::compatibility::Mode::StrictV14,
        )
        .unwrap();
        assert_eq!(strict_events.pending(), vec![strict_full]);
        level
            .call_reference(strict_full.reference, 11, &mut |_, _| Ok(None))
            .unwrap();
        assert_eq!(level.number("seen").unwrap(), Some(11.));
    }

    #[test]
    fn mixed_callbacks_round_trip_order_delay_argument_and_owner() {
        let mut level = Runtime::new().unwrap();
        let mut ai = crate::ai_script::AiScript::new().unwrap();
        let mut profiles = [[0; 0x650]; 10];
        let mut players = vec![];
        ai.load(
            &mut profiles,
            &mut players,
            b"function EVENT_Test(a) return 2 end",
            None,
            0,
        )
        .unwrap();
        level
            .execute(
                "level",
                b"function EVENT_Test(a) return 0 end",
                &mut |_, _| Ok(None),
            )
            .unwrap();
        let mut events = Events::default();
        let reference = level.reference_function("EVENT_Test").unwrap().unwrap();
        events.append(Event {
            reference,
            remaining: 4,
            argument: -7,
        });
        let legacy = encode(&events, &mut level, ai.runtime(), false).unwrap();
        assert_eq!(u32::from_le_bytes(legacy[..4].try_into().unwrap()), 1);
        restore(&legacy, &mut events, &mut level, ai.runtime()).unwrap();
        ai.trigger_timetable(&mut events, &mut profiles, &mut players, "Test", 2, 0)
            .unwrap();
        let bytes = encode(&events, &mut level, ai.runtime(), false).unwrap();
        restore(&bytes, &mut events, &mut level, ai.runtime()).unwrap();
        let restored: Vec<_> = events
            .pending_owned()
            .into_iter()
            .map(|(owner, e)| (owner, e.remaining, e.argument))
            .collect();
        assert_eq!(restored, [(Owner::Level, 4, -7), (Owner::Ai, 2, 2)]);
        assert_eq!(
            encode(&events, &mut level, ai.runtime(), false).unwrap(),
            bytes
        );
        assert_eq!(
            encode(&events, &mut level, ai.runtime(), true).unwrap(),
            0u32.to_le_bytes()
        );
        level
            .tick_events_with_ai(
                &mut events,
                &mut |vm, e, _| vm.call_reference(e.reference, e.argument, &mut |_, _| Ok(None)),
                &mut ai.event_host(&mut profiles, &mut players, 0),
            )
            .unwrap();
        assert_eq!(events.pending()[1].remaining, 1);
    }
}
