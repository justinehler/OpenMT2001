//! Auction property map's finite consumer of the existing 0x4baa10 row.
use super::*;
use openmt2001::auction_panel::{MapBlock, map_hover::Activity};
use std::sync::{Mutex, Weak};

impl Host {
    pub fn watch_auction_map(&mut self, activity: Weak<Mutex<Activity>>) {
        self.auction_map_activity = Some(activity);
    }

    fn tick_auction_map(&mut self, sample: impl FnOnce(&mut Activity)) -> Result<(), String> {
        let Some(activity) = self.auction_map_activity.as_ref().and_then(Weak::upgrade) else {
            self.auction_map_activity = None;
            return Ok(());
        };
        // 0x43c090: unresolved process values mean the media branch is not
        // taken. In particular a fresh process has no media probe result.
        let blocked = match self
            .process_runtime
            .as_ref()
            .map(|p| p.byte(process_runtime::Byte::Media8fca98))
        {
            None
            | Some(Err(
                process_runtime::Error::MediaProbeUnavailable | process_runtime::Error::Absent,
            )) => false,
            Some(Ok(byte)) => byte != 0,
            Some(Err(_)) => return Ok(()),
        };
        let Ok(mut activity) = activity.lock() else {
            return Ok(());
        };
        if activity.admitted && !blocked {
            sample(&mut activity);
        }
        Ok(())
    }

    pub(super) fn refresh_auction_map(&mut self, session: &Session<'_>) -> Result<(), String> {
        self.tick_auction_map(|activity| {
            // 0x43de0b snapshots the live topology count before its row scan.
            let count = session.world.topology.count617624().clamp(0, 52) as usize;
            let blocks = session.world.categories[..count]
                .iter()
                .enumerate()
                .map(|(category, row)| {
                    let float = |at| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
                    MapBlock {
                        category,
                        flags: row[0x90],
                        center: [float(0xe0), float(0xe4)],
                        size: [float(0xd0), float(0xd4)],
                        color: 0,
                        owner: None,
                    }
                })
                .collect::<Vec<_>>();
            activity.sample(&blocks);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::auction_panel::map_hover::Request;
    use std::sync::Arc;

    #[test]
    fn auction_map_activity_uses_two_second_timer_with_fresh_process_and_local_pause() {
        let process = process_runtime::test_fixture();
        assert_eq!(
            process.byte(process_runtime::Byte::Media8fca98),
            Err(process_runtime::Error::MediaProbeUnavailable)
        );
        let mut host = Host::new([0.; 3]);
        host.process_runtime = Some(process.clone());
        assert!(!host.running);
        let activity = Arc::new(Mutex::new(Activity {
            admitted: true,
            request: Some(Request {
                bounds: [0., 0., 100., 100.],
                pointer: Some([50, 50]),
                blocked: false,
                modal: false,
                restricted: None,
            }),
            ..Default::default()
        }));
        host.watch_auction_map(Arc::downgrade(&activity));
        let mut tasks = openmt2001::timers::startup_tasks([0; 20])
            .into_iter()
            .filter(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10)
            .collect();
        let mut block = MapBlock {
            category: 7,
            flags: 0,
            center: [0.; 2],
            size: [100.; 2],
            color: 0,
            owner: None,
        };
        for flag in [0, 1] {
            block.flags = flag;
            for elapsed in [1999, 1] {
                openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                    assert_eq!(address, 0x4baa10);
                    host.tick_auction_map(|activity| activity.sample([&block]))
                        .unwrap();
                    Ok(())
                })
                .unwrap();
                let refresh = activity.lock().unwrap().refresh.take();
                assert_eq!(refresh.is_some(), elapsed == 1);
                if let Some((_, hover)) = refresh {
                    assert_eq!(hover.category, (flag == 0).then_some(7));
                    assert!(hover.reset_cursor);
                }
            }
        }
        activity.lock().unwrap().admitted = false;
        host.tick_auction_map(|_| panic!("hidden panel sampled"))
            .unwrap();
        activity.lock().unwrap().admitted = true;
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::OriginalBypass)
            })
            .unwrap();
        host.tick_auction_map(|_| panic!("media-blocked panel sampled"))
            .unwrap();
        drop(activity);
        host.tick_auction_map(|_| panic!("closed view sampled"))
            .unwrap();
        assert!(host.auction_map_activity.is_none());
    }
    #[test]
    fn auction_map_activity_skips_failed_optional_observations() {
        let mut host = Host::new([0.; 3]);
        let activity = Arc::new(Mutex::new(Activity {
            admitted: true,
            ..Default::default()
        }));
        host.watch_auction_map(Arc::downgrade(&activity));
        let process = process_runtime::test_fixture();
        process.test_poison();
        host.process_runtime = Some(process);
        host.tick_auction_map(|_| panic!("poisoned process must not sample hover"))
            .unwrap();
        host.process_runtime = None;
        let other = activity.clone();
        let _ = std::thread::spawn(move || {
            let _guard = other.lock().unwrap();
            panic!("intentional hover observation poison");
        })
        .join();
        host.tick_auction_map(|_| panic!("poisoned hover must not sample"))
            .unwrap();
    }
}
