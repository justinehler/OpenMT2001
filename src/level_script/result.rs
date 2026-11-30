//! Result callbacks shared by the authored Game methods and C aliases.
use crate::lua4::Runtime;

pub(super) fn register(vm: &mut Runtime) -> Result<(), String> {
    // 4b1800 loads the active-level result hubs into this same VM. The host
    // receives ordered commands after the protected C boundary's coercion.
    for (name, id, shape) in [
        ("C_ResultFlyby", 700, "S"),
        ("C_ResultFireworks", 702, "n"),
        ("C_ResultCutSceneIdentifier", 703, "n"),
        ("C_ResultCredits", 706, "S"), // 4dadb0: last-argument tostring.
        ("C_ResultEnd", 707, "E"),
        ("C_ResultEndCutScene", 753, ""), // 4dace0: ignores all arguments.
        ("C_ResultCutSceneString", 754, "S"), // 4dad10: tostring(-1).
        ("C_ResultLogos", 755, "S"),      // 4dad90: non-null tostring(-1).
    ] {
        vm.register_coerced(name, id, shape)?;
    }
    vm.register("C_ResultEnableBypass", 704)?;
    vm.register("C_ResultDisableBypass", 705)?;
    for (member, function) in [
        ("StartFireworks", "C_ResultFireworks"),
        ("SetCutSceneIdentifier", "C_ResultCutSceneIdentifier"),
        ("EnableCutSceneBypass", "C_ResultEnableBypass"),
        ("DisableCutSceneBypass", "C_ResultDisableBypass"),
        ("SetCredits", "C_ResultCredits"),
        ("End", "C_ResultEnd"),
        ("EndCutScene", "C_ResultEndCutScene"),
        ("SetCutSceneString", "C_ResultCutSceneString"),
        ("SetLogos", "C_ResultLogos"),
    ] {
        vm.alias_function("Game", member, function)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lua4::Value, outcome_notice::Sequence, session::result::ResultPresentation};

    fn runtime() -> Runtime {
        let mut vm = Runtime::new().unwrap();
        vm.set_number("true", 1.).unwrap();
        super::super::register_game_performance(&mut vm).unwrap();
        register(&mut vm).unwrap();
        vm
    }

    #[test]
    fn older_content_result_callbacks_accept_no_arguments_and_literal_titles() {
        let mut vm = runtime();
        vm.execute("synthetic old result hub", b"function CATCHEVENT_FlybyEnded() Game.SetCutSceneString('Synthetic outcome') end; function CATCHEVENT_CutSceneEnded() Game.End(1,1) end", &mut |_, _| unreachable!()).unwrap();
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        let mut apply = |id, args: &[Value]| {
            let command = match id {
                754 => super::super::Command::ResultCutSceneString,
                707 => super::super::Command::ResultEnd,
                _ => return Err("unexpected synthetic result callback".into()),
            };
            result.apply(&command, args)?;
            Ok(None)
        };
        vm.call("CATCHEVENT_FlybyEnded", &[0.], &mut apply).unwrap();
        vm.call("CATCHEVENT_CutSceneEnded", &[0.], &mut apply)
            .unwrap();
        assert_eq!(
            result.cut_scene_string.as_deref(),
            Some(b"Synthetic outcome".as_slice())
        );
        assert_eq!(result.end_requested, Some(1));
    }

    #[test]
    fn cutscene_controls_use_native_last_argument_conversions() {
        let mut vm = runtime();
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        for (input, expected) in [
            ("", None),
            ("nil", None),
            ("false", None),
            ("true", Some("1")),
            ("Game", None),
            ("{}", None),
            ("function() end", None),
            ("0", Some("0")),
            ("-17.5", Some("-17.5")),
            ("''", Some("")),
            ("'literal title'", Some("literal title")),
            ("nil, 12", Some("12")),
            ("'title', nil", None),
            ("1, 2, 'last'", Some("last")),
        ] {
            for (name, id, command) in [
                ("SetLogos", 755, super::super::Command::ResultLogos),
                (
                    "SetCutSceneString",
                    754,
                    super::super::Command::ResultCutSceneString,
                ),
            ] {
                let mut calls = 0;
                vm.execute(
                    "cutscene conversion",
                    format!("Game.{name}({input})").as_bytes(),
                    &mut |actual_id, args| {
                        calls += 1;
                        assert_eq!(actual_id, id);
                        assert_eq!(
                            args,
                            [
                                expected
                                    .map_or(Value::Nil, |s| Value::Bytes(s.as_bytes().to_vec()))
                            ]
                        );
                        let applied = result.apply(&command, args);
                        if name == "SetLogos" {
                            applied?;
                            assert_eq!(result.logos, expected.is_some());
                        } else if let Some(text) = expected {
                            applied?;
                            assert_eq!(result.cut_scene_string.as_deref(), Some(text.as_bytes()));
                        } else {
                            assert!(applied.is_err());
                        }
                        Ok(None)
                    },
                )
                .unwrap();
                assert_eq!(calls, 1);
            }
        }
        vm.execute(
            "end ignores arguments",
            b"Game.EndCutScene(nil, {}, function() end)",
            &mut |id, args| {
                assert_eq!(id, 753);
                assert!(args.is_empty());
                result.apply(&super::super::Command::ResultEndCutScene, args)?;
                Ok(None)
            },
        )
        .unwrap();
        assert!(result.cut_scene_end_requested);
        assert_eq!(
            result.end_requested, None,
            "EndCutScene must not finish the level directly"
        );
    }

    #[test]
    fn literal_copy_stops_at_the_first_c_string_terminator() {
        let mut vm = runtime();
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        vm.execute(
            "embedded terminator",
            b"Game.SetCutSceneString('front\\000tail')",
            &mut |id, args| {
                assert_eq!(id, 754);
                result.apply(&super::super::Command::ResultCutSceneString, args)?;
                Ok(None)
            },
        )
        .unwrap();
        assert_eq!(
            result.cut_scene_string.as_deref(),
            Some(b"front".as_slice())
        );
    }

    #[test]
    fn retained_controls_reach_the_presenting_owner_and_dispatch_completion_once() {
        let mut vm = runtime();
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        let mut controller = crate::result_controller::Controller::new(false, false, 0);
        vm.execute("logo state", b"Game.SetLogos(0)", &mut |id, args| {
            assert_eq!(id, 755);
            result.apply(&super::super::Command::ResultLogos, args)?;
            Ok(None)
        })
        .unwrap();
        result.update_controller(&mut controller);
        for _ in 0..356 {
            assert!(!controller.tick(false));
        }
        assert_eq!(
            controller.card(),
            Some((crate::opening_sequence::Card::Publisher, 255))
        );
        vm.execute(
            "script close",
            b"Game.EndCutScene(); function CATCHEVENT_CutSceneEnded() Game.End(1,1) end",
            &mut |id, args| {
                assert_eq!(id, 753);
                result.apply(&super::super::Command::ResultEndCutScene, args)?;
                Ok(None)
            },
        )
        .unwrap();
        result.update_controller(&mut controller);
        let mut callbacks = 0;
        for _ in 0..200 {
            if controller.tick(false) {
                callbacks += 1;
                vm.call("CATCHEVENT_CutSceneEnded", &[0.], &mut |id, args| {
                    assert_eq!(id, 707);
                    result.apply(&super::super::Command::ResultEnd, args)?;
                    Ok(None)
                })
                .unwrap();
            }
        }
        assert_eq!(callbacks, 1);
        assert_eq!(result.end_requested, Some(1));
    }

    #[test]
    fn title_setters_share_one_buffer_and_invalid_identifiers_preserve_it() {
        let mut vm = runtime();
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        for (source, id, literal) in [
            ("Game.SetCutSceneIdentifier(1)", Some(1767), None),
            ("Game.SetCutSceneString('A title')", None, Some("A title")),
            ("Game.SetCutSceneIdentifier(99)", None, Some("A title")),
            ("Game.SetCutSceneIdentifier(-1)", None, Some("A title")),
            ("Game.SetCutSceneIdentifier('2')", Some(1768), None),
            ("Game.SetCutSceneString('')", None, Some("")),
            ("Game.SetCutSceneIdentifier(3)", Some(1769), None),
        ] {
            vm.execute("title ordering", source.as_bytes(), &mut |id, args| {
                let command = match id {
                    703 => super::super::Command::ResultCutSceneIdentifier,
                    754 => super::super::Command::ResultCutSceneString,
                    _ => panic!("unexpected title callback"),
                };
                result.apply(&command, args)?;
                Ok(None)
            })
            .unwrap();
            assert_eq!(result.text_id(), id);
            assert_eq!(
                result.cut_scene_string.as_deref(),
                literal.map(str::as_bytes)
            );
            assert_eq!(
                result.has_title(),
                id.is_some() || literal.is_some_and(|s| !s.is_empty())
            );
        }
    }

    #[test]
    fn credits_use_last_argument_string_pointer_through_both_bindings() {
        let mut vm = runtime();
        let mut presentation = ResultPresentation::new(Sequence::Complete, (0, 1));
        // Independent expectations from 4dadb0's tostring(-1) pointer test.
        // Alternating enabled/disabled calls also exercise replacement state.
        for (input, enabled) in [
            ("", false),
            ("nil", false),
            ("0", true),
            ("nil", false),
            ("17", true),
            ("-17.5", true),
            ("'0'", true),
            ("'12.5'", true),
            ("'credits'", true),
            ("''", true),
            ("{}", false),
            ("function() end", false),
            ("nil, 0", true),
            ("'credits', nil", false),
            ("{}, nil, 'credits'", true),
            ("1, 'credits', {}", false),
        ] {
            for binding in ["Game.SetCredits", "C_ResultCredits"] {
                let mut calls = 0;
                vm.execute(
                    "credits conversion",
                    format!("{binding}({input})").as_bytes(),
                    &mut |id, args| {
                        assert_eq!(id, 706);
                        assert!(matches!(args, [Value::Nil | Value::Bytes(_)]));
                        calls += 1;
                        presentation.apply(&super::super::Command::ResultCredits, args)?;
                        Ok(None)
                    },
                )
                .unwrap();
                assert_eq!(calls, 1);
                assert_eq!(presentation.credits, enabled, "{binding}({input})");
                assert_eq!(presentation.credit_rows, if enabled { 32 } else { 0 });
                assert!(presentation.credit_lines.is_empty());
            }
        }
    }

    #[test]
    fn end_preserves_numeric_gates_tail_reads_and_signed_conversion() {
        let mut vm = runtime();
        vm.set_number("nan", f64::NAN).unwrap();
        vm.set_number("inf", f64::INFINITY).unwrap();
        // Literal expected (completion, secondary) pairs derived from 4dab70's
        // branches and x87 comparison/FTOL, independent of the shim's logic.
        for (input, completion, secondary) in [
            ("", 0, 0),
            ("nil", 0, 0),
            ("'bad'", 0, 0),
            ("{}", 0, 0),
            ("function() end", 0, 0),
            ("0", 0, 0),
            ("-0", 0, 0),
            ("1", 1, 0),
            ("-3.5", 1, 0),
            ("'0'", 0, 0),
            ("'-3.5'", 1, 0),
            ("'bad', 1", 0, 0),
            ("nil, 1, 7, 9", 0, 0),
            ("1, nil", 0, 0),
            ("1, 'bad'", 0, 0),
            ("1, {}", 0, 0),
            ("1, function() end", 0, 0),
            ("1, 2", 1, 2),
            ("0, 2", 0, 2),
            ("-1, -2.9", 1, -2),
            ("'1', '-2.9'", 1, -2),
            ("1, 4294967295", 1, -1),
            ("1, -4294967297", 1, -1),
            ("1, 1e20", 1, 0),
            ("1, 'bad', 5", 1, 0),
            ("1, 'bad', 5, 0", 0, 0),
            ("1, nil, -5", 1, 0),
            ("1, 2, 0, -3.9", 0, -3),
            ("0, 2, 5, -3.9", 1, -3),
            ("1, '0', -3.9", 0, -3),
            ("1, 2, 'bad', 5", 0, 5),
            ("1, 2, 5, 'bad'", 1, 0),
            ("nan", 0, 0),
            ("nan, -3.9", 0, -3),
            ("inf", 1, 0),
            ("-inf", 1, 0),
            ("1, nan", 1, 0),
            ("1, inf", 1, 0),
            ("1, 2, nan, -7", 0, -7),
            ("1, 2, inf, -7", 1, -7),
        ] {
            for binding in ["Game.End", "C_ResultEnd"] {
                let mut calls = 0;
                vm.execute(
                    "end conversion",
                    format!("{binding}({input})").as_bytes(),
                    &mut |id, args| {
                        assert_eq!(id, 707);
                        assert_eq!(
                            args,
                            [
                                Value::Number(f64::from(completion)),
                                Value::Number(f64::from(secondary)),
                            ],
                            "{binding}({input})"
                        );
                        calls += 1;
                        Ok(None)
                    },
                )
                .unwrap();
                assert_eq!(calls, 1);
            }
        }
    }
}
