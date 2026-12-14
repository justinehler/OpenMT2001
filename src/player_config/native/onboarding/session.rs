//! The setup process's end of the conversation with the window. The window is
//! a helper process (this same program, started with `ENV` set); `Link` is
//! what setup needs from it, so the questions can be tested without one.
use super::protocol::{self, FromWindow, ToWindow};
use std::{
    io::{BufReader, Write as _},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

/// How long a window gets to appear before setup asks another way.
const START_LIMIT: Duration = Duration::from_secs(15);

pub(in crate::player_config::native) enum Poll {
    Message(FromWindow),
    /// Nothing yet.
    Idle,
    /// The window is closed or gone.
    Gone,
}

pub(in crate::player_config::native) trait Link {
    /// Waits up to `wait` for the next message.
    fn poll(&mut self, wait: Duration) -> Poll;
    /// `false` once the window is gone.
    fn send(&mut self, message: &ToWindow) -> bool;
}

/// The window as a helper process.
pub(super) struct ProcessLink {
    // Dropped first: closing the pipe tells the window to finish.
    outgoing: Option<Sender<String>>,
    incoming: Receiver<FromWindow>,
    open: Arc<AtomicBool>,
    child: Option<Child>,
}

/// Starts the window and waits until it is on screen. `Err` is a plain reason
/// no window could be shown; nothing has been asked of the person yet.
pub(super) fn open() -> Result<Box<dyn Link>, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut child = Command::new(exe)
        .env(super::ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Setup could not open its window: {error}."))?;
    let stdout = child.stdout.take().ok_or("Missing window output")?;
    let mut stdin = child.stdin.take().ok_or("Missing window input")?;
    let stderr = child.stderr.take();
    let open = Arc::new(AtomicBool::new(true));

    let (incoming_sender, incoming) = channel();
    std::thread::Builder::new()
        .name("setup-window-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(line) = protocol::read_line(&mut reader) {
                if let Some(message) = protocol::decode::<FromWindow>(&line)
                    && incoming_sender.send(message).is_err()
                {
                    return;
                }
            }
        })
        .map_err(|error| error.to_string())?;

    let reason = stderr.map(|stderr| {
        let (sender, receiver) = channel();
        let _ = std::thread::Builder::new()
            .name("setup-window-errors".into())
            .spawn(move || {
                // Keep the first words for the reason a window failed, and
                // keep reading so a chatty window never blocks on a full pipe.
                let mut kept = Vec::new();
                let mut stderr = stderr;
                let mut chunk = [0u8; 1024];
                while let Ok(read) = std::io::Read::read(&mut stderr, &mut chunk) {
                    if read == 0 {
                        break;
                    }
                    if kept.len() < 4096 {
                        kept.extend_from_slice(&chunk[..read]);
                    }
                }
                let _ = sender.send(String::from_utf8_lossy(&kept).into_owned());
            });
        receiver
    });

    let (outgoing, outgoing_receiver) = channel::<String>();
    let writer_open = open.clone();
    std::thread::Builder::new()
        .name("setup-window-writer".into())
        .spawn(move || {
            for line in outgoing_receiver {
                if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
                    writer_open.store(false, Ordering::Relaxed);
                    return;
                }
            }
        })
        .map_err(|error| error.to_string())?;

    let mut link = ProcessLink {
        outgoing: Some(outgoing),
        incoming,
        open,
        child: Some(child),
    };
    let started = Instant::now();
    loop {
        match link.poll(Duration::from_millis(100)) {
            Poll::Message(FromWindow::Ready) => return Ok(Box::new(link)),
            Poll::Message(_) | Poll::Idle if started.elapsed() < START_LIMIT => {}
            _ => {
                let reason = reason
                    .and_then(|reason| reason.recv_timeout(Duration::from_millis(500)).ok())
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty());
                return Err(match reason {
                    Some(reason) => format!(
                        "Setup could not open its window: {}",
                        crate::player_config::plain_error::plain(&reason)
                    ),
                    None => "Setup could not open its window.".to_owned(),
                });
            }
        }
    }
}

impl Link for ProcessLink {
    fn poll(&mut self, wait: Duration) -> Poll {
        match self.incoming.recv_timeout(wait) {
            Ok(message) => Poll::Message(message),
            Err(RecvTimeoutError::Timeout) => {
                if self.alive() {
                    Poll::Idle
                } else {
                    Poll::Gone
                }
            }
            Err(RecvTimeoutError::Disconnected) => Poll::Gone,
        }
    }
    fn send(&mut self, message: &ToWindow) -> bool {
        if !self.alive() {
            return false;
        }
        let Some(line) = protocol::encode(message) else {
            return false;
        };
        self.outgoing
            .as_ref()
            .is_some_and(|sender| sender.send(line).is_ok())
    }
}
impl ProcessLink {
    fn alive(&mut self) -> bool {
        self.open.load(Ordering::Relaxed)
            && self
                .child
                .as_mut()
                .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
}
impl Drop for ProcessLink {
    fn drop(&mut self) {
        self.outgoing.take();
        let Some(mut child) = self.child.take() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        // Reaping must never hold up closing setup.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
