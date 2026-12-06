//! Navigator input at the existing 4ba580 -> 43c8e0 primary pointer passes.
use super::{CommandAssets, Host, Session, TutorialControls};
use openmt2001::stall::{ReceiverExt, SenderExt};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// How long the simulation worker waits for the UI thread's answer to one
/// controller tick. The tick is optional presentation: when the UI is busy,
/// closing, in a modal state or never drains, the worker drops it and goes on.
pub(super) const CONTROLLER_WAIT: Duration = Duration::from_millis(500);
/// The worker also owes the controller timer one tick per 100 ms of elapsed
/// time and the timer dispatch never drops owed time. Each tick used to wait
/// for the UI thread's next frame, so on a UI drawing under 10 frames per
/// second the waits alone exceeded real time: every host frame took several
/// times the time it owed, the next frame owed more, and the worker never got
/// back to its request loop (Status unanswered: frozen clock, ignored clicks)
/// while the simulation still advanced inside the catch-up. Blocking in the
/// controller is therefore limited to this much per window; ticks past it are
/// dropped exactly like ticks for a stalled UI.
const CONTROLLER_BUDGET: Duration = Duration::from_millis(100);
const CONTROLLER_BUDGET_WINDOW: Duration = Duration::from_millis(250);
/// How often the worker says that it has been skipping controller ticks.
const CONTROLLER_REPORT_EVERY: Duration = Duration::from_secs(10);

struct WaitBudget {
    /// The blocking allowed per window. Unit tests that script a UI thread
    /// by hand run without a limit unless they ask for one.
    limit: Duration,
    window_start: Instant,
    spent: Duration,
    report_start: Instant,
    skipped: u32,
    waited: Duration,
}
impl WaitBudget {
    fn new(now: Instant) -> Self {
        Self {
            limit: if cfg!(test) {
                Duration::from_secs(3600)
            } else {
                CONTROLLER_BUDGET
            },
            window_start: now,
            spent: Duration::ZERO,
            report_start: now,
            skipped: 0,
            waited: Duration::ZERO,
        }
    }
    /// How long one controller tick may block now, or None when this window's
    /// allowance is used up.
    fn allow(&mut self, now: Instant, wait: Duration) -> Option<Duration> {
        if now.duration_since(self.window_start) >= CONTROLLER_BUDGET_WINDOW {
            self.window_start = now;
            self.spent = Duration::ZERO;
        }
        let left = self.limit.saturating_sub(self.spent);
        if left.is_zero() {
            self.skipped += 1;
            self.report(now);
            return None;
        }
        Some(wait.min(left))
    }
    fn waited(&mut self, now: Instant, took: Duration) {
        self.spent += took;
        self.waited += took;
        self.report(now);
    }
    fn report(&mut self, now: Instant) {
        if now.duration_since(self.report_start) < CONTROLLER_REPORT_EVERY {
            return;
        }
        if self.skipped > 0 {
            eprintln!(
                "[pace] the UI answered the controller slowly: {} ticks skipped, {} ms waited in the last {} s",
                self.skipped,
                self.waited.as_millis(),
                now.duration_since(self.report_start).as_secs()
            );
        }
        self.report_start = now;
        self.skipped = 0;
        self.waited = Duration::ZERO;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    pub armed: bool,
    pub category: Option<u32>,
    pub modal_secondary: bool,
}
pub struct Request {
    pub category: u32,
    pub controls: TutorialControls,
    pub enabled: Vec<u32>,
    pub interaction: crate::tutorial_two_interaction::State,
    pub prompts: openmt2001::prompt_queue::SharedState,
    pub reply: mpsc::Sender<Result<(), String>>,
}
#[derive(Default)]
struct Samples {
    pointer: Pointer,
    unserviced: bool,
    taps: VecDeque<Pointer>,
}
pub struct Worker {
    pointer: Arc<Mutex<Samples>>,
    requests: mpsc::Sender<Request>,
    previous_down: bool,
    controller: mpsc::Sender<super::controller::Request>,
    /// One controller request at a time: set while a sent request has not yet
    /// been taken by the UI thread, so a stalled UI never queues a backlog.
    controller_pending: Arc<AtomicBool>,
    controller_wait: Duration,
    budget: Mutex<WaitBudget>,
}
pub struct Ui {
    pointer: Arc<Mutex<Samples>>,
    requests: mpsc::Receiver<Request>,
    controller: mpsc::Receiver<super::controller::Request>,
    controller_pending: Arc<AtomicBool>,
}
pub fn channel() -> (Worker, Ui) {
    let pointer = Arc::new(Mutex::new(Samples::default()));
    let (requests, receiver) = mpsc::channel();
    let (controller, controller_receiver) = mpsc::channel();
    let controller_pending = Arc::new(AtomicBool::new(false));
    (
        Worker {
            pointer: pointer.clone(),
            requests,
            previous_down: false,
            controller,
            controller_pending: controller_pending.clone(),
            controller_wait: CONTROLLER_WAIT,
            budget: Mutex::new(WaitBudget::new(Instant::now())),
        },
        Ui {
            pointer,
            requests: receiver,
            controller: controller_receiver,
            controller_pending,
        },
    )
}
impl Ui {
    pub fn publish(&self, pointer: Pointer) -> Result<(), String> {
        let mut samples = self
            .pointer
            .lock()
            .map_err(|_| "Navigator input poisoned")?;
        if pointer.modal_secondary {
            samples.unserviced = false;
            samples.taps.clear();
        } else if pointer.armed && !samples.pointer.armed {
            samples.unserviced = true;
        } else if !pointer.armed {
            samples.unserviced = false;
        }
        samples.pointer = pointer;
        Ok(())
    }
    /// Preserve an unserviced physical click before the next snapshot clears
    /// its down level. Serviced holds already own their activation.
    pub fn release(&self, mut pointer: Pointer) -> Result<(), String> {
        let mut samples = self
            .pointer
            .lock()
            .map_err(|_| "Navigator input poisoned")?;
        if pointer.modal_secondary {
            samples.taps.clear();
        }
        if samples.unserviced
            && pointer.armed
            && !pointer.modal_secondary
            && pointer.category.is_some()
        {
            samples.taps.push_back(pointer);
        }
        samples.unserviced = false;
        pointer.armed = false;
        samples.pointer = pointer;
        Ok(())
    }
    pub fn clear(&self) -> Result<(), String> {
        *self
            .pointer
            .lock()
            .map_err(|_| "Navigator input poisoned")? = Samples::default();
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn controller_request(&self) -> super::controller::Request {
        let request = self
            .controller
            .recv_timeout(Duration::from_secs(5))
            .expect("registered controller did not reach its live UI consumer");
        self.controller_pending.store(false, Ordering::SeqCst);
        request
    }
    pub fn try_controller(&self) -> Result<super::controller::Request, mpsc::TryRecvError> {
        let request = self.controller.try_recv()?;
        self.controller_pending.store(false, Ordering::SeqCst);
        Ok(request)
    }
    pub fn try_recv(&self) -> Result<Request, mpsc::TryRecvError> {
        self.requests.try_recv()
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        // A retired city cannot leave a held pointer in the worker's snapshot.
        let _ = self.clear();
    }
}
impl Worker {
    #[cfg(test)]
    pub(super) fn set_controller_wait(&mut self, wait: Duration) {
        self.controller_wait = wait;
    }
    #[cfg(test)]
    pub(super) fn limit_controller_waits(&mut self) {
        if let Ok(budget) = self.budget.get_mut() {
            budget.limit = CONTROLLER_BUDGET;
        }
    }
    /// Hand one controller tick to the UI thread and wait for its answer, for
    /// at most `controller_wait`. Returns whether the UI ran it. A tick the UI
    /// cannot take (busy, retiring, modal) is dropped, never waited out, and a
    /// failed query is not a simulation fault: the city goes on without it.
    pub(super) fn controller(
        &self,
        scene: u32,
        mode: u32,
        colour: openmt2001::hover_colour::Handle,
    ) -> Result<bool, String> {
        let started = Instant::now();
        let wait = match self.budget.lock() {
            Ok(mut budget) => match budget.allow(started, self.controller_wait) {
                Some(wait) => wait,
                None => return Ok(false),
            },
            Err(_) => self.controller_wait,
        };
        if self.controller_pending.swap(true, Ordering::SeqCst) {
            // The previous request is still unanswered by a stalled UI.
            return Ok(false);
        }
        let (reply, answer) = mpsc::channel();
        let request = super::controller::Request {
            scene,
            mode,
            colour,
            reply,
        };
        if self
            .controller
            .stall_send(request, openmt2001::stall_site!("controller send"))
            .is_err()
        {
            self.controller_pending.store(false, Ordering::SeqCst);
            return Ok(false);
        }
        let answered = answer.stall_recv_timeout(wait, openmt2001::stall_site!("controller reply"));
        if let Ok(mut budget) = self.budget.lock() {
            budget.waited(Instant::now(), started.elapsed());
        }
        match answered {
            Ok(Ok(())) => Ok(true),
            Ok(Err(error)) => {
                super::controller::report_presentation_failure(&error);
                Ok(false)
            }
            Err(_) => Ok(false),
        }
    }
    fn pointer(&self) -> Result<Pointer, String> {
        self.pointer
            .lock()
            .map(|v| v.pointer)
            .map_err(|_| "Navigator input poisoned".into())
    }
    fn sample(
        &self,
        admitted: bool,
        interaction: crate::tutorial_two_interaction::State,
    ) -> Result<Option<u32>, String> {
        let mut samples = self
            .pointer
            .lock()
            .map_err(|_| "Navigator input poisoned")?;
        if let Some(tap) = samples.taps.pop_front() {
            return Ok(
                (admitted && !tap.modal_secondary && !samples.pointer.modal_secondary)
                    .then_some(tap.category)
                    .flatten()
                    .filter(|&category| interaction.permits_navigator_hover(category)),
            );
        }
        let category = self.held(samples.pointer, admitted, interaction);
        if category.is_some() {
            samples.unserviced = false;
        }
        Ok(category)
    }
    fn handoff(
        &self,
        request: Request,
        answer: mpsc::Receiver<Result<(), String>>,
    ) -> Result<bool, String> {
        if self
            .requests
            .stall_send(request, openmt2001::stall_site!("navigator held send"))
            .is_err()
        {
            return Ok(false);
        }
        match answer.stall_recv(openmt2001::stall_site!("navigator held reply")) {
            Ok(result) => result.map(|()| true),
            // Dropping the city UI also drops an uncommitted reply. This is
            // retirement, not a simulation fault to latch into the next city.
            Err(_) => Ok(false),
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn routing_test_pointer(&self) -> Pointer {
        self.pointer().unwrap()
    }
    fn held(
        &self,
        pointer: Pointer,
        admitted: bool,
        interaction: crate::tutorial_two_interaction::State,
    ) -> Option<u32> {
        (self.previous_down && pointer.armed && !pointer.modal_secondary && admitted)
            .then_some(pointer.category)
            .flatten()
            .filter(|&category| interaction.permits_navigator_hover(category))
    }
}
impl Host {
    pub(super) fn navigator_pointer_passes(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        self.service_navigator_pointer_passes(|host| {
            host.tutorial_event(session, assets, 103)?;
            host.collect_script_prompts(session);
            Ok(())
        })
    }
    /// Service the live navigator transport, rereading script admission on
    /// every interface pass. The caller supplies synchronous tutorial dispatch.
    pub fn service_navigator_pointer_passes(
        &mut self,
        mut tutorial_event: impl FnMut(&mut Host) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(mut input) = self.navigator_input.take() else {
            return Ok(());
        };
        let result = (|| {
            let mut pass = 0;
            // 4ba5b1..4ba5d3 rereads 541918 after EVERY primary pointer pass.
            // Use the existing scheduler owner (1x/4x); no UI/redraw timer.
            while pass < self.policy.scheduler.iterations {
                let admitted = self.failure.is_none()
                    && (!self.tutorial_controls.all_disabled
                        || self.tutorial_enabled_controls.contains(&103));
                // Re-read the authoritative category gate before EVERY held
                // pass, including passes after a callback changes its target.
                if let Some(category) = input.sample(admitted, self.tutorial_interaction)? {
                    // 43d1aa/48dc40 runs before 43d1b4's selection stores and
                    // 43d20c's camera call, synchronously on this same Session.
                    tutorial_event(self)?;
                    self.collect_prompt_promotions();
                    let (reply, answer) = mpsc::channel();
                    if !input.handoff(
                        Request {
                            category,
                            controls: self.tutorial_controls,
                            enabled: self.tutorial_enabled_controls.iter().copied().collect(),
                            interaction: self.tutorial_interaction,
                            prompts: self.active_prompts().clone(),
                            reply,
                        },
                        answer,
                    )? {
                        return Ok(());
                    }
                    self.player_panels[0] = true;
                }
                pass += 1;
            }
            // 43c8e0 consumes the prior/current edge as part of the existing
            // central input poll: a press arms; only later held samples act.
            input.previous_down = input.pointer()?.armed;
            Ok(())
        })();
        self.navigator_input = Some(input);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unserviced_tap_and_delayed_hold_dispatch_once() {
        for tap in [false, true] {
            let (worker, ui) = channel();
            let pointer = Pointer {
                armed: true,
                category: Some(7),
                modal_secondary: false,
            };
            // Multiple UI frames can precede even the first Host sample.
            ui.publish(pointer).unwrap();
            ui.publish(pointer).unwrap();
            ui.publish(pointer).unwrap();
            if tap {
                ui.release(pointer).unwrap();
            }
            let running = std::thread::spawn(move || {
                let mut host = Host::new([0.; 3]);
                host.navigator_input = Some(worker);
                let mut calls = 0;
                if !tap {
                    host.service_navigator_pointer_passes(|_| {
                        calls += 1;
                        Ok(())
                    })
                    .unwrap();
                    assert_eq!(calls, 0, "held press first arms");
                }
                host.service_navigator_pointer_passes(|_| {
                    calls += 1;
                    Ok(())
                })
                .unwrap();
                host.service_navigator_pointer_passes(|_| {
                    calls += 1;
                    Ok(())
                })
                .unwrap();
                calls
            });
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let request = loop {
                if let Ok(request) = ui.try_recv() {
                    break request;
                }
                assert!(std::time::Instant::now() < until, "lost navigator press");
                std::thread::yield_now();
            };
            assert_eq!(request.category, 7);
            // A release while the synchronous receipt is pending cannot queue
            // another activation of an already serviced hold.
            if !tap {
                ui.release(pointer).unwrap();
            }
            request.reply.send(Ok(())).unwrap();
            assert_eq!(running.join().unwrap(), 1);
            assert!(ui.try_recv().is_err());
        }
    }
    #[test]
    fn retained_taps_recheck_admission_and_cancel_on_retirement() {
        let pointer = Pointer {
            armed: true,
            category: Some(7),
            modal_secondary: false,
        };
        for cancel in [false, true] {
            let (worker, ui) = channel();
            ui.publish(pointer).unwrap();
            ui.release(pointer).unwrap();
            if cancel {
                ui.clear().unwrap();
            }
            let mut gate = crate::tutorial_two_interaction::State::default();
            gate.enable_block_picking(Some(9));
            assert_eq!(worker.sample(!cancel, gate).unwrap(), None);
            assert_eq!(worker.sample(true, Default::default()).unwrap(), None);
        }
    }
    #[test]
    fn a_new_modal_rejects_a_queued_click() {
        let (worker, ui) = channel();
        let pointer = Pointer {
            armed: true,
            category: Some(7),
            modal_secondary: false,
        };
        ui.publish(pointer).unwrap();
        ui.release(pointer).unwrap();
        ui.publish(Pointer {
            armed: false,
            modal_secondary: true,
            ..pointer
        })
        .unwrap();
        ui.publish(Pointer {
            armed: false,
            ..pointer
        })
        .unwrap();
        assert_eq!(worker.sample(true, Default::default()).unwrap(), None);
    }
    #[test]
    fn live_pointer_passes_recheck_the_script_target_during_one_held_press() {
        let (worker, ui) = channel();
        let pointer = Pointer {
            armed: true,
            category: Some(7),
            modal_secondary: false,
        };
        ui.publish(pointer).unwrap();
        let (run, turns) = mpsc::channel();
        let (finished, results) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut host = Host::new([0.; 3]);
            host.navigator_input = Some(worker);
            host.set_fast(true);
            host.tutorial_controls.all_disabled = true;
            host.tutorial_enabled_controls.insert(103);
            host.tutorial_interaction.enable_block_picking(Some(7));
            let mut callbacks = 0;
            while turns.recv().is_ok() {
                // Replace only the script body: run the actual Host pointer
                // passes and synchronous UI handoff, including all fast passes.
                host.service_navigator_pointer_passes(|host| {
                    callbacks += 1;
                    host.tutorial_interaction.enable_block_picking(Some(9));
                    if callbacks == 2 {
                        host.tutorial_enabled_controls.remove(&103);
                    }
                    Ok(())
                })
                .unwrap();
                finished.send(callbacks).unwrap();
            }
        });
        let drive = || {
            run.send(()).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut categories = Vec::new();
            loop {
                if let Ok(request) = ui.try_recv() {
                    categories.push(request.category);
                    request.reply.send(Ok(())).unwrap();
                }
                if let Ok(count) = results.try_recv() {
                    break (count, categories);
                }
                assert!(std::time::Instant::now() < deadline, "pointer pass stalled");
                std::thread::yield_now();
            }
        };
        assert_eq!(drive(), (0, vec![]), "press only arms");
        assert_eq!(
            drive(),
            (1, vec![7]),
            "new target blocks remaining fast passes"
        );
        assert_eq!(
            drive(),
            (1, vec![]),
            "retained old target cannot skip a prompt"
        );
        ui.publish(Pointer {
            category: Some(9),
            ..pointer
        })
        .unwrap();
        assert_eq!(
            drive(),
            (2, vec![9]),
            "moving to the requested target advances once"
        );
        assert_eq!(drive(), (2, vec![]), "disabled navigator stays quiet");
        ui.clear().unwrap();
        assert_eq!(drive(), (2, vec![]), "release dispatches nothing");
        drop(run);
        worker.join().unwrap();
    }
    fn request(reply: mpsc::Sender<Result<(), String>>) -> Request {
        Request {
            category: 7,
            controls: Default::default(),
            enabled: vec![],
            interaction: Default::default(),
            prompts: Default::default(),
            reply,
        }
    }
    #[test]
    fn retired_ui_cancels_both_unsent_and_pending_passes_without_a_fault() {
        let (worker, ui) = channel();
        drop(ui);
        let (reply, answer) = mpsc::channel();
        assert_eq!(worker.handoff(request(reply), answer), Ok(false));

        let (worker, ui) = channel();
        let (reply, answer) = mpsc::channel();
        let running = std::thread::spawn(move || worker.handoff(request(reply), answer));
        let pending = ui
            .requests
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        drop(ui);
        drop(pending);
        assert_eq!(running.join().unwrap(), Ok(false));
    }
    #[test]
    fn cleared_and_retired_ui_cannot_leave_a_held_pointer() {
        let (mut worker, ui) = channel();
        worker.previous_down = true;
        let pointer = Pointer {
            armed: true,
            category: Some(7),
            modal_secondary: false,
        };
        ui.publish(pointer).unwrap();
        assert_eq!(
            worker.held(worker.pointer().unwrap(), true, Default::default()),
            Some(7)
        );
        // Focus loss and opening a secondary modal share this writer.
        ui.clear().unwrap();
        assert_eq!(
            worker.held(worker.pointer().unwrap(), true, Default::default()),
            None
        );
        ui.publish(pointer).unwrap();
        drop(ui); // city teardown
        assert_eq!(worker.pointer().unwrap(), Pointer::default());
        assert_eq!(
            worker.held(worker.pointer().unwrap(), true, Default::default()),
            None
        );
    }
    #[test]
    fn held_pointer_pass_uses_current_group_and_modal_gate() {
        let (mut worker, ui) = channel();
        let mut pointer = Pointer {
            armed: true,
            category: Some(7),
            modal_secondary: false,
        };
        ui.publish(pointer).unwrap();
        assert_eq!(
            worker.held(worker.pointer().unwrap(), true, Default::default()),
            None,
            "press only arms"
        );
        worker.previous_down = true;
        for category in [7, 7, 9] {
            pointer.category = Some(category);
            ui.publish(pointer).unwrap();
            assert_eq!(
                worker.held(worker.pointer().unwrap(), true, Default::default()),
                Some(category)
            );
        }
        pointer.modal_secondary = true;
        assert_eq!(worker.held(pointer, true, Default::default()), None);
        pointer.modal_secondary = false;
        assert_eq!(
            worker.held(pointer, false, Default::default()),
            None,
            "resampled tutorial admission"
        );
        pointer.armed = false;
        assert_eq!(
            worker.held(pointer, true, Default::default()),
            None,
            "release dispatches nothing"
        );
    }
    #[test]
    fn held_pointer_resamples_the_authoritative_tutorial_category_before_callback() {
        let (mut worker, ui) = channel();
        worker.previous_down = true;
        let mut gate = crate::tutorial_two_interaction::State::default();
        gate.enable_block_picking(Some(7));
        for (category, expected) in [(9, None), (7, Some(7))] {
            ui.publish(Pointer {
                armed: true,
                category: Some(category),
                modal_secondary: false,
            })
            .unwrap();
            assert_eq!(worker.held(worker.pointer().unwrap(), true, gate), expected);
        }
        gate.enable_block_picking(None);
        assert_eq!(worker.held(worker.pointer().unwrap(), true, gate), None);
    }
}
