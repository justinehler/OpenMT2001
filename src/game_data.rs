//! Retained, named game inputs. Source locations belong to extractors, never
//! to a game-facing key or payload. Stores may be shared across city workers.
//!
//! ```compile_fail
//! # fn consumer(data: &openmt2001::game_data::GameDataStore) {
//! data.at(0x123456, 4);
//! # }
//! ```
pub mod credits;
pub mod economy;
pub mod interface;
pub mod player;

use crate::executable::notice::{Report, State};
pub mod players;
pub mod transport;
use std::{
    any::{Any, TypeId},
    collections::BTreeMap,
    marker::PhantomData,
};

pub mod pack;
pub mod process;
pub mod residents;

pub const CATALOGUE_REVISION: u16 = 4;
pub mod scripts;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

/// Engine-authored catalogue identity. A major change defines a new schema.
/// Names are static catalogue declarations; a future pack reader must match
/// directory names against this catalogue before accepting a payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ItemId {
    pub namespace: &'static str,
    pub name: &'static str,
    pub major: u16,
}
impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}@{}", self.namespace, self.name, self.major)
    }
}

/// Implement only for coherent owned products, with checked semantic row IDs
/// and roles rather than native pointers or instruction/section byte windows.
pub trait GameItem: Any + Send + Sync {}

pub struct ItemKey<T: GameItem> {
    id: ItemId,
    marker: PhantomData<fn() -> T>,
}
impl<T: GameItem> Copy for ItemKey<T> {}
impl<T: GameItem> Clone for ItemKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: GameItem> ItemKey<T> {
    pub const fn new(namespace: &'static str, name: &'static str, major: u16) -> Self {
        Self {
            id: ItemId {
                namespace,
                name,
                major,
            },
            marker: PhantomData,
        }
    }
    pub const fn id(self) -> ItemId {
        self.id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Absence {
    Missing,
    Ambiguous,
    Malformed,
    DependencyMissing,
    UnsupportedSchema,
    Uncatalogued,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Resolved,
    Derived,
    Unavailable(Absence),
}
/// Index in the extraction input catalogue, not a filename or native address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceId(pub u32);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub schema_minor: u16,
    pub availability: Availability,
    pub source: SourceId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Requirement {
    Optional(&'static str),
    RequiredFor {
        city: &'static str,
        feature: &'static str,
    },
}
impl Requirement {
    fn feature(&self) -> &'static str {
        match self {
            Self::Optional(feature) | Self::RequiredFor { feature, .. } => feature,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable {
    pub item: ItemId,
    pub reason: Absence,
    pub affected: Vec<&'static str>,
    /// Set only for migration defects, not missing user inputs.
    pub call_site: Option<String>,
}
impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Game data {}: {:?}", self.item, self.reason)?;
        if let Some(site) = &self.call_site {
            write!(f, " at {site}")?;
        }
        Ok(())
    }
}
impl std::error::Error for Unavailable {}

struct Entry {
    type_id: TypeId,
    value: Option<Box<dyn Any + Send + Sync>>,
    info: ItemInfo,
    dependencies: Vec<ItemId>,
    requirements: Vec<Requirement>,
    affected: Vec<&'static str>,
    supplied: bool,
}
/// One immutable store per supplied input/catalogue revision. Capabilities are
/// The shared capability report lets optional loose resources and named inputs reach the
/// same presentation/JSON owner. Repeated get() calls never emit notices.
pub struct GameDataStore {
    entries: BTreeMap<ItemId, Entry>,
    capabilities: Report,
}
impl GameDataStore {
    #[track_caller]
    pub fn get<T: GameItem>(&self, key: ItemKey<T>) -> Result<&T, Unavailable> {
        let caller = std::panic::Location::caller();
        let failure = |reason, entry: Option<&Entry>| Unavailable {
            item: key.id,
            reason,
            affected: entry.map(|e| e.affected.clone()).unwrap_or_default(),
            call_site: matches!(reason, Absence::Uncatalogued | Absence::UnsupportedSchema)
                .then(|| caller.to_string()),
        };
        let entry = self.entries.get(&key.id).ok_or_else(|| {
            let other_major = self
                .entries
                .keys()
                .any(|id| id.namespace == key.id.namespace && id.name == key.id.name);
            failure(
                if other_major {
                    Absence::UnsupportedSchema
                } else {
                    Absence::Uncatalogued
                },
                None,
            )
        })?;
        if entry.type_id != TypeId::of::<T>() {
            return Err(failure(Absence::UnsupportedSchema, Some(entry)));
        }
        if let Availability::Unavailable(reason) = entry.info.availability {
            return Err(failure(reason, Some(entry)));
        }
        entry
            .value
            .as_ref()
            .and_then(|v| v.downcast_ref::<T>())
            .ok_or_else(|| failure(Absence::Malformed, Some(entry)))
    }
    pub fn info(&self, id: &ItemId) -> Option<&ItemInfo> {
        self.entries.get(id).map(|e| &e.info)
    }
    pub fn capabilities(&self) -> &Report {
        &self.capabilities
    }
    /// Evaluate only the selected consumer's essential dependencies. Extraction
    /// itself always permits a partial store and an available menu.
    pub fn require_city(&self, city: &str) -> Result<(), Vec<Unavailable>> {
        let failures: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(item, entry)| {
                let Availability::Unavailable(reason) = entry.info.availability else {
                    return None;
                };
                let affected: Vec<_> = entry
                    .requirements
                    .iter()
                    .filter_map(|r| match r {
                        Requirement::RequiredFor {
                            city: required,
                            feature,
                        } if *required == city => Some(*feature),
                        _ => None,
                    })
                    .collect();
                (!affected.is_empty()).then_some(Unavailable {
                    item: *item,
                    reason,
                    affected,
                    call_site: None,
                })
            })
            .collect();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures)
        }
    }
}

/// Both source extractors and the later pack reader build this same contract.
/// A declaration fixes the Rust type before accepting either payload or absence.
pub struct StoreBuilder {
    store: GameDataStore,
}
impl StoreBuilder {
    pub fn new(capabilities: Report) -> Self {
        Self {
            store: GameDataStore {
                entries: BTreeMap::new(),
                capabilities,
            },
        }
    }
    pub fn declare<T: GameItem>(
        &mut self,
        key: ItemKey<T>,
        source: SourceId,
        schema_minor: u16,
        requirements: Vec<Requirement>,
        dependencies: Vec<ItemId>,
    ) -> Result<(), String> {
        fn valid(name: &str) -> bool {
            name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                && !name.starts_with("0x")
        }
        if key.id.major == 0 || !valid(key.id.namespace) || !valid(key.id.name) {
            return Err(format!("Invalid game-data identity {}", key.id));
        }
        if self.store.entries.contains_key(&key.id) {
            return Err(format!("Duplicate game-data declaration {}", key.id));
        }
        self.store.entries.insert(
            key.id,
            Entry {
                type_id: TypeId::of::<T>(),
                value: None,
                info: ItemInfo {
                    source,
                    schema_minor,
                    availability: Availability::Unavailable(Absence::Missing),
                },
                dependencies,
                requirements,
                affected: Vec::new(),
                supplied: false,
            },
        );
        Ok(())
    }
    pub fn insert<T: GameItem>(
        &mut self,
        key: ItemKey<T>,
        value: T,
        derived: bool,
    ) -> Result<(), String> {
        let entry = self.entry(key)?;
        if entry.supplied {
            return Err(format!("Duplicate game-data payload {}", key.id));
        }
        entry.supplied = true;
        entry.value = Some(Box::new(value));
        entry.info.availability = if derived {
            Availability::Derived
        } else {
            Availability::Resolved
        };
        Ok(())
    }
    pub fn unavailable<T: GameItem>(
        &mut self,
        key: ItemKey<T>,
        reason: Absence,
    ) -> Result<(), String> {
        let entry = self.entry(key)?;
        if entry.supplied {
            return Err(format!("Game-data payload already supplied {}", key.id));
        }
        entry.supplied = true;
        entry.info.availability = Availability::Unavailable(reason);
        Ok(())
    }
    fn entry<T: GameItem>(&mut self, key: ItemKey<T>) -> Result<&mut Entry, String> {
        let entry = self
            .store
            .entries
            .get_mut(&key.id)
            .ok_or_else(|| format!("Undeclared game data {}", key.id))?;
        if entry.type_id != TypeId::of::<T>() {
            return Err(format!("Game-data type mismatch {}", key.id));
        }
        Ok(entry)
    }
    pub fn finish(mut self) -> Result<GameDataStore, String> {
        fn visit(
            id: ItemId,
            entries: &BTreeMap<ItemId, Entry>,
            marks: &mut BTreeMap<ItemId, bool>,
            order: &mut Vec<ItemId>,
        ) -> Result<(), String> {
            if let Some(done) = marks.get(&id) {
                return if *done {
                    Ok(())
                } else {
                    Err(format!("Game-data dependency cycle at {id}"))
                };
            }
            let entry = entries
                .get(&id)
                .ok_or_else(|| format!("Undeclared game-data dependency {id}"))?;
            marks.insert(id, false);
            for dependency in &entry.dependencies {
                visit(*dependency, entries, marks, order)?;
            }
            marks.insert(id, true);
            order.push(id);
            Ok(())
        }
        let mut order = Vec::new();
        let mut marks = BTreeMap::new();
        for id in self.store.entries.keys() {
            visit(*id, &self.store.entries, &mut marks, &mut order)?;
        }
        for id in order {
            let entry = &self.store.entries[&id];
            if entry.dependencies.iter().any(|d| {
                matches!(
                    self.store.entries[d].info.availability,
                    Availability::Unavailable(_)
                )
            }) {
                let entry = self
                    .store
                    .entries
                    .get_mut(&id)
                    .ok_or("game-data catalogue changed")?;
                // Retain a root extraction failure when it already explains this item.
                if !matches!(entry.info.availability, Availability::Unavailable(_)) {
                    entry.info.availability = Availability::Unavailable(Absence::DependencyMissing);
                    entry.value = None;
                }
            }
        }
        // A shared dependency names every downstream consumer affected by it.
        let consumers: Vec<_> = self
            .store
            .entries
            .iter()
            .map(|(id, entry)| {
                (
                    *id,
                    entry
                        .requirements
                        .iter()
                        .map(Requirement::feature)
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        for (id, features) in consumers {
            let mut pending = vec![id];
            let mut visited = std::collections::BTreeSet::new();
            while let Some(id) = pending.pop() {
                if !visited.insert(id) {
                    continue;
                }
                let entry = self
                    .store
                    .entries
                    .get_mut(&id)
                    .ok_or("game-data catalogue changed")?;
                for feature in &features {
                    if !entry.affected.contains(feature) {
                        entry.affected.push(feature);
                    }
                }
                pending.extend_from_slice(&entry.dependencies);
            }
        }
        // Aggregate all item names/reasons for a feature before recording into
        // the once-per-feature report. No payload or native location is reported.
        let mut features: BTreeMap<&str, (Vec<String>, State)> = BTreeMap::new();
        for (id, entry) in &self.store.entries {
            for requirement in &entry.requirements {
                let row = features
                    .entry(requirement.feature())
                    .or_insert_with(|| (Vec::new(), State::Resolved));
                row.0.push(format!("{id}: {:?}", entry.info.availability));
                if let Availability::Unavailable(reason) = entry.info.availability {
                    // The engine words these itself: report them, but do not
                    // raise a player notice.
                    if crate::engine_wording::covers(*id) {
                        continue;
                    }
                    row.1 = match reason {
                        Absence::Ambiguous => State::Ambiguous,
                        Absence::Malformed | Absence::UnsupportedSchema | Absence::Uncatalogued => {
                            State::Malformed
                        }
                        _ => State::Missing,
                    };
                } else if matches!(row.1, State::Resolved | State::Derived)
                    && entry.info.availability == Availability::Derived
                {
                    row.1 = State::Derived;
                }
            }
        }
        for (feature, (missing, state)) in features {
            self.store.capabilities.record(
                feature,
                &missing.join(", "),
                state,
                if matches!(state, State::Resolved | State::Derived) {
                    ""
                } else {
                    "Check your game files or supply a patch."
                },
            );
        }
        Ok(self.store)
    }
}

/// 477db0's loan gate. The scalar is source data; rules always remain 1.4's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OfferRetry {
    pub loan_cash_cutoff: f32,
}
impl GameItem for OfferRetry {}
pub const OFFER_RETRY: ItemKey<OfferRetry> = ItemKey::new("ai", "offer_retry", 1);

/// Full and alternate labels, in the owning catalogue's semantic row order.
/// Only canonical keys survive extraction; native bank rows stay source-side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogLabels {
    pub rows: Vec<[crate::executable::text::TextKey; 2]>,
}
impl GameItem for CatalogLabels {}
pub const BUSINESS_LABELS: ItemKey<CatalogLabels> = ItemKey::new("economy", "business_labels", 1);
pub const COMMODITY_LABELS: ItemKey<CatalogLabels> =
    ItemKey::new("resident", "commodity_labels", 1);

#[cfg(test)]
mod tests;

pub mod ai;
pub mod ai_behaviour;
pub mod audio;
pub mod cards;
pub mod panels;

pub mod front_end;
pub mod notices;
pub mod presentation;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod world;
