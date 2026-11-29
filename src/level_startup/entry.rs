//! Immediate city-entry dispatch, shared by fresh starts and native restores.
use crate::lua4::{Runtime, Value};

pub(super) fn trigger(
    runtime: &mut Runtime,
    tutorial: bool,
    handler: &mut impl FnMut(u32, &[Value]) -> Result<Option<f64>, String>,
) -> Result<(), String> {
    if tutorial {
        runtime.execute(
            "Tutorial camera bindings",
            b"Camera.SetMode=TutorialSetCameraMode; Camera.SetCityView=TutorialSetCityView; Camera.SetPlanView=TutorialSetPlanView",
            handler,
        )?;
    }
    // 4ba07d / 4bcd2f both enter 4d5d00 with delay0 and argument0. Use
    // the trigger binding so optional initialization and returned delays agree.
    runtime.execute("Level entry", b"C_TriggerEvent('Level',0,0)", handler)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_events::{Event, Events};

    fn exercise(tutorial: bool, loading: bool) {
        let mut runtime = Runtime::new().unwrap();
        runtime.register_event_triggers(7).unwrap();
        for (name, id) in [
            ("RosterCount", 20),
            ("WorldValue", 21),
            ("WriteWorld", 22),
            ("CreatePrompt", 23),
            ("TutorialSetCameraMode", 24),
            ("TutorialSetCityView", 25),
            ("TutorialSetPlanView", 26),
        ] {
            runtime.register(name, id).unwrap();
        }
        runtime
            .execute(
                "synthetic hub",
                br#"
            Camera={}
            calls=0; initializers=0; caught=0
            function EVENTINITIALISE_Level(a)
                initializers=initializers+1; initialized_argument=a
                initialized_players=RosterCount()
            end
            function EVENT_Camera(a) return 0 end
            function EVENT_Level(a)
                calls=calls+1; body_argument=a
                seen_players=RosterCount(); seen_world=WorldValue()
                WriteWorld(12)
                if tutorial then Camera.SetPlanView() end
                C_TriggerEvent('Camera',1,17)
                CreatePrompt(42)
                return 3
            end
            function CATCHEVENT_Check(a) caught=caught+1; return seen_world end
        "#,
                &mut |_, _| Err("hub declarations called host".into()),
            )
            .unwrap();
        runtime
            .set_number("tutorial", if tutorial { 1. } else { 0. })
            .unwrap();
        // Lua4 treats zero as true; use nil for the ordinary-level case.
        if !tutorial {
            runtime
                .execute("ordinary mode", b"tutorial=nil", &mut |_, _| Ok(None))
                .unwrap();
        }
        let mut events = Events::default();
        let mut players = 0;
        let mut world = 0;
        let mut prompts = vec![];
        let mut camera = vec![];
        {
            let mut handler = |id, args: &[Value]| match id {
                7 => Ok(Some(if loading { 900. } else { 0. })),
                8 => {
                    let [
                        Value::Number(reference),
                        Value::Number(delay),
                        Value::Number(argument),
                    ] = args
                    else {
                        panic!("invalid admission")
                    };
                    events.append(Event {
                        reference: *reference as u32,
                        remaining: *delay as u32,
                        argument: *argument as i32,
                    });
                    Ok(None)
                }
                20 => Ok(Some(f64::from(players))),
                21 => Ok(Some(f64::from(world))),
                22 => {
                    world = 12;
                    Ok(None)
                }
                23 => {
                    prompts.push(args.to_vec());
                    Ok(None)
                }
                24..=26 => {
                    camera.push(id);
                    Ok(None)
                }
                _ => Err(format!("unexpected callback {id}")),
            };
            trigger(&mut runtime, tutorial, &mut handler).unwrap();
        }
        assert_eq!(world, 12);
        assert_eq!(prompts, vec![vec![Value::Number(42.)]]);
        assert_eq!(camera, if tutorial { vec![26] } else { vec![] });
        assert_eq!(
            events
                .pending()
                .iter()
                .map(|e| (e.remaining, e.argument))
                .collect::<Vec<_>>(),
            vec![(1, 17), (3, 0)]
        );
        // The next native stage constructs/restores the roster and overwrites
        // world records. It leaves the VM, script queue and prompt work alive.
        players = 1;
        world = if loading { 99 } else { 12 };
        runtime
            .execute(
                "post-native stage",
                b"late_players=RosterCount(); late_world=WorldValue()",
                &mut |id, _| match id {
                    20 => Ok(Some(f64::from(players))),
                    21 => Ok(Some(f64::from(world))),
                    _ => Err("unexpected post-stage callback".into()),
                },
            )
            .unwrap();
        assert_eq!(runtime.number("late_players").unwrap(), Some(1.));
        assert_eq!(
            runtime.number("late_world").unwrap(),
            Some(f64::from(world))
        );
        for name in ["calls", "initializers"] {
            assert_eq!(runtime.number(name).unwrap(), Some(1.));
        }
        for name in [
            "initialized_argument",
            "body_argument",
            "initialized_players",
            "seen_players",
            "seen_world",
        ] {
            assert_eq!(runtime.number(name).unwrap(), Some(0.), "{name}");
        }
        assert_eq!(
            runtime
                .call_number("CATCHEVENT_Check", &[0.], &mut |_, _| Err(
                    "unexpected catch callback".into()
                ))
                .unwrap(),
            0.
        );
        assert_eq!(runtime.number("caught").unwrap(), Some(1.));
        assert_eq!(events.pending().len(), 2);
        for event in events.pending() {
            runtime.release_reference(event.reference).unwrap();
        }
    }

    #[test]
    fn tutorial_level_body_observes_pre_roster_world() {
        exercise(true, false);
    }

    #[test]
    fn loaded_level_body_runs_before_saved_world_records() {
        exercise(false, true);
        exercise(true, true);
    }
}
