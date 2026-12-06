//! Modern city controller rendezvous on the existing registered timer.
use super::*;
use std::sync::mpsc;

pub struct Request {
    pub scene: u32,
    pub mode: u32,
    pub colour: openmt2001::hover_colour::Handle,
    pub reply: mpsc::Sender<Result<(), String>>,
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
        assert_eq!(
            answer.recv().unwrap(),
            Err("invented live query failure".into())
        );
        running.join().unwrap();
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
