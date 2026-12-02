//! Retained main-panel reports sampled by the existing 0x4baa10 callback.
use std::sync::{Arc, Mutex, Weak};

pub struct Activity<Q, T> {
    pub query: Q,
    admitted: bool,
    update: Option<Result<T, String>>,
}

pub type Watch<Q, T> = Weak<Mutex<Activity<Q, T>>>;

/// The presentation owns this allocation across scene snapshots. Replacing
/// the selection retires its weak worker subscription and any queued result.
pub struct Stream<Q, T>(Arc<Mutex<Activity<Q, T>>>);

impl<Q, T> Stream<Q, T> {
    pub fn new(query: Q) -> Self {
        Self(Arc::new(Mutex::new(Activity {
            query,
            admitted: false,
            update: None,
        })))
    }

    pub fn watch(&self) -> Watch<Q, T> {
        Arc::downgrade(&self.0)
    }

    /// Hidden/collapsed panels discard queued samples instead of showing
    /// them on return. The next admitted activity callback supplies new data.
    pub fn frame(&self, admitted: bool) -> Result<Option<Result<T, String>>, String> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| "Primary report activity poisoned")?;
        state.admitted = admitted;
        let update = state.update.take();
        Ok(if admitted { update } else { None })
    }
}

/// Called only from the host's registered activity task. A missing owner
/// retires the watch; media and panel admission never invoke the producer.
pub fn tick<Q, T>(
    watch: &mut Option<Watch<Q, T>>,
    media_blocked: bool,
    sample: impl FnOnce(&Q) -> Result<T, String>,
) -> Result<(), String> {
    let Some(shared) = watch.as_ref().and_then(Weak::upgrade) else {
        *watch = None;
        return Ok(());
    };
    let mut state = shared
        .lock()
        .map_err(|_| "Primary report activity poisoned")?;
    if state.admitted && !media_blocked {
        state.update = Some(sample(&state.query));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub struct OperationsQuery {
    pub building: usize,
    pub bounds: [f32; 4],
}

pub type Operations = crate::session::business_operations::Inspection;
pub type OperationsWatch = Watch<OperationsQuery, Operations>;

#[derive(Clone)]
pub struct ResidentQuery {
    pub id: usize,
    pub kind: u16,
    pub binding: crate::resident::AuxiliaryBinding,
}

impl ResidentQuery {
    pub fn sample(
        &self,
        session: &crate::session::Session<'_>,
    ) -> Result<crate::citizen::Report, String> {
        let world = &session.world;
        let descriptor = world.creation.auxiliary.resolve(&self.binding)?;
        if !matches!(self.kind, 1 | 2)
            || self.id >= world.ledgers.residents.active_count as usize
            || u16::from_le_bytes(descriptor[0x30..0x32].try_into().unwrap()) != self.kind
            || u32::from_le_bytes(descriptor[0x38..0x3c].try_into().unwrap()) as usize != self.id
        {
            return Err("Resident report allocation changed".into());
        }
        crate::citizen::Report::from_world(world, self.id)
    }
}

pub type ResidentWatch = Watch<ResidentQuery, crate::citizen::Report>;
