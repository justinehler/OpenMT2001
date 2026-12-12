//! Modern city controller handoff on the existing registered 10 Hz timer.
use super::*;

pub struct Request {
    pub scene: u32,
    pub mode: u32,
    pub colour: openmt2001::hover_colour::Handle,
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
            input.controller(scene, self.interface_mode(), self.hover_colour.clone());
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
    use std::sync::mpsc;

    #[test]
    fn controller_timer_posts_for_live_ui_even_when_logic_is_paused() {
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.process_runtime = Some(process_runtime::test_fixture());
        host.navigator_input = Some(worker);
        assert!(!host.running);
        // Posting never blocks on the UI thread even while paused.
        assert_eq!(host.controller_tick(1), Ok(()));
        let request = ui.try_controller().unwrap();
        assert_eq!((request.scene, request.mode), (1, 0));
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
        ));
        assert!(host.failure.is_none());
    }
    #[test]
    fn controller_tick_never_stalls_or_queues_a_backlog_on_a_paused_ui() {
        // A UI thread that never drains (modal, loading, busy): the worker
        // posts one tick without waiting, and further ticks are dropped at
        // once instead of stalling or queueing a backlog.
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.navigator_input = Some(worker);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            assert_eq!(host.controller_tick(1), Ok(()));
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(100),
            "posted controller ticks must never stall behind a paused UI"
        );
        assert!(host.failure.is_none());
        // Exactly the one pending request is left for the UI.
        let first = ui.try_controller().unwrap();
        assert_eq!((first.scene, first.mode), (1, 0));
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
        ));
        // Once the UI has taken it, the next tick is delivered immediately.
        assert_eq!(host.controller_tick(2), Ok(()));
        let second = ui.try_controller().unwrap();
        assert_eq!((second.scene, second.mode), (2, 0));
    }
    #[test]
    fn controller_ticks_never_stall_when_the_ui_draws_slowly() {
        // A slow UI thread (150 ms per frame): 40 owed controller ticks must
        // finish without waiting for a single UI frame boundary, while still
        // delivering fresh ticks whenever the UI drains.
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.navigator_input = Some(worker);
        let (ui_drained_first, first_drained) = mpsc::channel();
        let (allow_second_drain, second_drain_ready) = mpsc::channel();
        let serving = std::thread::spawn(move || {
            // Simulate a slow UI frame before draining the first posted tick.
            std::thread::sleep(std::time::Duration::from_millis(150));
            let first = ui.try_controller().unwrap();
            assert!(matches!(
                ui.try_controller(),
                Err(mpsc::TryRecvError::Empty)
            ));
            ui_drained_first.send(first.scene).unwrap();
            second_drain_ready.recv().unwrap();
            ui.try_controller().unwrap().scene
        });
        let started = std::time::Instant::now();
        for i in 1..=40 {
            assert_eq!(host.controller_tick(i), Ok(()));
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_millis(100),
            "40 owed controller ticks stalled for {elapsed:?} against a slow UI"
        );
        // The slow UI finishes its frame and receives the first posted tick.
        assert_eq!(
            first_drained
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap(),
            1
        );
        // After the UI drains, the next tick is delivered without stalling.
        let started = std::time::Instant::now();
        assert_eq!(host.controller_tick(41), Ok(()));
        assert!(started.elapsed() < std::time::Duration::from_millis(100));
        allow_second_drain.send(()).unwrap();
        assert_eq!(serving.join().unwrap(), 41);
        assert!(host.failure.is_none());
    }
    #[test]
    fn controller_tick_survives_a_ui_that_closes_while_pending() {
        let (worker, ui) = navigator_input::channel();
        let mut host = Host::new([0.; 3]);
        host.navigator_input = Some(worker);
        assert_eq!(host.controller_tick(1), Ok(()));
        let pending = ui.try_controller().unwrap();
        drop(pending);
        drop(ui);
        assert_eq!(host.controller_tick(2), Ok(()));
        assert!(host.failure.is_none());
    }
}

#[cfg(test)]
mod timer_tests {
    use super::*;
    use std::sync::mpsc;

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

        // With an unserviced UI, all due timer rows run in exact order without
        // blocking, and at most one coalesced controller request is queued.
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
        let coalesced = ui.try_controller().unwrap();
        assert_eq!((coalesced.scene, coalesced.mode), (1, 0));
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
        ));

        // When the UI drains between 10 Hz steps, every tick arrives in exact order.
        let mut delivered = Vec::new();
        for step in 1..=expected as u32 {
            openmt2001::timers::dispatch(&mut tasks, controller_period, |_, address, _| {
                if address == 0x4ba4d0 {
                    host.controller_tick(step)?;
                }
                Ok(())
            })
            .unwrap();
            let request = ui.try_controller().unwrap();
            assert_eq!(request.mode, 0);
            delivered.push(request.scene);
        }
        assert_eq!(delivered, (1..=expected as u32).collect::<Vec<_>>());
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
        ));

        tasks
            .iter_mut()
            .find(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4ba4d0)
            .unwrap()[0] = 0;
        openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
            assert_ne!(address, 0x4ba4d0, "disabled registered row ran");
            Ok(())
        })
        .unwrap();
        assert!(matches!(
            ui.try_controller(),
            Err(mpsc::TryRecvError::Empty)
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
