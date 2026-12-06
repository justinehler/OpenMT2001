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
#[derive(Clone)]
pub(super) struct Snapshot {
    pub query: Query,
    pub source: crate::live_host::camera_bridge::ResidentSource,
    pub binding: AuxiliaryBinding,
    pub report: openmt2001::citizen::Report,
    pub follow: ResidentFollow,
    pub indoor_category: Option<u32>,
}
impl Snapshot {
    /// Read eligibility and the descriptor from the same Session World.
    pub(super) fn next(
        session: &crate::fresh_city::Session<'_>,
        after: Option<usize>,
    ) -> Result<Option<Self>, String> {
        let world = &session.world;
        let rows = world
            .ledgers
            .residents
            .nodes
            .get(..world.ledgers.residents.active_count as usize)
            .ok_or("resident prefix leaves pool")?;
        let Some(id) = openmt2001::citizen::next_resident(rows, after) else {
            return Ok(None);
        };
        let pool = &world.creation.auxiliary;
        // 0x4ba860 passes this pool index directly to 0x4dfba0.
        let binding = pool.bind(id)?;
        let descriptor = pool.resolve(&binding)?;
        let kind = u16::from_le_bytes(descriptor[0x30..0x32].try_into().unwrap());
        Self::capture(
            session,
            Query {
                id,
                kind,
                binding: Some(binding),
            },
        )
        .map(Some)
    }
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
                category_xz: category_center(category),
            },
            indoor_category: matches!(activity, 2 | 5)
                .then(|| u32::from_le_bytes(category[..4].try_into().unwrap())),
            binding,
            query,
        })
    }
}
// 0x481a90 reads the current category's world center.
fn category_center(category: &[u8]) -> [f32; 2] {
    [0xe0, 0xe4].map(|at| f32::from_le_bytes(category[at..at + 4].try_into().unwrap()))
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
type SnapshotResult = Result<Option<Snapshot>, String>;
type SelectionReply = (SnapshotResult, Option<bool>);

struct Pending {
    result: mpsc::Receiver<SnapshotResult>,
    select: Option<bool>,
    epoch: openmt2001::level_startup::SourceEpoch,
}
struct ReportPending {
    result: mpsc::Receiver<Result<openmt2001::citizen::Report, String>>,
    epoch: openmt2001::level_startup::SourceEpoch,
    binding: AuxiliaryBinding,
}
struct Panel {
    report: openmt2001::citizen::Report,
    scroll: usize,
    prepared: openmt2001::render::PreparedScene,
    targets: Vec<crate::locator::CitizenTarget>,
}
#[derive(Default)]
pub(super) struct State {
    pub active: Option<Active>,
    camera_follow: Option<Active>,
    pub scroll: usize,
    pending: Option<Pending>,
    report_pending: Option<ReportPending>,
    last_query: Option<Instant>,
    report_activity: Option<
        openmt2001::primary_report_activity::Stream<
            openmt2001::primary_report_activity::ResidentQuery,
            openmt2001::citizen::Report,
        >,
    >,
    panel: Option<Panel>,
    next_presses: usize,
    /// The outstanding selection came from the G cycle, not from a pick.
    cycling: bool,
    link_pressed: Option<openmt2001::citizen::Link>,
    pub(super) shortcut_input: super::camera_keys::ResidentInput,
}
impl State {
    pub(super) fn cancel_pending(&mut self) {
        self.pending = None;
        self.report_pending = None;
        self.report_activity = None;
        self.next_presses = 0;
        self.cycling = false;
        self.link_pressed = None;
        self.shortcut_input.clear();
    }
    pub(super) fn queue_next(&mut self) {
        self.next_presses += 1;
    }
    fn next_request(&mut self) -> Option<Option<usize>> {
        if self.pending.is_some() || self.next_presses == 0 {
            return None;
        }
        self.next_presses -= 1;
        Some(self.active.as_ref().map(|active| active.snapshot.query.id))
    }
    pub(super) fn select(&mut self, snapshot: Snapshot, first_person: bool, prior: Return) {
        self.report_pending = None;
        self.report_activity = None;
        let prior = self.active.take().map_or(prior, |active| active.prior);
        self.active = Some(Active {
            snapshot,
            first_person,
            prior,
        });
        self.scroll = 0;
    }
    pub(super) fn following(&self) -> Option<&Active> {
        self.active.as_ref().or(self.camera_follow.as_ref())
    }
    pub(super) fn enter_strategic(&mut self) {
        self.cancel_pending();
        self.panel = None;
        self.report_activity = None;
        if let Some(active) = self.active.take() {
            self.camera_follow = Some(active);
        }
    }
    /// Compass return with no strategic pick: the resident that was selected
    /// at entry is the selection again (its follow runs only if the restored
    /// camera kind is a follow kind).
    pub(super) fn leave_strategic(&mut self) {
        if self.active.is_none() {
            self.active = self.camera_follow.take();
        }
    }
    fn close(&mut self) -> Option<Return> {
        self.camera_follow = None;
        self.cancel_pending();
        self.panel = None;
        self.active.take().map(|active| active.prior)
    }
    fn refresh_pose(&mut self, mut snapshot: Snapshot) -> Result<(), String> {
        if let Some(active) = self.active.as_mut().or(self.camera_follow.as_mut()) {
            if snapshot.binding != active.snapshot.binding {
                return Err("citizen refresh changed allocation".into());
            }
            // Camera samples keep their existing cadence (H06 is separate).
            // Only entry and the registered activity consumer replace fields.
            snapshot.report = active.snapshot.report.clone();
            active.snapshot = snapshot;
        }
        Ok(())
    }

    fn poll_report(
        &mut self,
        epoch: Option<openmt2001::level_startup::SourceEpoch>,
    ) -> Result<(), String> {
        let Some(pending) = &self.report_pending else {
            return Ok(());
        };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(mpsc::TryRecvError::Disconnected) => Err("Resident report Session closed".into()),
        };
        let pending = self.report_pending.take().unwrap();
        if epoch == Some(pending.epoch)
            && let Some(active) = &mut self.active
            && active.snapshot.binding == pending.binding
        {
            active.snapshot.report = result?;
            self.panel = None;
        }
        Ok(())
    }

    fn report_frame(
        &mut self,
        admitted: bool,
    ) -> Result<Option<openmt2001::primary_report_activity::ResidentWatch>, String> {
        use openmt2001::primary_report_activity::{ResidentQuery, Stream};
        let Some(active) = &self.active else {
            self.report_activity = None;
            return Ok(None);
        };
        if self.report_pending.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|pending| pending.select.is_some())
        {
            self.report_activity = None;
            return Ok(None);
        }
        let watch = if self.report_activity.is_none() {
            let stream = Stream::new(ResidentQuery {
                id: active.snapshot.query.id,
                kind: active.snapshot.query.kind,
                binding: active.snapshot.binding.clone(),
            });
            let watch = stream.watch();
            self.report_activity = Some(stream);
            Some(watch)
        } else {
            None
        };
        if let Some(update) = self.report_activity.as_ref().unwrap().frame(admitted)? {
            self.active.as_mut().unwrap().snapshot.report = update?;
        }
        Ok(watch)
    }
    fn take_reply(
        &mut self,
        epoch: Option<openmt2001::level_startup::SourceEpoch>,
    ) -> Option<SelectionReply> {
        let pending = self.pending.as_ref()?;
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("citizen Session disconnected".into()),
        };
        let pending = self.pending.take().unwrap();
        (epoch == Some(pending.epoch)).then_some((result, pending.select))
    }
    pub(super) fn link_mouse(
        &mut self,
        button: winit::event::MouseButton,
        point: Option<[f32; 2]>,
        pressed: bool,
    ) -> (bool, Option<openmt2001::citizen::Link>) {
        if button != winit::event::MouseButton::Left {
            if button == winit::event::MouseButton::Right && pressed {
                self.link_pressed = None;
            }
            return (false, None);
        }
        // A refreshed/scrolled report cannot activate a stale prepared row.
        let target = self
            .panel
            .as_ref()
            .filter(|panel| {
                panel.scroll == self.scroll
                    && self
                        .active
                        .as_ref()
                        .is_some_and(|a| a.snapshot.report == panel.report)
            })
            .and_then(|panel| {
                panel
                    .targets
                    .iter()
                    .find(|target| point.is_some_and(|p| target.contains(p)))
            })
            .map(|target| target.link.clone());
        let consumed = if pressed {
            target.is_some()
        } else {
            self.link_pressed.is_some()
        };
        let link = activate_link(&mut self.link_pressed, target, pressed);
        (consumed, link)
    }
    pub(super) fn panel(
        &mut self,
        assets: &crate::locator::Assets,
        renderer: &openmt2001::render::Renderer,
    ) -> Result<&openmt2001::render::PreparedScene, String> {
        let report = &self
            .active
            .as_ref()
            .ok_or("citizen panel is closed")?
            .snapshot
            .report;
        if self
            .panel
            .as_ref()
            .is_none_or(|panel| panel.report != *report || panel.scroll != self.scroll)
        {
            let (prepared, _, targets) = assets.citizen_panel(renderer, report, self.scroll)?;
            self.panel = Some(Panel {
                prepared,
                targets,
                report: report.clone(),
                scroll: self.scroll,
            });
        }
        Ok(&self.panel.as_ref().unwrap().prepared)
    }
}
fn activate_link(
    held: &mut Option<openmt2001::citizen::Link>,
    target: Option<openmt2001::citizen::Link>,
    pressed: bool,
) -> Option<openmt2001::citizen::Link> {
    if pressed {
        *held = target;
        None
    } else {
        let origin = held.take();
        target.filter(|target| origin.as_ref() == Some(target))
    }
}

/// 0x48dbf0 reads the selected level's tutorial flag (+85c), zero for null.
/// Registration 0x48d320 sets it for level categories 1 and 7.
pub(super) fn selected_level_busy(catalog: &openmt2001::level_catalog::Catalog) -> u8 {
    u8::from(
        catalog
            .selected_level()
            .is_some_and(|level| level.bytes[0x85c] != 0),
    )
}

pub(super) fn link_hit(
    link: &openmt2001::citizen::Link,
    blocks: &[openmt2001::board::Block],
    buildings: &[openmt2001::render_scene::InspectionBuilding],
) -> Option<crate::selection::Hit> {
    let category = blocks.iter().position(|block| block.id == link.category)?;
    let building = buildings.iter().position(|building| {
        building.category == link.category
            && building.runtime_slot.or(building.saved_slot) == Some(link.building)
    })?;
    Some(crate::selection::Hit {
        category,
        building: Some(building),
    })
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
        self.citizen.cancel_pending();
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
    /// 0x40a6e0 refreshes the report at Info activation, independently of follow.
    pub(super) fn refresh_citizen_report(&mut self) -> Result<(), String> {
        let Some(active) = &self.citizen.active else {
            return Ok(());
        };
        let epoch = self
            .camera_epoch
            .ok_or("Resident report has no World origin")?;
        let query = openmt2001::primary_report_activity::ResidentQuery {
            id: active.snapshot.query.id,
            kind: active.snapshot.query.kind,
            binding: active.snapshot.binding.clone(),
        };
        let (reply, result) = mpsc::channel();
        self._fresh_session
            .as_ref()
            .ok_or("Resident report Session closed")?
            .send(FreshRequest::ResidentReport {
                query: query.clone(),
                reply,
            })
            .map_err(|e| e.to_string())?;
        self.citizen.report_pending = Some(ReportPending {
            result,
            epoch,
            binding: query.binding,
        });
        self.citizen.report_activity = None;
        self.citizen.panel = None;
        self.citizen.scroll = 0;
        Ok(())
    }
    pub(super) fn poll_citizen(&mut self) -> Result<(), String> {
        self.citizen.poll_report(self.camera_epoch)?;
        if let Some((result, select)) = self.citizen.take_reply(self.camera_epoch) {
            let cycle = std::mem::take(&mut self.citizen.cycling);
            match result {
                Ok(Some(snapshot)) => {
                    if let Some(first_person) = select {
                        // 0x4c3a20 publishes only a changed descriptor/related
                        // object. The G branch (0x4ba79b) does not go through it:
                        // it always re-follows (kind 9), even for the same household.
                        if !cycle
                            && self.citizen.active.as_ref().is_some_and(|active| {
                                active.snapshot.binding == snapshot.binding
                                    && active.snapshot.query.id == snapshot.query.id
                                    && active.snapshot.query.kind == snapshot.query.kind
                            })
                        {
                            return Ok(());
                        }
                        let controls = camera_producer::Controls::read(self);
                        let producer = self
                            .camera_producer
                            .as_mut()
                            .ok_or("citizen camera retired")?;
                        let raw = producer.capture();
                        let selection = producer.select_citizen(&snapshot, first_person)?;
                        self.hide_adjustment();
                        self.planning = None;
                        self.planning_pending = None;
                        self.citizen.select(
                            snapshot,
                            first_person,
                            Return {
                                controls,
                                raw,
                                selection,
                                details: self.details_visible,
                            },
                        );
                        self.selected = None;
                        self.hovered = None;
                        self.information = None;
                        self.title_state = None;
                        self.reframe_pending = true;
                    } else {
                        self.citizen.refresh_pose(snapshot)?;
                    }
                }
                Ok(None) => (), // No eligible resident: retain selection and camera.
                Err(error) => {
                    self.close_citizen()?;
                    self.save_dialog.message = Some(error);
                }
            }
        }
        if let Some(after) = self.citizen.next_request() {
            let epoch = self
                .camera_epoch
                .ok_or("citizen selection has no World origin")?;
            let (reply, result) = mpsc::channel();
            self._fresh_session
                .as_ref()
                .ok_or("citizen Session closed")?
                .send(FreshRequest::NextCitizen { after, reply })
                .map_err(|e| e.to_string())?;
            self.citizen.pending = Some(Pending {
                result,
                select: Some(false),
                epoch,
            });
            self.citizen.cycling = true;
            self.citizen.last_query = Some(Instant::now());
        }
        if self.citizen.pending.is_none()
            && self
                .citizen
                .last_query
                .is_none_or(|last| last.elapsed().as_millis() >= 100)
            && let Some(active) = self.citizen.following()
        {
            let mut query = active.snapshot.query.clone();
            query.binding = Some(active.snapshot.binding.clone());
            self.request_citizen(query, None)?;
        }
        let admitted = self.primary_reports_admitted();
        match self.citizen.report_frame(admitted) {
            Ok(Some(watch)) => {
                self._fresh_session
                    .as_ref()
                    .ok_or("citizen Session closed")?
                    .send(FreshRequest::WatchResidentReport(watch))
                    .map_err(|e| e.to_string())?;
            }
            Ok(None) => (),
            Err(error) => {
                self.close_citizen()?;
                self.save_dialog.message = Some(error);
            }
        }
        Ok(())
    }
    /// 0x4e02d0 runs only the callback of the current camera kind: 0x481a90
    /// (9), 0x4819c0 (10) and the block orbit (12) that 0x481a90 hands an
    /// indoor resident to. Flight (0) and every other kind leave the stored
    /// follow target unused, whether or not the resident is still selected.
    pub(in crate::intro) fn resident_camera_runs(&self) -> bool {
        !self.strategic
            && self.citizen.following().is_some()
            && self
                .camera_producer
                .as_ref()
                .is_some_and(|producer| matches!(producer.kind(), 9 | 10 | 12))
    }
    pub(super) fn update_citizen_camera(
        &mut self,
        assets: &crate::selection::Assets,
        amount: f32,
        input: openmt2001::camera::primary::Mode12Input,
    ) -> Result<(), String> {
        if !self.resident_camera_runs() {
            return Ok(());
        }
        let Some(active) = self.citizen.following() else {
            return Ok(());
        };
        let producer = self
            .camera_producer
            .as_mut()
            .ok_or("citizen camera retired")?;
        self.camera = producer.follow_citizen(
            &active.snapshot,
            active.first_person,
            assets,
            amount,
            input,
        )?;
        self.reframe_pending = true;
        Ok(())
    }
    pub(super) fn close_citizen(&mut self) -> Result<bool, String> {
        // Cancel a queued selection even before its worker reply arrives. Escape
        // may proceed to Options when there was no active inspection to close.
        let Some(prior) = self.citizen.close() else {
            return Ok(false);
        };
        let producer = self
            .camera_producer
            .as_mut()
            .ok_or("citizen camera retired")?;
        producer.restore_citizen(prior.raw, prior.selection)?;
        prior.controls.put(self);
        self.details_visible = prior.details;
        self.information = None;
        self.title_state = None;
        self.hovered = None;
        self.reframe_pending = true;
        Ok(true)
    }
}

#[cfg(test)]
pub(super) fn snapshot_fixture() -> (openmt2001::resident::AuxiliaryPool, Snapshot) {
    use openmt2001::{camera::primary::ResidentFollow, resident::AuxiliaryPool};
    let pool = AuxiliaryPool::from_slots(vec![[0; 284]; 3], 3).unwrap();
    let source = crate::live_host::camera_bridge::ResidentSource::synthetic(580, &pool);
    let binding = pool.bind(2).unwrap();
    let report = openmt2001::citizen::Report {
        name: [1, 2],
        age: Some(0x462),
        class: Some(0x678),
        activity: 0x491,
        home: None,
        workplace: None,
        home_amount: None,
        cash: Some(45.),
        desires: vec![],
    };
    let snapshot = Snapshot {
        query: Query {
            id: 29,
            kind: 2,
            binding: None,
        },
        source,
        binding: binding.clone(),
        report,
        follow: ResidentFollow {
            position: [10., 0., 20.],
            heading: 0.,
            local_xz: [40., 0.],
            category_xz: [100., 200.],
        },
        indoor_category: None,
    };
    (pool, snapshot)
}

#[cfg(test)]
#[path = "citizen_tests.rs"]
pub(super) mod tests;
