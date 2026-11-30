use super::{Request, State};
use crate::human_dialog::Reply;
use std::sync::{Arc, Mutex, MutexGuard};

/// The live worker and renderer share one modal queue. The worker delivers
/// timeout callbacks during the list walk; rendering never replays them from
/// a cumulative clock sample. Standalone/menu queues keep their local driver.
#[derive(Clone, Default)]
pub struct SharedState {
    state: Arc<Mutex<State>>,
    worker_owned: bool,
}

impl std::fmt::Debug for SharedState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedState")
            .field("worker_owned", &self.worker_owned)
            .finish_non_exhaustive()
    }
}

impl PartialEq for SharedState {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state) && self.worker_owned == other.worker_owned
    }
}

impl SharedState {
    pub fn for_worker() -> Self {
        Self {
            worker_owned: true,
            ..Self::default()
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("modal queue poisoned")
    }
    pub fn worker_owned(&self) -> bool {
        self.worker_owned
    }
    pub fn request(&self) -> Option<Request> {
        self.lock().request()
    }
    pub fn visible(&self) -> bool {
        self.lock().visible()
    }
    pub fn blocks_controls(&self) -> bool {
        self.lock().blocks_controls()
    }
    pub fn input_captured(&self) -> bool {
        self.lock().input_captured()
    }
    pub fn cursor(&mut self, point: [f32; 2]) {
        self.lock().cursor(point);
    }
    pub fn cancel_press(&mut self) {
        self.lock().cancel_press();
    }
    pub fn take_dialog_replies(&mut self) -> Vec<Reply> {
        self.lock().take_dialog_replies()
    }
    pub fn dialog_mouse(&mut self, down: bool, buttons: &[[f32; 4]]) {
        self.lock().dialog_mouse(down, buttons);
    }
    pub fn request_left_button(&mut self, down: bool, bounds: [f32; 4]) -> Option<u32> {
        self.lock().request_left_button(down, bounds)
    }
    pub fn submit(&mut self, request: Request) -> Option<Request> {
        if self.worker_owned {
            None
        } else {
            self.lock().submit(request)
        }
    }
    pub fn finish_dismiss(&mut self, requests: Vec<Request>) {
        if !self.worker_owned {
            self.lock().finish_dismiss(requests);
        }
    }
    pub fn apply_requests(&mut self, requests: Vec<Request>, closes: &[usize]) {
        if !self.worker_owned {
            self.lock().apply_requests(requests, closes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timed(context: u32) -> Request {
        Request {
            script: None,
            dialog: Some(crate::human_dialog::Dialog {
                timeout_ticks: Some(0),
                context,
                ..Default::default()
            }),
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        }
    }

    #[test]
    fn worker_and_renderer_share_expiry_without_replaying_snapshot_requests_or_closes() {
        let worker = SharedState::for_worker();
        let mut renderer = worker.clone();
        worker.lock().submit(timed(17));
        worker.lock().submit(timed(29));
        // Status payloads and callback replies still carry the requests for
        // other consumers; the shared live presenter must not admit them twice.
        renderer.apply_requests(vec![timed(17), timed(29)], &[]);
        assert_eq!(worker.lock().slots.iter().filter(|s| s.active).count(), 2);
        assert_eq!(
            worker.lock().timeout_event(),
            Some(super::super::TimeoutEvent::Dialog(Reply {
                callback: 0,
                context: 17,
                button: 0,
            }))
        );
        assert!(!renderer.visible());
        assert!(renderer.take_dialog_replies().is_empty());
        worker.lock().finish_dismiss(vec![]);
        renderer.finish_dismiss(vec![]);
        assert_eq!(renderer.request().unwrap().dialog.unwrap().context, 29);
        assert!(renderer.visible());
    }

    #[test]
    fn timeout_visit_does_not_steal_an_input_reply_awaiting_its_callback() {
        let worker = SharedState::for_worker();
        let mut renderer = worker.clone();
        worker.lock().submit(timed(17));
        renderer.lock().dialog_button(0); // Default dialog has no buttons.
        renderer.lock().dialog_event1([false; 2]);
        renderer.lock().dialog_event1([true, false]);
        assert_eq!(worker.lock().timeout_event(), None);
        assert_eq!(renderer.take_dialog_replies().len(), 1);
    }
}
