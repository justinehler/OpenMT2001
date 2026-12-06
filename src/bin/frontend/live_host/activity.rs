//! Finite activity consumers, grouped at the original 0x4baa10 boundary.
//! This does not activate the unfinished native installed panel graph.
use super::*;
use openmt2001::comparison::{Data, Runtime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Primary,
    Tertiary,
}
impl Host {
    fn dispatch_activity(
        &mut self,
        mut deliver: impl FnMut(&mut Self, Group) -> Result<(), String>,
    ) -> Result<(), String> {
        for group in [Group::Primary, Group::Tertiary] {
            // 0x4baa10 reads each enabled byte immediately before that group.
            // These modern consumers share 0x4b5370's existing mode projection.
            let passes = openmt2001::time_panel::instance_passes(self.interface_mode(), 1);
            let enabled = match group {
                Group::Primary => passes[0],
                Group::Tertiary => passes[1],
            };
            if enabled != 0 {
                deliver(self, group)?;
            }
        }
        Ok(())
    }
    pub(super) fn refresh_activity(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        self.dispatch_activity(|host, group| match group {
            Group::Primary => {
                host.refresh_reports(session, assets)?;
                host.refresh_primary_reports(session, assets)?;
                host.tick_comparison_activity(|| Self::comparison_data(session, assets))?;
                host.refresh_planner(session, assets)?;
                host.refresh_strategic(session, assets)
            }
            Group::Tertiary => host.refresh_auction_map(session),
        })
    }
    fn tick_comparison_activity(
        &mut self,
        sample: impl FnOnce() -> Result<Data, String>,
    ) -> Result<(), String> {
        if !self.player_panels[1] || planner_activity::media_blocked(self.process_runtime.as_ref())?
        {
            return Ok(());
        }
        let data = sample()?;
        if let Some(runtime) = &mut self.comparison {
            runtime.refresh(data);
        } else {
            self.comparison = Some(Runtime::new(data));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data(value: f32) -> Data {
        Data {
            objective: 0,
            rows: vec![(3, [value; 9])],
        }
    }
    #[test]
    fn activity_delivers_only_the_enabled_group_and_keeps_local_pause_independent() {
        let mut host = Host::new([0.; 3]);
        assert!(!host.running);
        for (active, auction, expected) in [
            (true, false, vec![Group::Primary]),
            (true, true, vec![Group::Tertiary]),
            (false, false, vec![]),
        ] {
            host.game_active = active;
            host.auction = auction.then(Auction::default);
            let mut calls = Vec::new();
            host.dispatch_activity(|_, group| {
                calls.push(group);
                Ok(())
            })
            .unwrap();
            assert_eq!(calls, expected);
        }
    }
    #[test]
    fn comparison_hidden_panel_and_known_media_block_keep_samples_and_history_untouched() {
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        host.comparison = Some(Runtime::new(data(137.)));
        let process = process_runtime::test_fixture();
        host.process_runtime = Some(process.clone());
        let baseline = host.comparison.as_ref().unwrap().snapshot.clone();
        host.player_panels[1] = false;
        host.tick_comparison_activity(|| panic!("hidden comparison sampled data"))
            .unwrap();
        assert_eq!(host.comparison.as_ref().unwrap().snapshot, baseline);
        host.player_panels[1] = true;
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::OriginalBypass)
            })
            .unwrap();
        host.tick_comparison_activity(|| panic!("media-blocked comparison sampled data"))
            .unwrap();
        assert_eq!(host.comparison.as_ref().unwrap().snapshot, baseline);
    }
    #[test]
    fn activity_rereads_the_later_group_after_a_primary_mode_change() {
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        let mut calls = Vec::new();
        host.dispatch_activity(|host, group| {
            calls.push(group);
            if group == Group::Primary {
                host.auction = Some(Auction::default());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, vec![Group::Primary, Group::Tertiary]);
        host.auction = None;
        assert_eq!(
            host.dispatch_activity(|host, group| {
                assert_eq!(group, Group::Primary);
                host.auction = Some(Auction::default());
                Err("invented primary failure".into())
            }),
            Err("invented primary failure".into())
        );
    }
    #[test]
    fn comparison_activity_keeps_registered_cadence_while_paused_and_propagates_failures() {
        let mut host = Host::new([0.; 3]);
        host.game_active = true;
        assert!(!host.running);
        let process = process_runtime::test_fixture();
        host.process_runtime = Some(process.clone());
        host.comparison = Some(Runtime::new(data(137.)));
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10);
        let period = f32::from_le_bytes(tasks[0][8..12].try_into().unwrap()) as i32;
        let mut samples = 0;
        for elapsed in [period - 1, 1] {
            openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                assert_eq!(address, 0x4baa10);
                host.dispatch_activity(|host, group| {
                    assert_eq!(group, Group::Primary);
                    host.tick_comparison_activity(|| {
                        samples += 1;
                        Ok(data(41.))
                    })
                })
            })
            .unwrap();
            assert_eq!(samples, usize::from(elapsed == 1));
        }
        let baseline = host.comparison.as_ref().unwrap().snapshot.clone();
        assert_eq!(baseline.data.rows[0].1, [41.; 9]);
        assert!(!baseline.up[baseline.mode][0]);
        assert_eq!(
            host.tick_comparison_activity(|| Err("invented comparison query failure".into())),
            Err("invented comparison query failure".into())
        );
        assert_eq!(host.comparison.as_ref().unwrap().snapshot, baseline);
        tasks[0][0] = 0;
        openmt2001::timers::dispatch(&mut tasks, period, |_, _, _| {
            panic!("disabled activity registration ran")
        })
        .unwrap();
        process.test_poison();
        assert!(
            host.tick_comparison_activity(|| panic!("failed media query sampled comparison"))
                .is_err()
        );
    }
}
