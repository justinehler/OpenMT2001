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
        super::super::register_game_performance(&mut vm).unwrap();
        register(&mut vm).unwrap();
        vm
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
