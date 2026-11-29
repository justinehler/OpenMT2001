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
