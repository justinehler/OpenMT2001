//! 0x4ba949 -> 0x4c3a20 individual selection and mode-5 live inspection.
use super::{FreshRequest, Inspection, camera_live, camera_producer};
use openmt2001::{
    camera::{bank::Capture, primary::ResidentFollow},
    resident::AuxiliaryBinding,
};
use std::{sync::mpsc, time::Instant};

#[derive(Clone)]
pub(super) struct Query {
    pub id: usize,
    pub kind: u16,
    pub binding: Option<AuxiliaryBinding>,
}
pub(super) struct Snapshot {
    pub query: Query,
    pub source: crate::live_host::camera_bridge::ResidentSource,
    pub binding: AuxiliaryBinding,
    pub report: openmt2001::citizen::Report,
    pub follow: ResidentFollow,
    pub indoor_category: Option<u32>,
}
impl Snapshot {
    /// Runs on the Session worker. Re-read the actual allocation on refresh;
    /// neither a model vector index nor a reused resident number is identity.
    pub fn capture(session: &crate::fresh_city::Session<'_>, query: Query) -> Result<Self, String> {
        let world = &session.world;
        if !matches!(query.kind, 1 | 2) || query.id >= world.ledgers.residents.active_count as usize
        {
            return Err("citizen is outside live resident prefix".into());
        }
        let pool = &world.creation.auxiliary;
        let binding = if let Some(binding) = &query.binding {
            binding.clone()
        } else {
            let index = pool.slots()[..pool.used()]
                .iter()
                .position(|a| {
                    u16::from_le_bytes(a[0x30..0x32].try_into().unwrap()) == query.kind
                        && u32::from_le_bytes(a[0x38..0x3c].try_into().unwrap()) as usize
                            == query.id
                })
                .ok_or("picked citizen descriptor is no longer live")?;
            pool.bind(index)?
        };
        let auxiliary = pool.resolve(&binding)?;
        if u16::from_le_bytes(auxiliary[0x30..0x32].try_into().unwrap()) != query.kind
            || u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize != query.id
        {
            return Err("citizen descriptor identity changed".into());
        }
        let node = world.ledgers.residents.nodes[query.id].as_bytes();
        let f = |bytes: &[u8], at| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let category = world
            .categories
            .get(node[0x7c] as usize)
            .ok_or("citizen current category leaves pool")?;
        let activity = u32::from_le_bytes(node[0xcc..0xd0].try_into().unwrap());
        Ok(Self {
            report: openmt2001::citizen::Report::from_world(world, query.id)?,
            source: crate::live_host::camera_bridge::ResidentSource::capture(session),
            follow: ResidentFollow {
                position: [f(auxiliary, 4), f(auxiliary, 8), f(auxiliary, 12)],
                heading: f(auxiliary, 0x14),
                local_xz: [f(node, 0xac), f(node, 0xb4)],
                category_xz: [f(category, 0x54), f(category, 0x58)],
            },
            indoor_category: matches!(activity, 2 | 5)
                .then(|| u32::from_le_bytes(category[..4].try_into().unwrap())),
            binding,
            query,
        })
    }
}
pub(super) struct Return {
    pub controls: camera_producer::Controls,
    pub raw: Capture,
    pub selection: Option<camera_live::ui_selection::SelectionState>,
    pub details: bool,
}
pub(super) struct Active {
    pub snapshot: Snapshot,
    pub first_person: bool,
    pub prior: Return,
}
struct Pending {
    result: mpsc::Receiver<Result<Snapshot, String>>,
    select: Option<bool>,
    epoch: openmt2001::level_startup::SourceEpoch,
}
#[derive(Default)]
pub(super) struct State {
    pub active: Option<Active>,
    pub scroll: usize,
    pending: Option<Pending>,
    last_query: Option<Instant>,
}
impl Inspection {
    pub(super) fn pick_citizen(
        &mut self,
        id: usize,
        kind: u16,
        first_person: bool,
    ) -> Result<(), String> {
        if self.camera_producer.is_none() {
            return Err("citizen selection requires live camera producer".into());
        }
        self.request_citizen(
            Query {
                id,
                kind,
                binding: None,
            },
            Some(first_person),
        )
    }
    fn request_citizen(&mut self, query: Query, select: Option<bool>) -> Result<(), String> {
        let epoch = self
            .camera_epoch
            .ok_or("citizen selection has no World origin")?;
        let (reply, result) = mpsc::channel();
        self._fresh_session
            .as_ref()
            .ok_or("citizen Session closed")?
            .send(FreshRequest::Citizen { query, reply })
            .map_err(|e| e.to_string())?;
        self.citizen.pending = Some(Pending {
            result,
            select,
            epoch,
        });
        self.citizen.last_query = Some(Instant::now());
        Ok(())
    }
    pub(super) fn poll_citizen(&mut self) -> Result<(), String> {
        if let Some(pending) = &self.citizen.pending {
            let result = match pending.result.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("citizen Session disconnected".into()))
                }
            };
            if let Some(result) = result {
                let pending = self.citizen.pending.take().unwrap();
                if self.camera_epoch != Some(pending.epoch) {
                    return Ok(());
                }
                match result {
                    Ok(snapshot) => {
                        if let Some(first_person) = pending.select {
                            let controls = camera_producer::Controls::read(self);
                            let producer = self
                                .camera_producer
                                .as_mut()
                                .ok_or("citizen camera retired")?;
                            let raw = producer.capture();
                            let selection = producer.select_citizen(&snapshot, first_person)?;
                            let prior =
                                self.citizen
                                    .active
                                    .take()
                                    .map(|a| a.prior)
                                    .unwrap_or(Return {
                                        controls,
                                        raw,
                                        selection,
                                        details: self.details_visible,
                                    });
                            self.citizen.active = Some(Active {
                                snapshot,
                                first_person,
                                prior,
                            });
                            self.citizen.scroll = 0;
                            self.selected = None;
                            self.details_visible = true;
                            self.hovered = None;
                            self.information = None;
                            self.title_state = None;
                            self.reframe_pending = true;
                        } else if let Some(active) = &mut self.citizen.active {
                            if snapshot.binding != active.snapshot.binding {
                                return Err("citizen refresh changed allocation".into());
                            }
                            active.snapshot = snapshot;
                        }
                    }
                    Err(error) => {
                        self.close_citizen()?;
                        self.save_dialog.message = Some(error);
                    }
                }
            }
        }
        if self.citizen.pending.is_none()
            && self
                .citizen
                .last_query
                .is_none_or(|last| last.elapsed().as_millis() >= 100)
            && let Some(active) = &self.citizen.active
        {
            let mut query = active.snapshot.query.clone();
            query.binding = Some(active.snapshot.binding.clone());
            self.request_citizen(query, None)?;
        }
        Ok(())
    }
    pub(super) fn update_citizen_camera(
        &mut self,
        assets: &crate::selection::Assets,
        amount: f32,
    ) -> Result<(), String> {
        let Some(active) = &self.citizen.active else {
            return Ok(());
        };
        let producer = self
            .camera_producer
            .as_mut()
            .ok_or("citizen camera retired")?;
        self.camera =
            producer.follow_citizen(&active.snapshot, active.first_person, assets, amount)?;
        self.reframe_pending = true;
        Ok(())
    }
    pub(super) fn close_citizen(&mut self) -> Result<bool, String> {
        self.citizen.pending = None;
        let Some(active) = self.citizen.active.take() else {
            return Ok(false);
        };
        let producer = self
            .camera_producer
            .as_mut()
            .ok_or("citizen camera retired")?;
        producer.restore_citizen(active.prior.raw, active.prior.selection)?;
        active.prior.controls.put(self);
        self.details_visible = active.prior.details;
        self.information = None;
        self.title_state = None;
        self.hovered = None;
        self.reframe_pending = true;
        Ok(true)
    }
}
