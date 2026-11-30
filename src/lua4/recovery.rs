//! Original warning and named-dispatch boundaries (0x4d5230..0x4d5fb0).
use super::*;

#[unsafe(no_mangle)]
unsafe extern "C" fn openmt_lua4_warning(bytes: *const u8, length: usize) {
    use std::io::Write;
    // The C shim keeps this Lua/C-owned string alive until we return. Logging
    // never calls Lua, and a closed diagnostic stream must not abort the game.
    let message = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(bytes, length) });
    let _ = writeln!(std::io::stderr().lock(), "[Lua warning] {message}");
}

/// Bounded diagnostic snapshot for one script VM. The count saturates at u64::MAX;
/// messages retain the first eight warnings, each limited to 1023 bytes in C.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Warnings {
    pub count: u64,
    pub messages: Vec<String>,
}

impl Runtime {
    /// Read warnings without clearing them, so startup diagnostics remain visible
    /// to the session after event dispatch. Logging/continuation is unchanged
    /// from the original boundaries at 0x4d5230/0x4d5400/0x4d5d00.
    pub fn warnings(&self) -> Warnings {
        let count = unsafe { mt4_warning_count(self.raw.as_ptr()) };
        let messages = (0..count.min(8) as usize)
            .map(|index| unsafe {
                CStr::from_ptr(mt4_warning_message(self.raw.as_ptr(), index))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        Warnings { count, messages }
    }

    #[cfg(any(test, feature = "test-support"))]
    #[track_caller]
    pub fn assert_no_warnings(&self) {
        let warnings = self.warnings();
        super::warning_checks::assert_empty(&warnings);
    }
}

impl Runtime {
    /// Zero-delay original scheduleEvent: initializer, body, then optional weak
    /// reference for the countdown list. Missing bodies warn and return None.
    pub fn trigger_named(
        &mut self,
        name: &str,
        argument: i32,
        handler: &mut Handler<'_>,
    ) -> Result<Option<crate::script_events::Event>, String> {
        if self.session_ended() {
            return Ok(None);
        }
        let name = CString::new(name).map_err(|_| "Lua event name contains NUL")?;
        let (reference, remaining, present) =
            self.reference_operation(27, Some(&name), 0, f64::from(argument), handler)?;
        Ok(present.then_some(crate::script_events::Event {
            reference,
            remaining: remaining as u32,
            argument,
        }))
    }

    /// 0x4d5fb0 returns handler presence, discards results, and resumes after a
    /// Lua or host error. A missing catch is silent.
    pub fn dispatch_catch(
        &mut self,
        name: &str,
        argument: i32,
        handler: &mut Handler<'_>,
    ) -> Result<bool, String> {
        if self.session_ended() {
            return Ok(false);
        }
        let name = CString::new(name).map_err(|_| "Lua catch name contains NUL")?;
        let (_, _, present) =
            self.reference_operation(28, Some(&name), 0, f64::from(argument), handler)?;
        Ok(present)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alert_conversion_error_forwarding_and_replacement() {
        let mut vm = Runtime::new().unwrap();
        vm.execute(
            "alert",
            b"_ALERT(17); _ALERT({}); _ALERT(nil); _ERRORMESSAGE('direct')",
            &mut |_, _| Ok(None),
        )
        .unwrap();
        let messages = vm.warnings().messages;
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0], "17");
        assert!(messages[1].starts_with("error: direct"));
        assert!(messages[1].ends_with('\n'));
        vm.execute(
            "replace",
            b"function _ALERT(message) captured=message; called=1 end",
            &mut |_, _| Ok(None),
        )
        .unwrap();
        assert!(
            vm.execute("broken", b"missing_function()", &mut |_, _| Ok(None))
                .is_err()
        );
        assert_eq!(vm.number("called").unwrap(), Some(1.));
        // A custom _ALERT receives the formatted message, including location.
        vm.register("Observe", 1).unwrap();
        vm.execute("observe", b"Observe(captured)", &mut |_, args| {
            let [Value::Bytes(message)] = args else {
                panic!("string required")
            };
            let message = String::from_utf8_lossy(message);
            assert!(message.starts_with("error: "));
            assert!(message.contains("line 1"));
            Ok(None)
        })
        .unwrap();
        assert_eq!(vm.warnings().count, 2);
        vm.execute(
            "disable",
            b"_ALERT=nil; _ERRORMESSAGE('silent')",
            &mut |_, _| Ok(None),
        )
        .unwrap();
        assert_eq!(vm.warnings().count, 2);
    }

    #[test]
    fn includes_warn_and_resume_after_missing_parse_and_runtime_failures() {
        let mut vm = Runtime::new().unwrap();
        vm.register_script_loader("C_RunScript").unwrap();
        vm.script_buffer("parse.lua", b"not valid Lua").unwrap();
        vm.script_buffer(
            "runtime.lua",
            b"side_effect=41; missing_function(); unreachable=1",
        )
        .unwrap();
        vm.execute("caller", b"C_RunScript('missing.lua'); after_missing=1; C_RunScript('parse.lua'); after_parse=2; C_RunScript('runtime.lua'); after_runtime=3", &mut |_, _| Ok(None)).unwrap();
        for (key, value) in [
            ("after_missing", 1.),
            ("after_parse", 2.),
            ("after_runtime", 3.),
            ("side_effect", 41.),
        ] {
            assert_eq!(vm.number(key).unwrap(), Some(value));
        }
        assert_eq!(vm.number("unreachable").unwrap(), None);
        let messages = vm.warnings().messages;
        for path in ["missing.lua", "parse.lua", "runtime.lua"] {
            assert!(
                messages
                    .iter()
                    .any(|m| m.contains("Error running script") && m.contains(path))
            );
        }
        assert!(messages.iter().filter(|m| m.starts_with("error: ")).count() >= 2);
    }

    #[test]
    fn trigger_restores_stack_runs_body_after_failed_initializer_and_warns_missing_body() {
        let mut vm = Runtime::new().unwrap();
        vm.register_event_triggers(10).unwrap();
        vm.register("Fail", 1).unwrap();
        vm.execute(
            "definitions",
            br#"
            trace=0
            function EVENTINITIALISE_Bad(a) trace=trace+1; Fail() end
            function EVENT_Bad(a) trace=trace+10; missing_function() end
            function EVENTINITIALISE_Only(a) trace=trace+a end
            function EVENT_Good(a) trace=trace+a; return 2 end
        "#,
            &mut |_, _| Ok(None),
        )
        .unwrap();
        let mut queued = vec![];
        vm.execute("caller", b"C_TriggerEvent('Bad',0,3); continued=1; C_TriggerEvent('Only',0,7); C_TriggerEvent('Good',0,20); after=2", &mut |id,args| {
            if id == 1 { return Err("native handler failed".into()); }
            assert_eq!(id,11);
            let [Value::Number(reference),Value::Number(delay),Value::Number(arg)] = args else { panic!("queue args") };
            queued.push((*reference as u32,*delay,*arg));
            Ok(None)
        }).unwrap();
        assert_eq!(vm.number("trace").unwrap(), Some(38.));
        assert_eq!(vm.number("continued").unwrap(), Some(1.));
        assert_eq!(vm.number("after").unwrap(), Some(2.));
        assert_eq!(queued.len(), 1);
        assert_eq!((queued[0].1, queued[0].2), (2., 20.));
        vm.release_reference(queued[0].0).unwrap();
        let messages = vm.warnings().messages;
        assert!(messages.iter().any(|m| m.contains("native handler failed")));
        assert!(
            messages
                .iter()
                .any(|m| m.contains("Unable to find event function for Only"))
        );
    }

    #[test]
    fn queue_continues_after_lua_and_native_failures_and_releases_failed_references() {
        let mut vm = Runtime::new().unwrap();
        vm.register("Fail", 1).unwrap();
        vm.execute("queue", b"trace=0; function EVENT_Lua(a) trace=trace+a; missing_function() end; function EVENT_Native(a) trace=trace+a; Fail() end; function EVENT_Good(a) trace=trace+a end", &mut |_,_|Ok(None)).unwrap();
        let mut events = crate::script_events::Events::default();
        let mut references = vec![];
        for (name, arg) in [("EVENT_Lua", 1), ("EVENT_Native", 10), ("EVENT_Good", 100)] {
            let reference = vm.reference_function(name).unwrap().unwrap();
            references.push(reference);
            events.append(crate::script_events::Event {
                reference,
                remaining: 1,
                argument: arg,
            });
        }
        vm.tick_events(&mut events, &mut |_, _, _| {
            Err("native queue failure".into())
        })
        .unwrap();
        assert_eq!(vm.number("trace").unwrap(), Some(111.));
        assert!(events.pending().is_empty());
        for reference in references {
            assert!(vm.release_reference(reference).is_err());
        }
        assert!(
            vm.warnings()
                .messages
                .iter()
                .any(|m| m.contains("native queue failure"))
        );
    }

    #[test]
    fn catch_presence_survives_errors_and_discards_results() {
        let mut vm = Runtime::new().unwrap();
        vm.register("Fail", 1).unwrap();
        vm.execute("catch", b"function CATCHEVENT_Lua(a) before=a; missing_function(); after=1 end; function CATCHEVENT_Native(a) Fail() end; function CATCHEVENT_Good(a) good=a; return 17 end", &mut |_,_|Ok(None)).unwrap();
        for name in ["Lua", "Native", "Good"] {
            assert!(
                vm.dispatch_catch(&format!("CATCHEVENT_{name}"), 7, &mut |_, _| Err(
                    "native catch failure".into()
                ))
                .unwrap()
            );
        }
        assert!(
            !vm.dispatch_catch("CATCHEVENT_Missing", 0, &mut |_, _| Ok(None))
                .unwrap()
        );
        assert_eq!(vm.number("before").unwrap(), Some(7.));
        assert_eq!(vm.number("after").unwrap(), None);
        assert_eq!(vm.number("good").unwrap(), Some(7.));
        assert!(
            vm.warnings()
                .messages
                .iter()
                .any(|m| m.contains("native catch failure"))
        );
    }

    #[test]
    fn invalid_native_write_warns_without_skipping_following_statements() {
        let mut vm = Runtime::new().unwrap();
        vm.register_number_properties("Native", 1).unwrap();
        let mut writes = vec![];
        vm.execute(
            "property",
            b"Native.missing=4; continued=1; Native.valid='7.5'; after=2",
            &mut |id, args| {
                assert_eq!(id, 2);
                if args[0] == Value::Bytes(b"missing".to_vec()) {
                    return Err("Invalid member : missing".into());
                }
                writes.push(args[1].clone());
                Ok(None)
            },
        )
        .unwrap();
        assert_eq!(writes, [Value::Number(7.5)]);
        assert_eq!(vm.number("continued").unwrap(), Some(1.));
        assert_eq!(vm.number("after").unwrap(), Some(2.));
        assert_eq!(vm.warnings().messages, ["Invalid member : missing"]);
    }
}
