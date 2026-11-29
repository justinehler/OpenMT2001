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
        ("C_ResultEnd", 707, "nn"),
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
}
