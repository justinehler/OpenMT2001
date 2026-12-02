//! Bounded subprocess coordination; tests need neither a GPU nor an OS dialog.
use std::{
    io,
    process::Child,
    sync::mpsc::{Receiver, SyncSender, channel},
    time::{Duration, Instant},
};

const START_FAILURE: &str = "Setup could not open its progress window. No files were copied. Try setup again; if this repeats, check that your graphics driver is working.";
pub(super) fn ready(receiver: &Receiver<bool>, timeout: Duration) -> Result<(), String> {
    match receiver.recv_timeout(timeout) {
        Ok(true) => Ok(()),
        _ => Err(START_FAILURE.into()),
    }
}
pub(super) type Update = (String, std::sync::mpsc::Sender<bool>);
pub(super) fn update(sender: &SyncSender<Update>, text: String, timeout: Duration) -> bool {
    let (sent, received) = channel();
    sender.try_send((text, sent)).is_ok() && received.recv_timeout(timeout).unwrap_or(false)
}
trait Process {
    fn exited(&mut self) -> io::Result<bool>;
    fn terminate(&mut self) -> io::Result<()>;
}
impl Process for Child {
    fn exited(&mut self) -> io::Result<bool> {
        self.try_wait().map(|exit| exit.is_some())
    }
    fn terminate(&mut self) -> io::Result<()> {
        self.kill()
    }
}
fn wait(process: &mut impl Process, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if process.exited().unwrap_or(false) {
            return true;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}
fn stop(process: &mut impl Process, grace: Duration, after_kill: Duration) -> bool {
    if wait(process, grace) {
        return true;
    }
    let _ = process.terminate();
    wait(process, after_kill)
}
pub(super) struct ManagedChild(pub Option<Child>);
impl Drop for ManagedChild {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            child.stdin.take();
            if stop(&mut child, Duration::from_secs(2), Duration::from_secs(1)) {
                return;
            }
            // Reap a suspended/uninterruptible child away from the setup thread.
            // Closing setup must never wait indefinitely for its UI helper.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, sync::mpsc::sync_channel};
    struct FakeProcess {
        states: VecDeque<io::Result<bool>>,
        kills: usize,
    }
    impl Process for FakeProcess {
        fn exited(&mut self) -> io::Result<bool> {
            self.states.pop_front().unwrap_or(Ok(false))
        }
        fn terminate(&mut self) -> io::Result<()> {
            self.kills += 1;
            Ok(())
        }
    }
    #[test]
    fn progress_startup_has_a_deadline_and_reports_that_nothing_was_copied() {
        let (_sender, receiver) = channel();
        let error = ready(&receiver, Duration::ZERO).unwrap_err();
        assert!(error.contains("No files were copied"));
        assert!(error.contains("Try setup again"));
    }
    #[test]
    fn progress_startup_accepts_only_a_successful_handshake() {
        for value in [false, true] {
            let (sender, receiver) = channel();
            sender.send(value).unwrap();
            assert_eq!(ready(&receiver, Duration::ZERO).is_ok(), value);
        }
    }
    #[test]
    fn a_wedged_progress_child_is_terminated_without_an_unbounded_wait() {
        let mut child = FakeProcess {
            states: [Ok(false), Ok(false)].into(),
            kills: 0,
        };
        assert!(!stop(&mut child, Duration::ZERO, Duration::ZERO));
        assert_eq!(child.kills, 1);
    }
    #[test]
    fn an_exited_child_is_not_killed_and_a_terminated_child_is_reaped() {
        let mut child = FakeProcess {
            states: [Ok(true)].into(),
            kills: 0,
        };
        assert!(stop(&mut child, Duration::ZERO, Duration::ZERO));
        assert_eq!(child.kills, 0);
        let mut child = FakeProcess {
            states: [Ok(false), Ok(true)].into(),
            kills: 0,
        };
        assert!(stop(&mut child, Duration::ZERO, Duration::ZERO));
        assert_eq!(child.kills, 1);
    }
    #[test]
    fn a_blocked_pipe_or_a_dead_writer_cancels_extraction_instead_of_hanging() {
        let (sender, receiver) = sync_channel(1);
        assert!(!update(&sender, "invented update".into(), Duration::ZERO));
        assert!(!update(&sender, "another update".into(), Duration::ZERO));
        drop(receiver);
        assert!(!update(&sender, "last update".into(), Duration::ZERO));
    }
}
