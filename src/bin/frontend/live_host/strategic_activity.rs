use super::*;
use openmt2001::strategic_inputs::activity::{Activity, Sample};
use std::sync::{Mutex, Weak};

impl Host {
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
