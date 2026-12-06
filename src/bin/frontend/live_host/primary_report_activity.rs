//! 0x4baa10 -> 0x43c810 -> 0x41fc80, expanded business/resident reports.
use super::*;
use openmt2001::primary_report_activity::{self as activity, OperationsWatch, ResidentWatch};

impl Host {
    pub fn watch_operations(&mut self, watch: OperationsWatch) {
        self.operations_activity = Some(watch);
    }

    pub fn watch_resident_report(&mut self, watch: ResidentWatch) {
        self.resident_activity = Some(watch);
    }

    fn primary_report_media_blocked(&self) -> Result<bool, String> {
        match self
            .process_runtime
            .as_ref()
            .map(|process| process.byte(process_runtime::Byte::Media8fca98))
        {
            None | Some(Err(process_runtime::Error::MediaProbeUnavailable)) => Ok(false),
            Some(Ok(byte)) => Ok(byte != 0),
            Some(Err(error)) => Err(error.to_string()),
        }
    }

    pub(super) fn refresh_primary_reports(
        &mut self,
        session: &Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        let blocked = self.primary_report_media_blocked()?;
        activity::tick(&mut self.operations_activity, blocked, |query| {
            session.sample_business_operations(query.building, query.bounds, assets.image)
        })?;
        activity::tick(&mut self.resident_activity, blocked, |query| {
            query.sample(session)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use activity::{OperationsQuery, ResidentQuery, Stream};

    #[test]
    #[ignore = "requires supplied city and assets; runs the actual registered Host callback"]
    fn primary_report_activity_samples_authoritative_paused_world_only_on_callback() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(|| {
                super::super::report_activity_tests::with_report_session(|session, assets| {
                    let bounds = [10., 20., 170., 280.];
                    let initial = (0..session.world.buildings.len())
                        .find_map(|building| {
                            session
                                .sample_business_operations(building, bounds, assets.image)
                                .ok()
                        })
                        .expect("fixture has an inspectable business");
                    let building = initial.building;
                    let business = u32::from_le_bytes(
                        session.world.buildings[building][0x1c..0x20]
                            .try_into()
                            .unwrap(),
                    ) as usize;
                    let operations = Stream::new(OperationsQuery { building, bounds });
                    let query = session.world.creation.auxiliary.slots()
                        [..session.world.creation.auxiliary.used()]
                        .iter()
                        .enumerate()
                        .find_map(|(slot, descriptor)| {
                            let id = u32::from_le_bytes(descriptor[0x38..0x3c].try_into().unwrap())
                                as usize;
                            let query = ResidentQuery {
                                id,
                                kind: u16::from_le_bytes(
                                    descriptor[0x30..0x32].try_into().unwrap(),
                                ),
                                binding: session.world.creation.auxiliary.bind(slot).ok()?,
                            };
                            query.sample(session).ok()?;
                            let resident = session.world.ledgers.residents.nodes.get(id)?;
                            usize::try_from(resident.account_index())
                                .ok()
                                .filter(|&index| {
                                    index < session.world.ledgers.residents.accounts.len()
                                })?;
                            Some(query)
                        })
                        .expect("fixture has an allocated resident with an account");
                    let account =
                        session.world.ledgers.residents.nodes[query.id].account_index() as usize;
                    let resident = Stream::new(query.clone());
                    operations.frame(true).unwrap();
                    resident.frame(true).unwrap();
                    let mut host = Host::new([0.; 3]);
                    host.game_active = true; // an active presented city, as the activity gate requires
                    assert!(!host.running);
                    host.process_runtime = Some(process_runtime::test_fixture());
                    host.watch_operations(operations.watch());
                    host.watch_resident_report(resident.watch());
                    // Leave the same city and report targets installed. Only their
                    // authoritative inputs change; no scene snapshot is requested.
                    session.world.ledgers.businesses[business][0x28..0x2c]
                        .copy_from_slice(&(-137.25f32).to_le_bytes());
                    let mut bytes = *session.world.ledgers.residents.accounts[account].as_bytes();
                    bytes[0x88..0x8c].copy_from_slice(&981.5f32.to_le_bytes());
                    session.world.ledgers.residents.accounts[account] =
                        openmt2001::resident::SpendingAccount::from_bytes(bytes);
                    let before_businesses = session.world.ledgers.businesses.clone();
                    let before_resident =
                        *session.world.ledgers.residents.nodes[query.id].as_bytes();
                    let before_clock = session.world.clock;
                    let expected = session
                        .sample_business_operations(building, bounds, assets.image)
                        .unwrap();
                    assert_ne!(expected.report, initial.report);
                    let expected_resident = query.sample(session).unwrap();
                    for task in &mut session.hooks.timers {
                        task[0] = u8::from(
                            u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10,
                        );
                        task[12..16].fill(0);
                    }
                    host.frame(session, assets, 1999);
                    assert!(operations.frame(true).unwrap().is_none());
                    assert!(resident.frame(true).unwrap().is_none());
                    host.frame(session, assets, 1);
                    assert!(host.failure.is_none(), "{:?}", host.failure);
                    let sample = operations.frame(true).unwrap().unwrap().unwrap();
                    assert_eq!(sample.report, expected.report);
                    assert_eq!(sample.graph, expected.graph);
                    assert_eq!(sample.base_value, expected.base_value);
                    assert_eq!(
                        resident.frame(true).unwrap().unwrap().unwrap(),
                        expected_resident
                    );
                    assert_eq!(session.world.ledgers.businesses, before_businesses);
                    assert_eq!(
                        session.world.ledgers.residents.nodes[query.id].as_bytes(),
                        &before_resident
                    );
                    assert_eq!(
                        session.world.ledgers.residents.accounts[account].as_bytes(),
                        &bytes
                    );
                    assert_eq!(session.world.clock, before_clock);
                    operations.frame(false).unwrap();
                    resident.frame(false).unwrap();
                    host.frame(session, assets, 2000);
                    assert!(operations.frame(true).unwrap().is_none());
                    assert!(resident.frame(true).unwrap().is_none());
                    drop(operations);
                    drop(resident);
                    host.frame(session, assets, 2000);
                    assert!(host.operations_activity.is_none());
                    assert!(host.resident_activity.is_none());
                });
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
