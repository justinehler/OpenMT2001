//! Bounded external decoding. Never execute the original game's programs.
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
thread_local! { static CANCELLATION: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) }; }
/// Scope decoding to the lifetime of the loading window; workers retain a
/// cancellation flag without sharing process handles or running shell commands.
pub fn cancellable<T>(cancel: Arc<AtomicBool>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CANCELLATION.with(|current| current.replace(self.0.take()));
        }
    }
    let _restore = Restore(CANCELLATION.with(|current| current.replace(Some(cancel))));
    work()
}

fn read_limited(mut input: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("decoder output exceeded the size limit".into());
    }
    Ok(bytes)
}

/// Bounds both pipes and elapsed time. Pipe readers are independent, so a full
/// stderr pipe cannot deadlock a decoder whose stdout is still being read.
pub fn capture(command: &mut Command, timeout: Duration, limit: usize) -> Result<Vec<u8>, String> {
    let cancel = CANCELLATION.with(|current| current.borrow().clone());
    if cancel
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Err("decoder cancelled".into());
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("could not start the decoder: {e}"))?;
    let (sender, receiver) = mpsc::channel();
    let stdout = child.stdout.take().ok_or("decoder output pipe missing")?;
    let stderr = child.stderr.take().ok_or("decoder error pipe missing")?;
    for (is_stdout, pipe_limit, pipe) in [
        (true, limit, Box::new(stdout) as Box<dyn Read + Send>),
        (false, 64 * 1024, Box::new(stderr) as Box<dyn Read + Send>),
    ] {
        let sender = sender.clone();
        std::thread::spawn(move || {
            let _ = sender.send((is_stdout, read_limited(pipe, pipe_limit)));
        });
    }
    drop(sender);
    let result = collect(&receiver, timeout, || {
        if cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err("decoder cancelled".into());
        }
        child
            .try_wait()
            .map(|status| status.map(|status| status.success()))
            .map_err(|e| e.to_string())
    });
    if result.is_err() {
        let _ = child.kill();
    }
    // Reaping runs separately: an OS refusing termination cannot block launch.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    result
}
type PipeResult = (bool, Result<Vec<u8>, String>);
fn collect(
    receiver: &mpsc::Receiver<PipeResult>,
    timeout: Duration,
    mut status: impl FnMut() -> Result<Option<bool>, String>,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let mut output = None;
    let mut errors = None;
    'collect: loop {
        while let Ok((is_stdout, result)) = receiver.try_recv() {
            match result {
                Ok(bytes) if is_stdout => output = Some(bytes),
                Ok(bytes) => errors = Some(bytes),
                Err(error) => break 'collect Err(error),
            }
        }
        match status() {
            Ok(Some(status)) if output.is_some() && errors.is_some() => {
                break if status {
                    Ok(output.take().unwrap())
                } else {
                    // Do not expose text from a supplied movie in a public log.
                    Err("decoder exited unsuccessfully".into())
                };
            }
            Err(error) => break Err(error),
            _ => {}
        }
        if Instant::now() >= deadline {
            break Err("decoder did not finish before the time limit".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
pub fn record_unavailable(report: &crate::executable::notice::Report, reason: &str) {
    // The technical reason is for the log; the player reads the plain sentence.
    if report.record_new(
        "Movies or compressed music skipped",
        crate::content_notice::MOVIES_AND_MUSIC,
        crate::executable::notice::State::Missing,
        crate::content_notice::MOVIES_AND_MUSIC_REMEDY,
    ) {
        eprintln!("openmt2001: game files: movies or compressed music skipped: {reason}");
    }
}

/// A music file or its folder is not in the game files. FFmpeg is not at fault,
/// so the player is told the files are missing, and the log names the path.
pub fn record_missing_music(report: &crate::executable::notice::Report, reason: &str) {
    if report.record_new(
        "Music files missing",
        crate::content_notice::MUSIC_FILES_MISSING,
        crate::executable::notice::State::Missing,
        crate::content_notice::MUSIC_FILES_MISSING_REMEDY,
    ) {
        eprintln!("openmt2001: game files: music files missing: {reason}");
    }
}

/// Movies/music are optional; keep gameplay available when decoding fails.
pub fn optional_audio(
    report: &crate::executable::notice::Report,
    decoded: Result<Vec<f32>, String>,
) -> Vec<f32> {
    match decoded {
        Ok(samples) => samples,
        Err(_) => {
            record_unavailable(
                report,
                "FFmpeg is missing, blocked or could not decode this media.",
            );
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversized_output_is_rejected_at_the_boundary() {
        assert_eq!(
            read_limited(std::io::Cursor::new([1, 2, 3]), 3).unwrap(),
            [1, 2, 3]
        );
        assert!(
            read_limited(std::io::Cursor::new([1, 2, 3, 4]), 3)
                .unwrap_err()
                .contains("size limit")
        );
    }
    #[test]
    fn unavailable_decoder_is_optional_and_reports_once() {
        let report = crate::executable::notice::Report::default();
        for _ in 0..3 {
            assert!(optional_audio(&report, Err("blocked".into())).is_empty());
        }
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert!(notices[0].remedy.contains("Extract the download again"));
        assert!(notices[0].remedy.contains("Windows"));
        assert!(notices[0].remedy.contains("macOS"));
        assert_eq!(optional_audio(&report, Ok(vec![0.5])), [0.5]);
    }
    #[test]
    fn missing_helper_is_reported_without_launching_a_shell() {
        let scratch = tempfile::tempdir().unwrap();
        let error = capture(
            &mut Command::new(scratch.path().join("absent decoder")),
            Duration::ZERO,
            64,
        )
        .unwrap_err();
        assert!(error.contains("could not start"));
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    #[test]
    fn stalled_decoder_and_open_pipes_have_a_deadline() {
        let (sender, receiver) = mpsc::channel();
        assert!(
            collect(&receiver, Duration::ZERO, || Ok(None))
                .unwrap_err()
                .contains("time limit")
        );
        // Even an exited child must not wait forever for inherited pipe handles.
        sender.send((true, Ok(vec![1]))).unwrap();
        assert!(
            collect(&receiver, Duration::ZERO, || Ok(Some(true)))
                .unwrap_err()
                .contains("time limit")
        );
    }
    #[test]
    fn completed_failed_and_oversized_results_are_distinct() {
        let (sender, receiver) = mpsc::channel();
        sender.send((true, Ok(vec![1, 2]))).unwrap();
        sender.send((false, Ok(vec![]))).unwrap();
        assert_eq!(
            collect(&receiver, Duration::ZERO, || Ok(Some(true))).unwrap(),
            [1, 2]
        );
        sender.send((true, Err("size limit".into()))).unwrap();
        assert_eq!(
            collect(&receiver, Duration::ZERO, || Ok(None)).unwrap_err(),
            "size limit"
        );
        sender.send((true, Ok(vec![]))).unwrap();
        sender.send((false, Ok(vec![]))).unwrap();
        assert!(
            collect(&receiver, Duration::ZERO, || Ok(Some(false)))
                .unwrap_err()
                .contains("unsuccessfully")
        );
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    #[test]
    fn cancellation_prevents_spawning_a_decoder_and_scope_is_restored() {
        let cancel = Arc::new(AtomicBool::new(true));
        let error = cancellable(cancel, || {
            capture(&mut Command::new("absent-decoder"), Duration::ZERO, 0)
        })
        .unwrap_err();
        assert_eq!(error, "decoder cancelled");
        assert!(CANCELLATION.with(|current| current.borrow().is_none()));
    }
}
