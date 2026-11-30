//! Opt-in fidelity assertions; warning data always stays in its owning VM.
use super::*;
use std::cell::Cell;

thread_local! {
    // Only assertion policy is thread-local, never warning records. Install the
    // guard inside a spawned simulation thread, before creating any script VMs.
    static DENY_WARNINGS: Cell<bool> = const { Cell::new(false) };
}

/// Check every VM constructed in this thread's scope when it is destroyed.
/// This covers temporary objective-selection VMs as well as retained level/AI
/// VMs. Deliberate failure tests opt out by omitting this guard. No shipped
/// warning is exempt unless justified against the original at its call site.
#[must_use]
pub fn deny_warnings() -> WarningCheck {
    WarningCheck {
        previous: DENY_WARNINGS.replace(true),
        _single_thread: PhantomData,
    }
}

pub struct WarningCheck {
    previous: bool,
    _single_thread: PhantomData<Rc<()>>,
}
impl Drop for WarningCheck {
    fn drop(&mut self) {
        DENY_WARNINGS.set(self.previous);
    }
}
pub(super) fn enabled() -> bool {
    DENY_WARNINGS.get()
}
#[track_caller]
pub(super) fn assert_empty(warnings: &Warnings) {
    assert_eq!(warnings.count, 0, "unexpected Lua warnings: {warnings:#?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_binding_failure_in_handler_trips_fidelity_assertion() {
        let failure = std::panic::catch_unwind(|| {
            let _warnings = deny_warnings();
            let mut vm = Runtime::new().unwrap();
            vm.register("Fail", 1).unwrap();
            vm.execute(
                "synthetic handler",
                b"function EVENT_Broken(a) Fail() end",
                &mut |_, _| Ok(None),
            )
            .unwrap();
            vm.trigger_named("Broken", 0, &mut |_, _| {
                Err("synthetic binding failure".into())
            })
            .unwrap();
            assert_eq!(vm.warnings().count, 1);
            assert!(vm.warnings().messages[0].contains("synthetic binding failure"));
            // Gameplay continued successfully; dropping this VM must fail.
        })
        .unwrap_err();
        let message = failure.downcast_ref::<String>().unwrap();
        assert!(message.contains("unexpected Lua warnings"));
        assert!(message.contains("synthetic binding failure"));
        assert!(!enabled(), "the assertion guard must restore its policy");
        // A subsequent VM on the same test thread does not inherit the guard.
        let mut vm = Runtime::new().unwrap();
        vm.execute(
            "allowed diagnostic",
            b"_ALERT('intentional')",
            &mut |_, _| Ok(None),
        )
        .unwrap();
    }

    #[test]
    fn warning_storage_is_bounded_and_isolated_between_vms() {
        let mut first = Runtime::new().unwrap();
        let mut second = Runtime::new().unwrap();
        let message = "x".repeat(4096);
        first
            .execute(
                "many diagnostics",
                format!("_ALERT('{message}'); for i=2,20 do _ALERT(i) end").as_bytes(),
                &mut |_, _| Ok(None),
            )
            .unwrap();
        second
            .execute("other VM", b"_ALERT('second')", &mut |_, _| Ok(None))
            .unwrap();
        let warnings = first.warnings();
        assert_eq!(warnings.count, 20);
        assert_eq!(warnings.messages.len(), 8);
        assert_eq!(warnings.messages[0].len(), 1023);
        assert_eq!(&warnings.messages[1..], ["2", "3", "4", "5", "6", "7", "8"]);
        assert_eq!(
            second.warnings(),
            Warnings {
                count: 1,
                messages: vec!["second".into()]
            }
        );
        // Readback never consumes evidence.
        assert_eq!(first.warnings(), warnings);
    }

    #[test]
    fn nested_scopes_restore_policy_and_clean_vms_pass() {
        assert!(!enabled());
        {
            let _outer = deny_warnings();
            {
                let _inner = deny_warnings();
                Runtime::new().unwrap().assert_no_warnings();
            }
            assert!(enabled());
        }
        assert!(!enabled());
    }
}
