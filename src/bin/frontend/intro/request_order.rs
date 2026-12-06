//! Order in which the city worker takes its requests.
//!
//! The worker is a single thread and one request is served per loop turn. A
//! click (Options, planner quote, selection, ...) used to queue behind every
//! per-rendered-frame scene request sent before it (`Vehicles` and `Transport`
//! catch the simulation up first, `Residents` and `ResidentMarkers` build
//! layers, `Inspect` rebuilds the scene snapshot), so the click was
//! acknowledged only after all of them: seconds on a slow host.
//!
//! Rule: the loop drains everything that has arrived and serves the first
//! request that is NOT a scene request, in arrival order. A scene request is
//! served when no other kind is waiting, or after it has been passed over
//! `MAX_PASSED` times in a row (so scene work cannot starve). Scene requests keep
//! their arrival order among themselves; every other request keeps its arrival
//! order among the others, including ticks (`LogicTick`), focus, saves, runs,
//! edits and answers; nothing but a scene request is ever overtaken.
//!
//! Scene requests: `Inspect` (scene/snapshot rebuild), `Residents`, `Vehicles`,
//! `Transport`, `ResidentMarkers`. They are not all pure reads: `Vehicles`
//! runs a simulation catch-up frame (and writes road poses), `Transport` and
//! `Inspect` advance presentation state of the transport scene. Overtaking
//! them is still sound because simulation time is wall-clock driven: the
//! milliseconds a skipped frame would have consumed are handed to the next
//! frame call, so no tick is lost or doubled; only the point between two
//! frames at which a click lands moves, by at most the time one scene request
//! takes. Every scene request is still answered, and the window never waits
//! for a scene reply.
//!
//! Everything else is served first: Options and Save, planner (Planning,
//! Build quote and Accept, BuildDrag, ClearBuildPreview), property rights and
//! offers, business operations and edits, selection reports, cards, human
//! dialog answers and prompts, auction buttons, statistics, chat, speed and
//! run controls, tutorial events, focus, camera turns, results, Status and
//! LogicTick, subscriptions (Watch*, ReportActivity).
//!
//! A request already running is never interrupted: only requests still in the
//! queue are reordered. A frame runs before a served request only when at
//! least one 16 ms period has passed since the previous one.
use super::FreshRequest;
use openmt2001::stall::ReceiverExt;
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    time::Duration,
};

/// How many times in a row a waiting scene request may be passed over by
/// other requests before it is served anyway.
pub(super) const MAX_PASSED: u32 = 8;

/// Presentation work that may wait for a click. See the module comment.
pub(super) fn is_scene(request: &FreshRequest) -> bool {
    matches!(
        request,
        FreshRequest::Inspect { .. }
            | FreshRequest::Residents { .. }
            | FreshRequest::Vehicles { .. }
            | FreshRequest::Transport { .. }
            | FreshRequest::ResidentMarkers { .. }
    )
}

// Handed out by value and consumed at once; boxing every request would add an
// allocation per worker turn for nothing.
#[allow(clippy::large_enum_variant)]
pub(super) enum Next {
    Request(FreshRequest),
    /// The wait ran out with nothing queued.
    Idle,
    /// Every sender is gone and the queue is empty.
    Closed,
}

#[derive(Default)]
pub(super) struct Backlog {
    held: VecDeque<FreshRequest>,
    passed: u32,
    closed: bool,
}

impl Backlog {
    /// Wait up to `wait` for a request when none is queued, take in everything
    /// that has arrived, then hand out the next one by the rule above.
    pub(super) fn next(&mut self, source: &Receiver<FreshRequest>, wait: Duration) -> Next {
        if self.held.is_empty() && !self.closed {
            match source
                .stall_recv_timeout(wait, openmt2001::stall_site!("FreshRequest recv_timeout"))
            {
                Ok(request) => self.held.push_back(request),
                Err(RecvTimeoutError::Timeout) => return Next::Idle,
                Err(RecvTimeoutError::Disconnected) => self.closed = true,
            }
        }
        while !self.closed {
            match source.try_recv() {
                Ok(request) => self.held.push_back(request),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.closed = true,
            }
        }
        match self.take() {
            Some(request) => Next::Request(request),
            None => Next::Closed,
        }
    }

    fn take(&mut self) -> Option<FreshRequest> {
        let front_is_scene = is_scene(self.held.front()?);
        if front_is_scene
            && self.passed < MAX_PASSED
            && let Some(other) = self.held.iter().position(|request| !is_scene(request))
        {
            self.passed += 1;
            return self.held.remove(other);
        }
        if front_is_scene {
            self.passed = 0;
        }
        self.held.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn scene() -> (
        FreshRequest,
        Receiver<Result<crate::vehicle_scene::Layer, String>>,
    ) {
        let (reply, answer) = mpsc::channel();
        (FreshRequest::Vehicles { reply }, answer)
    }

    fn name(request: &FreshRequest) -> &'static str {
        match request {
            FreshRequest::Vehicles { .. } => "vehicles",
            FreshRequest::Residents { .. } => "residents",
            FreshRequest::Transport { .. } => "transport",
            FreshRequest::Options { .. } => "options",
            FreshRequest::Planning { .. } => "planning",
            FreshRequest::Status { .. } => "status",
            FreshRequest::LogicTick(_) => "tick",
            FreshRequest::Run(_) => "run",
            FreshRequest::ToggleSpeed => "speed",
            FreshRequest::DismissMarketShare => "dismiss",
            _ => "other",
        }
    }

    fn drain(backlog: &mut Backlog, source: &Receiver<FreshRequest>) -> Vec<&'static str> {
        let mut order = Vec::new();
        while let Next::Request(request) = backlog.next(source, Duration::ZERO) {
            order.push(name(&request));
        }
        order
    }

    #[test]
    fn clicks_overtake_waiting_scene_requests_but_not_each_other() {
        let (tx, rx) = mpsc::channel();
        let (residents, _r) = mpsc::channel();
        let (transport, _t) = mpsc::channel();
        let (options, _o) = mpsc::channel();
        let (planning, _p) = mpsc::channel();
        let (tick, _k) = mpsc::channel();
        tx.send(scene().0).unwrap();
        tx.send(FreshRequest::Residents { reply: residents })
            .unwrap();
        tx.send(FreshRequest::Transport { reply: transport })
            .unwrap();
        tx.send(FreshRequest::Options {
            open: true,
            reply: options,
        })
        .unwrap();
        tx.send(FreshRequest::LogicTick(tick)).unwrap();
        tx.send(FreshRequest::Planning {
            category: 1,
            reply: planning,
        })
        .unwrap();
        tx.send(FreshRequest::Run(false)).unwrap();
        tx.send(FreshRequest::ToggleSpeed).unwrap();
        let mut backlog = Backlog::default();
        assert_eq!(
            drain(&mut backlog, &rx),
            [
                "options",
                "tick",
                "planning",
                "run",
                "speed",
                "vehicles",
                "residents",
                "transport"
            ]
        );
    }

    #[test]
    fn scene_requests_are_not_starved_by_a_stream_of_clicks() {
        let (tx, rx) = mpsc::channel();
        tx.send(scene().0).unwrap();
        for _ in 0..(MAX_PASSED * 3) {
            tx.send(FreshRequest::ToggleSpeed).unwrap();
        }
        let mut backlog = Backlog::default();
        let order = drain(&mut backlog, &rx);
        let scene_at = order.iter().position(|name| *name == "vehicles").unwrap();
        assert_eq!(scene_at, MAX_PASSED as usize, "{order:?}");
        assert_eq!(order.len(), MAX_PASSED as usize * 3 + 1);
    }

    #[test]
    fn arrival_order_holds_when_only_one_class_is_waiting() {
        let (tx, rx) = mpsc::channel();
        let (a, _a) = mpsc::channel();
        let (b, _b) = mpsc::channel();
        tx.send(FreshRequest::Residents { reply: a }).unwrap();
        tx.send(scene().0).unwrap();
        tx.send(FreshRequest::Transport { reply: b }).unwrap();
        let mut backlog = Backlog::default();
        assert_eq!(
            drain(&mut backlog, &rx),
            ["residents", "vehicles", "transport"]
        );
        tx.send(FreshRequest::Run(true)).unwrap();
        tx.send(FreshRequest::ToggleSpeed).unwrap();
        tx.send(FreshRequest::DismissMarketShare).unwrap();
        assert_eq!(drain(&mut backlog, &rx), ["run", "speed", "dismiss"]);
    }

    #[test]
    fn queue_ends_only_after_every_request_was_served() {
        let (tx, rx) = mpsc::channel();
        tx.send(scene().0).unwrap();
        tx.send(FreshRequest::ToggleSpeed).unwrap();
        drop(tx);
        let mut backlog = Backlog::default();
        assert_eq!(drain(&mut backlog, &rx), ["speed", "vehicles"]);
        assert!(matches!(backlog.next(&rx, Duration::ZERO), Next::Closed));
    }

    #[test]
    fn idle_wait_times_out_without_a_request() {
        let (_tx, rx) = mpsc::channel::<FreshRequest>();
        let mut backlog = Backlog::default();
        assert!(matches!(
            backlog.next(&rx, Duration::from_millis(1)),
            Next::Idle
        ));
    }

    /// A worker stand-in: serving a scene request takes `slow`, a click is
    /// answered at once. Clicks sent behind two queued scene requests, while a
    /// third is running, are served right after the running one.
    #[test]
    fn click_is_answered_before_queued_scene_work_while_one_is_running() {
        let (tx, rx) = mpsc::channel();
        let (started, running) = mpsc::channel();
        let slow = Duration::from_millis(300);
        let worker = std::thread::spawn(move || {
            let mut backlog = Backlog::default();
            let mut served = Vec::new();
            while let Next::Request(request) = backlog.next(&rx, Duration::from_millis(5)) {
                served.push(name(&request));
                match request {
                    FreshRequest::Vehicles { reply } => {
                        let _ = started.send(());
                        std::thread::sleep(slow);
                        let _ = reply.send(Err("scene".into()));
                    }
                    FreshRequest::Residents { reply } => {
                        std::thread::sleep(slow);
                        let _ = reply.send(Err("scene".into()));
                    }
                    FreshRequest::Transport { reply } => {
                        std::thread::sleep(slow);
                        let _ = reply.send(Err("scene".into()));
                    }
                    FreshRequest::Options { reply, .. } => {
                        let _ = reply.send(Ok(()));
                    }
                    FreshRequest::Planning { reply, .. } => {
                        let _ = reply.send(Err("planner".into()));
                    }
                    _ => {}
                }
            }
            served
        });
        let (first, _first) = scene();
        tx.send(first).unwrap();
        running.recv().unwrap();
        let (residents, _r) = mpsc::channel();
        let (transport, _t) = mpsc::channel();
        tx.send(FreshRequest::Residents { reply: residents })
            .unwrap();
        tx.send(FreshRequest::Transport { reply: transport })
            .unwrap();
        let (options, opened) = mpsc::channel();
        let (planning, quoted) = mpsc::channel();
        tx.send(FreshRequest::Options {
            open: true,
            reply: options,
        })
        .unwrap();
        tx.send(FreshRequest::Planning {
            category: 1,
            reply: planning,
        })
        .unwrap();
        opened.recv().unwrap().unwrap();
        assert!(quoted.recv().unwrap().is_err());
        // Only the scene request already running was waited for; the two
        // queued behind it are served after both clicks.
        drop(tx);
        assert_eq!(
            worker.join().unwrap(),
            ["vehicles", "options", "planning", "residents", "transport"]
        );
    }
}
