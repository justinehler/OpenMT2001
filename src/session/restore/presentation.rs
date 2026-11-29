//! Synchronous presentation boundary for native save consumers. The worker
//! owns the Session; the receiver borrows its UI objects while servicing a
//! request. Neither side needs to lock or query the other's retained state.
use std::sync::mpsc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    InterfaceMode(i32),
    Camera { index: usize, record: [u8; 196] },
}

pub struct Port(mpsc::Sender<Request>);
pub struct Inbox(mpsc::Receiver<Request>);
pub struct Request {
    pub command: Command,
    reply: mpsc::SyncSender<Result<(), String>>,
}

pub fn channel() -> (Port, Inbox) {
    let (sender, receiver) = mpsc::channel();
    (Port(sender), Inbox(receiver))
}

pub(super) fn validate_order(
    save: &crate::save::SaveFile<'_>,
    port: Option<&Port>,
) -> Result<(), String> {
    // The detached pool loader has historically accepted these permutations.
    // Only a caller claiming synchronous presentation must reject records it
    // cannot consume on their original side of queue/auction callbacks.
    if port.is_none() {
        return Ok(());
    }
    let mut tail = false;
    for section in &save.sections {
        match section.tag {
            0x4000 | 0x8000 => tail = true,
            0x100 | 0x100000 | 0x200 | 0x400 if tail => {
                return Err("timing/camera records after queue or auction require an ordered load dispatcher".into());
            }
            _ => {}
        }
    }
    Ok(())
}

impl Port {
    /// Completion means the real consumer has finished, including camera
    /// setters. Sending a queued effect and acknowledging it early is invalid.
    pub fn execute(&self, command: Command) -> Result<(), String> {
        let (reply, answer) = mpsc::sync_channel(0);
        self.0
            .send(Request { command, reply })
            .map_err(|_| "load presentation receiver disconnected")?;
        answer
            .recv()
            .map_err(|_| "load presentation request was not acknowledged")?
    }
}

impl Inbox {
    /// Called by the UI event loop while the load worker is waiting. The
    /// consumer must use retained UI resources without calling that worker.
    pub fn try_service(
        &self,
        consume: impl FnOnce(&Command) -> Result<(), String>,
    ) -> Result<bool, String> {
        match self.0.try_recv() {
            Ok(request) => {
                let result = consume(&request.command);
                request.complete(result);
                Ok(true)
            }
            Err(mpsc::TryRecvError::Empty) => Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("load presentation worker disconnected".into())
            }
        }
    }
}

impl Request {
    pub fn complete(self, result: Result<(), String>) {
        // Cancellation drops the worker's receiver; never wait for it again.
        let _ = self.reply.send(result);
    }
}

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod tests;
