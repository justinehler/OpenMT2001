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

/// Owned presentation of one visible head. Its state has no shared queue or
/// guard, so text layout and GPU preparation cannot block the worker.
pub struct Snapshot {
    state: State,
    generation: u64,
}

impl Snapshot {
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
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
        match self.state.lock() {
            Ok(state) => state,
            Err(error) => error.into_inner(),
        }
    }
    /// Sample visibility, input and the head together, updating its cursor in
    /// the same critical section. Hidden or empty heads have nothing to draw.
    pub fn snapshot(&self, point: [f32; 2]) -> Option<Snapshot> {
        let mut state = self.lock();
        state.cursor(point);
        if !state.visible() {
            return None;
        }
        let mut head = state.slots[state.head?].clone();
        head.request.as_ref()?;
        head.next = None;
        Some(Snapshot {
            generation: state.head_generation,
            state: State {
                literal_body: state.literal_body.clone(),
                pressed_dialog: state.pressed_dialog,
                slots: [
                    head,
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ],
                head: Some(0),
                last: Some(0),
                cursor: state.cursor,
                pressed: state.pressed,
                controls_blocked: state.controls_blocked,
                keys_armed: state.keys_armed,
                ..Default::default()
            },
        })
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
    pub fn dialog_mouse(&mut self, generation: u64, down: bool, buttons: &[[f32; 4]]) {
        let mut state = self.lock();
        if state.head_generation != generation {
            state.invalidate_head_input();
            return;
        }
        state.dialog_mouse(down, buttons);
    }
    pub fn request_left_button(
        &mut self,
        generation: u64,
        down: bool,
        bounds: [f32; 4],
    ) -> Option<u32> {
        let mut state = self.lock();
        if state.head_generation != generation {
            state.invalidate_head_input();
            return None;
        }
        state.request_left_button(down, bounds)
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

    #[test]
    fn stale_mouse_down_cannot_arm_the_successor_head() {
        for dialog in [false, true] {
            let worker = SharedState::for_worker();
            let mut ui = worker.clone();
            let request = |context| {
                let mut request = timed(context);
                if dialog {
                    request.dialog.as_mut().unwrap().button_count = 1;
                } else {
                    request.dialog = None;
                    request.dismissal_id = context;
                }
                request
            };
            worker.lock().submit(request(17));
            worker.lock().submit(request(29));
            let old = ui.snapshot([5.; 2]).unwrap();
            worker.lock().finish_dismiss(vec![]);
            let bounds = [0., 0., 10., 10.];
            if dialog {
                ui.dialog_mouse(old.generation(), true, &[bounds]);
            } else {
                assert_eq!(ui.request_left_button(old.generation(), true, bounds), None);
            }
            let current = ui.snapshot([5.; 2]).unwrap();
            assert_ne!(old.generation(), current.generation());
            assert!(!current.state().input_captured());
            assert!(!current.state().keys_armed);
            if dialog {
                ui.dialog_mouse(current.generation(), false, &[bounds]);
            } else {
                assert_eq!(
                    ui.request_left_button(current.generation(), false, bounds),
                    None
                );
            }
            assert!(ui.take_dialog_replies().is_empty());
            assert_eq!(ui.request(), Some(request(29)));
        }
    }

    #[test]
    fn expiry_close_and_promotion_invalidate_input_generations() {
        let worker = SharedState::for_worker();
        worker.lock().submit(timed(17));
        let admitted = worker.snapshot([0.; 2]).unwrap().generation();
        assert!(worker.lock().take_promotion());
        let promoted = worker.snapshot([0.; 2]).unwrap().generation();
        assert_ne!(admitted, promoted);
        assert!(worker.lock().timeout_event().is_some());
        assert_ne!(worker.lock().head_generation, promoted);
        assert!(worker.snapshot([0.; 2]).is_none());
        worker.lock().finish_dismiss(vec![]);
        let closed = worker.lock().head_generation;
        worker.lock().submit(timed(29)); // Reuses the same allocation.
        assert_ne!(worker.snapshot([0.; 2]).unwrap().generation(), closed);
        let before_clear = worker.snapshot([0.; 2]).unwrap().generation();
        worker.lock().clear();
        assert!(worker.snapshot([0.; 2]).is_none());
        worker.lock().submit(timed(41));
        assert_ne!(worker.snapshot([0.; 2]).unwrap().generation(), before_clear);
    }

    #[test]
    fn snapshots_release_the_queue_and_keep_owned_presentation_state() {
        let worker = SharedState::for_worker();
        worker.lock().submit(timed(17));
        let snapshot = worker.snapshot([5.; 2]).unwrap();
        let mut state = worker.state.try_lock().unwrap();
        state.timeout_event();
        state.finish_dismiss(vec![]);
        drop(state);
        assert!(worker.snapshot([0.; 2]).is_none());
        assert_eq!(snapshot.state().cursor, [5.; 2]);
        assert_eq!(
            snapshot.state().request().unwrap().dialog.unwrap().context,
            17
        );
    }

    #[test]
    fn poisoned_queue_recovers_its_inner_state() {
        let worker = SharedState::for_worker();
        let result = std::panic::catch_unwind(|| {
            let mut state = worker.lock();
            state.submit(timed(17));
            panic!("synthetic interrupted queue update");
        });
        assert!(result.is_err());
        assert!(worker.state.is_poisoned());
        assert_eq!(worker.request().unwrap().dialog.unwrap().context, 17);
        worker.lock().finish_dismiss(vec![]);
        assert!(worker.request().is_none());
    }
}
