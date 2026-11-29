//! Synchronous script calls share the Inbox's owner and lifetime. This channel
//! carries no camera state and is drained while the simulation waits in Lua.
use super::*;
use openmt2001::camera::script_api::{Handler, Request as ScriptRequest};

pub(super) struct Call {
    request: ScriptRequest,
    reply: mpsc::Sender<Result<Option<f64>, String>>,
}
impl Worker {
    pub fn script_handler(&self) -> Box<Handler> {
        let sender = self.script_sender.clone();
        let retired = Arc::clone(&self.retired);
        Box::new(move |request| {
            if retired.load(Ordering::Acquire) {
                return Err("script camera generation retired".into());
            }
            let (reply, response) = mpsc::channel();
            sender
                .send(Call { request, reply })
                .map_err(|_| "script camera owner disconnected")?;
            response
                .recv()
                .map_err(|_| "script camera owner dropped reply")?
        })
    }
}
impl Inbox {
    pub fn try_script(
        &mut self,
        apply: impl FnOnce(ScriptRequest) -> Result<Option<f64>, String>,
    ) -> Result<Service, String> {
        let call = match self.script_receiver.try_recv() {
            Ok(call) => call,
            Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => {
                return Ok(Service::Idle);
            }
        };
        let result = if let Some(error) = &self.failure {
            Err(error.clone())
        } else if !self.installed {
            Err("script camera requires completed Install".into())
        } else {
            apply(call.request)
        };
        let error = result.as_ref().err().cloned();
        call.reply
            .send(result)
            .map_err(|_| "script camera caller dropped reply")?;
        if let Some(error) = error {
            self.failure = Some(error.clone());
            return Err(error);
        }
        Ok(Service::Completed)
    }
}
