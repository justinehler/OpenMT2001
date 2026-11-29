//! Synchronous script calls share the Inbox's owner and lifetime. This channel
//! moves startup storage once, then carries operations while Lua waits.
use super::*;
use openmt2001::camera::script_api::{Handler, Request as ScriptRequest};

pub(super) struct Call {
    request: ScriptRequest,
    reply: mpsc::Sender<Result<Option<f64>, String>>,
    expires: std::time::Instant,
}
impl Worker {
    pub fn script_handler(&self) -> Box<Handler> {
        let sender = self.script_sender.clone();
        let retired = Arc::clone(&self.retired);
        script_handler(sender, retired, std::time::Duration::from_secs(5))
    }
}

fn script_handler(
    sender: mpsc::Sender<Call>,
    retired: Arc<AtomicBool>,
    timeout: std::time::Duration,
) -> Box<Handler> {
    Box::new(move |request| {
        if retired.load(Ordering::Acquire) {
            return Err("script camera generation retired".into());
        }
        let (reply, response) = mpsc::channel();
        let expires = std::time::Instant::now() + timeout;
        sender
            .stall_send(
                Call {
                    request,
                    reply,
                    expires,
                },
                openmt2001::stall_site!("script camera send"),
            )
            .map_err(|_| "script camera owner disconnected")?;
        // Keep one stall stage across the retirement polling slices: resetting
        // its heartbeat every 20ms would hide the complete blocked Lua call.
        let _stage = openmt2001::stall_stage!("script camera reply");
        loop {
            if retired.load(Ordering::Acquire) {
                return Err("script camera generation retired".into());
            }
            let remaining = expires.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err("script camera owner did not service request within 5 seconds".into());
            }
            match response.recv_timeout(remaining.min(std::time::Duration::from_millis(20))) {
                Ok(result) => {
                    if retired.load(Ordering::Acquire) {
                        return Err("script camera generation retired".into());
                    }
                    return result;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(if retired.load(Ordering::Acquire) {
                        "script camera generation retired"
                    } else {
                        "script camera owner dropped reply"
                    }
                    .into());
                }
            }
        }
    })
}
impl Inbox {
    pub fn try_script(
        &mut self,
        apply: impl FnOnce(ScriptRequest) -> Result<Option<f64>, String>,
    ) -> Result<Service, String> {
        if let Some(state) = self.script_initial.take() {
            apply(state.into_request())?;
            return Ok(Service::Completed);
        }
        let call = match self.script_receiver.try_recv() {
            Ok(call) => call,
            Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => {
                return Ok(Service::Idle);
            }
        };
        // A timed-out caller must not leave a delayed mutation in the queue.
        if std::time::Instant::now() >= call.expires {
            let _ = call.reply.send(Err("script camera request expired".into()));
            return Ok(Service::Completed);
        }
        let result = if self.retired.load(Ordering::Acquire) {
            Err("script camera generation retired".into())
        } else if let Some(error) = &self.failure {
            Err(error.clone())
        } else if !self.installed {
            Err("script camera requires completed Install".into())
        } else {
            apply(call.request)
        };
        // Lua errors belong to this call, never to the camera generation.
        // A caller may have timed out or shut down while apply was running.
        let _ = call.reply.send(result);
        Ok(Service::Completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::camera::script_api::Property;
    use std::{thread, time::Duration};

    #[test]
    fn failed_script_request_does_not_poison_camera_generation() {
        let (worker, mut inbox) = channel(1);
        inbox.installed = true;
        let mut handler = worker.script_handler();
        let caller = thread::spawn(move || {
            assert_eq!(
                handler(ScriptRequest::Get(Property::X)),
                Err("bad script call".into())
            );
            assert_eq!(handler(ScriptRequest::Get(Property::Y)).unwrap(), Some(12.));
        });
        for result in [Err("bad script call".into()), Ok(Some(12.))] {
            let call = inbox
                .script_receiver
                .recv_timeout(Duration::from_secs(1))
                .unwrap();
            // Put the observed request back to exercise the actual Inbox path.
            worker.script_sender.send(call).unwrap();
            assert_eq!(inbox.try_script(|_| result).unwrap(), Service::Completed);
            assert!(inbox.failure.is_none());
        }
        caller.join().unwrap();
    }

    #[test]
    fn retirement_wakes_pending_script_even_when_reply_sender_is_retained() {
        let (worker, inbox) = channel(2);
        let mut handler = worker.script_handler();
        let (done, completed) = mpsc::channel();
        let caller =
            thread::spawn(move || done.send(handler(ScriptRequest::Get(Property::X))).unwrap());
        let in_flight = inbox
            .script_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
        inbox.retire();
        assert!(
            completed
                .recv_timeout(Duration::from_secs(1))
                .unwrap()
                .unwrap_err()
                .contains("retired")
        );
        drop(in_flight);
        caller.join().unwrap();
    }

    #[test]
    fn undrawn_window_times_out_and_does_not_apply_expired_mutation() {
        let (worker, mut inbox) = channel(3);
        inbox.installed = true;
        let mut handler = script_handler(
            worker.script_sender.clone(),
            Arc::clone(&worker.retired),
            Duration::from_millis(25),
        );
        let caller =
            thread::spawn(move || handler(ScriptRequest::Set(Property::X, 99f32.to_bits())));
        assert!(
            caller
                .join()
                .unwrap()
                .unwrap_err()
                .contains("did not service")
        );
        assert_eq!(
            inbox
                .try_script(|_| panic!("expired write must not run"))
                .unwrap(),
            Service::Completed
        );
        assert!(inbox.failure.is_none());
    }
}
