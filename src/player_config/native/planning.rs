//! Only read-only checks belong here. Dropping a cancelled receiver never
//! publishes a plan, writes settings, or waits for a stalled filesystem read.
use super::super::disc::progress::ProgressWindow;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Duration,
};

pub(super) fn run<T: Send + 'static>(
    mut window: Option<ProgressWindow>,
    check: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Option<T>, String> {
    if window.is_none() {
        return check().map(Some);
    }
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("setup-file-check".into())
        .spawn(move || {
            let _ = sender.send(check());
        })
        .map_err(|error| {
            format!("Setup could not start checking your files: {error}. Try setup again.")
        })?;
    wait(&receiver, || {
        window.as_mut().is_none_or(ProgressWindow::is_running)
    })
}
fn wait<T>(
    receiver: &Receiver<Result<T, String>>,
    mut keep_running: impl FnMut() -> bool,
) -> Result<Option<T>, String> {
    loop {
        if !keep_running() {
            return Ok(None);
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => {
                if !keep_running() {
                    return Ok(None);
                }
                return result.map(Some);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(
                "Setup could not finish checking these files. Try choosing your game files again."
                    .into(),
            ),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closing_feedback_returns_without_waiting_for_a_blocked_read() {
        let (release, blocked) = mpsc::channel();
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            blocked.recv().unwrap();
            let _ = sender.send(Ok(73));
        });
        assert_eq!(wait(&receiver, || false).unwrap(), None);
        // The read can finish later without publishing its abandoned result.
        drop(receiver);
        release.send(()).unwrap();
        worker.join().unwrap();
    }
    #[test]
    fn cancellation_wins_over_an_already_finished_check() {
        let (sender, receiver) = mpsc::channel();
        sender.send(Ok(73)).unwrap();
        let mut polls = [true, false].into_iter();
        assert_eq!(wait(&receiver, || polls.next().unwrap()).unwrap(), None);
    }
    #[test]
    fn a_finished_check_preserves_its_result_and_errors() {
        for result in [Ok(73), Err("invented read failure".into())] {
            let (sender, receiver) = mpsc::channel();
            sender.send(result.clone()).unwrap();
            assert_eq!(wait(&receiver, || true), result.map(Some));
        }
    }
    #[test]
    fn failed_workers_give_an_engine_worded_retry_message() {
        let (sender, receiver) = mpsc::channel::<Result<(), String>>();
        drop(sender);
        let error = wait(&receiver, || true).unwrap_err();
        assert!(error.contains("could not finish checking"));
        assert!(error.contains("Try choosing your game files again"));
    }
    #[test]
    fn missing_status_ui_still_runs_the_check_without_a_worker() {
        assert_eq!(run(None, || Ok::<_, String>(73)).unwrap(), Some(73));
    }
}
