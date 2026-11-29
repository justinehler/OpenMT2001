//! B/H report samples delivered by the existing 4baa10 activity timer.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Clone, Debug)]
pub struct Sample {
    pub business: usize,
    pub record: [u8; 544],
    pub catalog: crate::business_pool::BusinessCatalog,
    pub commodities: [[u8; 28]; 32],
    pub products: Vec<u32>,
    pub capacity: i32,
}
pub type Update = Result<Option<Sample>, String>;

pub struct Subscription {
    pub building: usize,
    pub class: u32,
    pub admitted: Arc<AtomicBool>,
    pub updates: mpsc::Sender<Update>,
}
pub struct Stream {
    pub building: usize,
    pub admitted: Arc<AtomicBool>,
    pub updates: mpsc::Receiver<Update>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.admitted.store(false, Ordering::Relaxed);
    }
}
/// Native 4baa10 group+5 and 43c090 panel admission. Animation and input
/// disabled flags are intentionally absent: event11 bypasses both.
pub fn admitted(group_enabled: u8, draw348: u8, block34c: u8, open345: u8) -> bool {
    group_enabled != 0 && draw348 != 0 && block34c == 0 && open345 != 0
}
pub fn subscribe(building: usize, class: u32) -> (Subscription, Stream) {
    let (updates, receiver) = mpsc::channel();
    let admitted = Arc::new(AtomicBool::new(true));
    (
        Subscription {
            building,
            class,
            admitted: admitted.clone(),
            updates,
        },
        Stream {
            building,
            admitted,
            updates: receiver,
        },
    )
}
impl Subscription {
    #[cfg(feature = "lua4")]
    pub fn sample(&self, session: &crate::session::Session<'_>) -> Update {
        let city = &session.world.city;
        let Some((business, record)) = self.record(&city.buildings, &city.ledgers.businesses)
        else {
            return Ok(None);
        };
        let kind = u32::from_le_bytes(record[4..8].try_into().unwrap()) as usize;
        let info = city
            .catalog
            .info
            .row(kind)
            .ok_or("Report business kind outside catalog")?;
        let building = &city.buildings[self.building];
        let area = (i32::from(building[7]) - i32::from(building[5]) + 1)
            * (i32::from(building[6]) - i32::from(building[4]) + 1);
        let products = city
            .catalog
            .products
            .get(kind)
            .ok_or("Report products outside catalog")?;
        Ok(Some(Sample {
            business,
            record: *record,
            catalog: city.catalog.info.clone(),
            commodities: city.commodities.rows,
            products: products
                .iter()
                .take(usize::from(info[0x4c]))
                .map(|p| p[0])
                .collect(),
            capacity: crate::economy::stock_capacity(
                area,
                building[8],
                f32::from_le_bytes(info[0x58..0x5c].try_into().unwrap()),
            ),
        }))
    }
    /// 419820/40c890 test selected building, linked-business +1c, then class
    /// +0 (retail 0, residential 1). Ownership is not a validity predicate.
    /// 4455a0 treats -1 as absent; building retirement clears this link.
    pub fn record<'a>(
        &self,
        buildings: &[[u8; 916]],
        businesses: &'a [[u8; 544]],
    ) -> Option<(usize, &'a [u8; 544])> {
        let building = buildings.get(self.building)?;
        let slot = u32::from_le_bytes(building[0x1c..0x20].try_into().unwrap()) as usize;
        let record = businesses.get(slot)?;
        (u32::from_le_bytes(record[..4].try_into().unwrap()) == self.class)
            .then_some((slot, record))
    }
    pub fn tick(&self, media_blocked: bool, sample: impl FnOnce() -> Update) -> bool {
        // 4baa10 group+5, then 43c090:348/34c/open345/global8fca98.
        // Disabled1d and animation busy deliberately do not gate message11.
        if media_blocked || !self.admitted.load(Ordering::Relaxed) {
            return true;
        }
        let update = sample();
        let open = !matches!(update, Ok(None));
        self.updates.send(update).is_ok() && open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(record: [u8; 544]) -> Sample {
        Sample {
            business: 0,
            record,
            catalog: crate::business_pool::BusinessCatalog::from_rows([[0; 116]; 45]),
            commodities: [[0; 28]; 32],
            products: vec![],
            capacity: 0,
        }
    }
    fn activity_timer() -> Vec<crate::timers::Task> {
        crate::timers::startup_tasks([0; 20])
            .into_iter()
            .filter(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10)
            .collect()
    }
    #[test]
    fn business_and_residential_close_on_tick_after_link_disappears_or_class_changes() {
        for class in [0, 1] {
            for change_type in [false, true] {
                let (report, stream) = subscribe(0, class);
                let mut buildings = [[0; 916]];
                let mut records = [[0; 544]];
                records[0][..4].copy_from_slice(&class.to_le_bytes());
                let mut tasks = activity_timer();
                if change_type {
                    records[0][..4].copy_from_slice(&(1 - class).to_le_bytes());
                } else {
                    buildings[0][0x1c..0x20].copy_from_slice(&u32::MAX.to_le_bytes());
                }
                let mut deliver = |_: usize, _: u32, _: &mut Vec<crate::timers::Task>| {
                    report.tick(false, || {
                        Ok(report.record(&buildings, &records).map(|(_, r)| sample(*r)))
                    });
                    Ok(())
                };
                crate::timers::dispatch(&mut tasks, 1999, &mut deliver).unwrap();
                assert!(stream.updates.try_recv().is_err());
                crate::timers::dispatch(&mut tasks, 1, &mut deliver).unwrap();
                assert!(stream.updates.try_recv().unwrap().unwrap().is_none());
            }
        }
    }
    #[test]
    fn report_values_step_only_on_registered_two_second_tick() {
        for class in [0, 1] {
            let (report, stream) = subscribe(0, class);
            let mut record = [0; 544];
            record[..4].copy_from_slice(&class.to_le_bytes());
            let mut tasks = activity_timer();
            for value in [10, 20] {
                record[0x80] = value;
                for elapsed in [250, 250, 1499] {
                    crate::timers::dispatch(&mut tasks, elapsed, |_, _, _| {
                        report.tick(false, || Ok(Some(sample(record))));
                        Ok(())
                    })
                    .unwrap();
                    assert!(stream.updates.try_recv().is_err());
                }
                crate::timers::dispatch(&mut tasks, 1, |_, _, _| {
                    report.tick(false, || Ok(Some(sample(record))));
                    Ok(())
                })
                .unwrap();
                assert_eq!(
                    stream.updates.try_recv().unwrap().unwrap().unwrap().record[0x80],
                    value
                );
            }
        }
    }
    #[test]
    fn hidden_closed_and_media_blocked_reports_do_not_read_or_publish() {
        let (report, stream) = subscribe(0, 0);
        report.admitted.store(false, Ordering::Relaxed);
        assert!(report.tick(false, || panic!("hidden panel read")));
        report.admitted.store(true, Ordering::Relaxed);
        assert!(report.tick(true, || panic!("media-blocked panel read")));
        assert!(stream.updates.try_recv().is_err());
        drop(stream);
        assert!(report.tick(false, || panic!("closed panel read")));
    }
    #[test]
    fn native_admission_accepts_any_nonzero_enable_and_rejects_each_block() {
        assert!(admitted(2, 255, 0, 2));
        for gates in [(0, 1, 0, 1), (1, 0, 0, 1), (1, 1, 1, 1), (1, 1, 0, 0)] {
            assert!(!admitted(gates.0, gates.1, gates.2, gates.3));
        }
    }
    #[test]
    fn ownership_and_activity_bytes_are_not_native_validity_gates() {
        let (report, _stream) = subscribe(0, 0);
        let buildings = [[0; 916]];
        let mut records = [[0; 544]];
        for owner in [0, 1, 2] {
            records[0][10] = owner;
            assert!(report.record(&buildings, &records).is_some());
        }
        assert!(report.record(&[], &records).is_none());
    }
}
