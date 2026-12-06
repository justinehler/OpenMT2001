//! Modern city controller rendezvous on the existing registered timer.
use super::*;
use std::sync::mpsc;

pub struct Request {
    pub scene: u32,
    pub mode: u32,
    pub colour: openmt2001::hover_colour::Handle,
    pub reply: mpsc::Sender<Result<(), String>>,
}
/// A failed hover/caption/cursor query only drops that optional presentation;
/// the original controller cannot fail, so it must not stop the city. Say so
/// once, not at 10 Hz.
pub fn report_presentation_failure(error: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if !REPORTED.swap(true, Ordering::Relaxed) {
        eprintln!("[hover] presentation query failed, skipping it: {error}");
    }
}
impl Host {
    pub(super) fn controller_tick(&mut self, scene: u32) -> Result<(), String> {
        if let Some(input) = &self.navigator_input {
            input.controller(scene, self.interface_mode(), self.hover_colour.clone())?;
        } else if let Some(process) = &self.process_runtime {
            // Unattached/headless and the separately gated native graph retain
            // their finite shared-colour path. Do not claim full graph dispatch.
            hover_colour_timer::tick(&self.hover_colour, |cell| process.byte(cell));
        }
        self.strategic_controller();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controller_timer_waits_for_live_ui_even_when_logic_is_paused() {
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.process_runtime = Some(process_runtime::test_fixture());
        host.navigator_input = Some(worker);
        assert!(!host.running);
        let (completed, answer) = mpsc::channel();
        let running = std::thread::spawn(move || {
            let result = host.controller_tick(1);
            completed.send(result).unwrap();
        });
        let request = ui.controller_request();
        assert_eq!((request.scene, request.mode), (1, 0));
        assert_eq!(answer.try_recv(), Err(mpsc::TryRecvError::Empty));
        request
            .reply
            .send(Err("invented live query failure".into()))
            .unwrap();
        // A failed optional query is dropped, never latched as a city failure.
        assert_eq!(answer.recv().unwrap(), Ok(()));
        running.join().unwrap();
    }
    #[test]
    fn controller_tick_never_waits_unboundedly_on_a_stalled_ui() {
        // A UI thread that never drains (modal, loading, busy): the worker
        // gives up after its bound and keeps simulating, and further ticks are
        // dropped at once instead of queueing a backlog behind the stall.
        let (mut worker, ui) = navigator_input::channel();
        worker.set_controller_wait(std::time::Duration::from_millis(30));
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.navigator_input = Some(worker);
        let started = std::time::Instant::now();
        assert_eq!(host.controller_tick(1), Ok(()));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let started = std::time::Instant::now();
        for _ in 0..50 {
            assert_eq!(host.controller_tick(1), Ok(()));
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(400),
            "ticks behind an unanswered request must not wait"
        );
        assert!(host.failure.is_none());
        // Exactly the one stale request is left for the UI.
        assert!(ui.try_controller().is_ok());
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
        ));
        // Once the UI has taken it, the next tick is delivered normally.
        let (worker_again, answered) = (host.navigator_input.take().unwrap(), ui);
        host.navigator_input = Some(worker_again);
        let running = std::thread::spawn(move || {
            let request = answered.controller_request();
            // The worker's short test bound may have passed before this
            // thread started (slow hosted runners); the tick is still Ok.
            let _ = request.reply.send(Ok(()));
        });
        assert_eq!(host.controller_tick(1), Ok(()));
        running.join().unwrap();
    }
    #[test]
    fn controller_waits_are_bounded_when_the_ui_draws_slowly() {
        // A UI that takes and answers one request per slow frame (about 7
        // frames per second): the worker owes ten ticks per second and must
        // not spend its time waiting for them, or the timer catch-up never
        // lets it back to its request loop.
        let (mut worker, ui) = navigator_input::channel();
        worker.limit_controller_waits();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.navigator_input = Some(worker);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let serving = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut served = 0;
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    while let Ok(request) = ui.try_controller() {
                        // The worker has usually stopped waiting by now.
                        let _ = request.reply.send(Ok(()));
                        served += 1;
                    }
                }
                served
            })
        };
        let started = std::time::Instant::now();
        for _ in 0..40 {
            assert_eq!(host.controller_tick(1), Ok(()));
        }
        let elapsed = started.elapsed();
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let served = serving.join().unwrap();
        // 40 owed ticks used to cost about 40 UI frames (6 s); the allowance
        // is 100 ms per 250 ms.
        assert!(
            elapsed < std::time::Duration::from_millis(1200),
            "40 owed controller ticks took {elapsed:?}"
        );
        assert!(served >= 1, "the UI never saw a tick");
        assert!(host.failure.is_none());
    }
    #[test]
    fn controller_tick_survives_a_ui_that_closes_mid_wait() {
        let (mut worker, ui) = navigator_input::channel();
        worker.set_controller_wait(std::time::Duration::from_secs(30));
        let mut host = Host::new([0.; 3]);
        host.navigator_input = Some(worker);
        let closing = std::thread::spawn(move || {
            let request = ui.controller_request();
            drop(request); // reply dropped unanswered: the city UI retired
            drop(ui);
        });
        let started = std::time::Instant::now();
        assert_eq!(host.controller_tick(1), Ok(()));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        closing.join().unwrap();
        assert!(host.failure.is_none());
    }
}

#[cfg(test)]
mod timer_tests {
    use super::*;
    #[test]
    fn registered_controller_runs_in_order_without_logic_or_render_updates() {
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.navigator_input = Some(worker);
        assert!(!host.running);
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        // Read the registered periods, rather than creating another clock.
        let period =
            |task: &[u8; 20]| f32::from_le_bytes(task[8..12].try_into().unwrap()).round() as i32;
        let elapsed = period(&tasks[0]);
        let controller_period = period(&tasks[1]);
        let expected = elapsed / controller_period;
        tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) != 0x481680);
        let running = std::thread::spawn(move || {
            let mut addresses = Vec::new();
            openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                addresses.push(address);
                if address == 0x4ba4d0 {
                    host.controller_tick(1)?;
                }
                Ok(())
            })
            .unwrap();
            let activity = addresses
                .iter()
                .position(|&address| address == 0x4baa10)
                .unwrap();
            assert_eq!(addresses[activity + 1], 0x4ba4d0);
            assert_eq!(addresses[activity + 2], 0x4ba580);
            assert_eq!(
                addresses.iter().filter(|&&a| a == 0x4ba4d0).count(),
                expected as usize
            );
            assert_eq!(
                host.hover_colour.output().unwrap(),
                None,
                "only real UI consumer may advance colour"
            );
            tasks
                .iter_mut()
                .find(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4ba4d0)
                .unwrap()[0] = 0;
            openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                assert_ne!(address, 0x4ba4d0, "disabled registered row ran");
                Ok(())
            })
            .unwrap();
        });
        for _ in 0..expected {
            let request = ui.controller_request();
            assert_eq!((request.scene, request.mode), (1, 0));
            request.reply.send(Ok(())).unwrap();
        }
        running.join().unwrap();
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected)
        ));
    }
    #[test]
    fn retired_controller_ui_does_not_fault_the_host() {
        let (worker, ui) = navigator_input::channel();
        drop(ui);
        let mut host = Host::new([0.; 3]);
        host.navigator_input = Some(worker);
        assert_eq!(host.controller_tick(1), Ok(()));
        assert!(host.failure.is_none());
    }
}
