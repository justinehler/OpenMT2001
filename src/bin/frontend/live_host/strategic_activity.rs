use super::*;
use openmt2001::strategic_inputs::activity::{Activity, Sample};
use std::sync::{Mutex, Weak};

// Admit the existing registration once; never create a second timer. #969
// uses this same row for its separate colour consumer.
pub(super) fn timer_indices(
    tasks: &[openmt2001::timers::Task],
    connected: bool,
) -> Result<Vec<usize>, String> {
    let mut indices = super::city_task_indices(tasks, connected)?;
    let controllers: Vec<_> = tasks
        .iter()
        .enumerate()
        .filter_map(|(index, task)| (task[16..20] == 0x4ba4d0_u32.to_le_bytes()).then_some(index))
        .collect();
    if controllers.len() == 1 {
        indices.push(controllers[0]);
        indices.sort_unstable();
    }
    Ok(indices)
}

impl Host {
    pub(super) fn strategic_controller(&mut self) -> Result<(), String> {
        let Some(activity) = self.strategic_activity.as_ref().and_then(Weak::upgrade) else {
            return Ok(());
        };
        let Some(process) = &self.process_runtime else {
            return Ok(());
        };
        use process_runtime::Byte;
        if process
            .byte(Byte::Suppressed8b0700)
            .map_err(|e| e.to_string())?
            != 0
            || process
                .byte(Byte::Controller920888)
                .map_err(|e| e.to_string())?
                == 0
            || self.interface_mode() == 4
        {
            return Ok(());
        }
        activity
            .lock()
            .map_err(|_| "C activity poisoned")?
            .world
            .controller(true);
        Ok(())
    }

    pub(super) fn strategic_interface(&mut self, admitted: bool, count: u32) -> Result<(), String> {
        if !admitted || count == 0 {
            return Ok(());
        }
        let Some(activity) = self.strategic_activity.as_ref().and_then(Weak::upgrade) else {
            return Ok(());
        };
        if let Some(process) = &self.process_runtime {
            use process_runtime::{Byte, Error};
            if process
                .byte(Byte::Suppressed8b0700)
                .map_err(|e| e.to_string())?
                != 0
            {
                return Ok(());
            }
            match process.byte(Byte::Media8fca98) {
                Ok(0) | Err(Error::MediaProbeUnavailable) => {}
                Ok(_) => return Ok(()),
                Err(error) => return Err(error.to_string()),
            }
        }
        let mut activity = activity.lock().map_err(|_| "C activity poisoned")?;
        activity.world.message(count);
        if activity.admitted {
            activity.world.report_message();
        }
        Ok(())
    }

    pub fn watch_strategic(&mut self, activity: Weak<Mutex<Activity>>) {
        self.strategic_activity = Some(activity);
    }

    fn tick_strategic_activity(
        &mut self,
        sample: impl FnOnce(openmt2001::strategic_inputs::activity::Page) -> Result<Sample, String>,
    ) -> Result<(), String> {
        let Some(activity) = self.strategic_activity.as_ref().and_then(Weak::upgrade) else {
            self.strategic_activity = None;
            return Ok(());
        };
        // 0x43c090 gates event 11 on 8fca98. Fresh modern processes have no
        // media result: the branch is not taken, as in report/planner activity.
        let blocked = match self
            .process_runtime
            .as_ref()
            .map(|p| p.byte(process_runtime::Byte::Media8fca98))
        {
            None | Some(Err(process_runtime::Error::MediaProbeUnavailable)) => false,
            Some(Ok(byte)) => byte != 0,
            Some(Err(error)) => return Err(error.to_string()),
        };
        activity
            .lock()
            .map_err(|_| "C activity poisoned")?
            .tick(blocked, sample);
        Ok(())
    }

    pub(super) fn refresh_strategic(
        &mut self,
        session: &Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        self.tick_strategic_activity(|page| Sample::capture(session, assets, page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::strategic_inputs::activity::Page;
    use std::sync::Arc;

    #[test]
    fn strategic_timers_deliver_controller_and_all_paused_d_messages() {
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.process_runtime = Some(process_runtime::test_fixture());
        assert!(!host.running);
        let activity = Arc::new(Mutex::new(Activity::default()));
        {
            let mut activity = activity.lock().unwrap();
            activity.world.visible = true;
            activity.world.pointer.strategic = true;
            activity.world.pointer.property = Some(7);
        }
        host.watch_strategic(Arc::downgrade(&activity));
        let tasks = openmt2001::timers::startup_tasks([0; 20]);
        let mut tasks = timer_indices(&tasks, false)
            .unwrap()
            .iter()
            .map(|&i| tasks[i])
            .collect();
        let mut controllers = 0;
        openmt2001::timers::dispatch(&mut tasks, 2000, |_, address, _| {
            match address {
                0x4ba4d0 => {
                    controllers += 1;
                    host.strategic_controller()?;
                }
                0x4ba580 => host.strategic_interface(true, 4)?,
                0x4baa10 => host.tick_strategic_activity(|_| panic!("C closed"))?,
                _ => {}
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(controllers, 20);
        assert_eq!(activity.lock().unwrap().world.category, Some(7));
        assert_eq!(activity.lock().unwrap().world.messages, 401);
        host.strategic_interface(false, 100).unwrap();
        assert_eq!(activity.lock().unwrap().world.messages, 401);
        host.game_active = false;
        activity.lock().unwrap().world.pointer.property = Some(3);
        host.strategic_controller().unwrap();
        assert_eq!(
            activity.lock().unwrap().world.category,
            Some(7),
            "mode 4 retains"
        );
    }

    #[test]
    fn strategic_timer_keeps_retained_network_registration_in_local_cities() {
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        let mut network = [0; 20];
        openmt2001::timers::configure(&mut network, 5., 0x450410);
        network[0] = 0;
        tasks.push(network);
        for connected in [false, true] {
            assert_eq!(
                timer_indices(&tasks, connected).unwrap(),
                vec![0, 1, 2, 3, 4]
            );
        }
        assert_eq!(tasks[4][0], 0);
    }

    #[test]
    fn duplicate_or_missing_controller_never_creates_a_second_delivery() {
        for copies in [0, 2] {
            let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
            let controller = tasks.remove(1);
            tasks.extend(std::iter::repeat_n(controller, copies));
            assert_eq!(timer_indices(&tasks, false).unwrap().len(), 3);
        }
    }

    #[test]
    fn strategic_activity_ticks_while_paused_with_a_fresh_process_runtime() {
        let mut host = Host::new([0.; 3]);
        assert!(!host.running);
        let process = process_runtime::test_fixture();
        assert_eq!(
            process.byte(process_runtime::Byte::Media8fca98),
            Err(process_runtime::Error::MediaProbeUnavailable)
        );
        host.process_runtime = Some(process.clone());
        let activity = Arc::new(Mutex::new(Activity {
            admitted: true,
            page: Page::People,
            ..Default::default()
        }));
        host.watch_strategic(Arc::downgrade(&activity));
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10);
        let input = crate::locator::strategic::selector_boundary_tests::state_fixture(
            crate::compatibility::Mode::Modern,
            crate::locator::strategic::EnabledBufferProvenance::Unrepresented,
        )
        .input;
        let mut samples = 0;
        for _ in 0..5 {
            for elapsed in [1999, 1] {
                openmt2001::timers::dispatch(&mut tasks, elapsed, |_, _, _| {
                    host.tick_strategic_activity(|page| {
                        assert!(page == Page::People);
                        samples += 1;
                        Ok(Sample {
                            input: input.clone(),
                            people: None,
                            page,
                        })
                    })
                })
                .unwrap();
                assert_eq!(
                    activity.lock().unwrap().update.take().is_some(),
                    elapsed == 1
                );
            }
        }
        assert_eq!(samples, 5);
        assert!(host.failure.is_none());
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::OriginalBypass)
            })
            .unwrap();
        host.tick_strategic_activity(|_| panic!("blocked C sampled world"))
            .unwrap();
        assert!(activity.lock().unwrap().update.is_none());
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::Valid)
            })
            .unwrap();
        activity.lock().unwrap().admitted = false;
        host.tick_strategic_activity(|_| panic!("hidden C sampled world"))
            .unwrap();
        drop(activity);
        host.tick_strategic_activity(|_| panic!("retired C sampled world"))
            .unwrap();
        assert!(host.strategic_activity.is_none());
    }
}
