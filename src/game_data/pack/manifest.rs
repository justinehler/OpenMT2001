use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// All identities describe bytes supplied by the user, never source paths.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub sha256: [u8; 32],
    pub length: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: u32,
    pub component: String,
    pub identity: Identity,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Method {
    pub id: u32,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub executable: Identity,
    pub sources: Vec<Source>,
    pub locale: String,
    /// Source IDs in application order, with no repeated patch component.
    pub patches: Vec<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Unknown,
    Structural,
    Known,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detection {
    /// `unknown` is explicit; labels are diagnostics, never rule switches.
    pub version: String,
    pub confidence: Confidence,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Missing {
    pub key: Key,
    pub reason: Availability,
    pub features: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub key: Key,
    pub minor: u16,
    pub kind: u16,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub item: Key,
    pub requires: Vec<Schema>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub catalogue_revision: u32,
    pub extractor_revision: u32,
    pub engine_commit: String,
    pub detected: Detection,
    pub provenance: Provenance,
    pub methods: Vec<Method>,
    pub item_count: u32,
    pub missing: Vec<Missing>,
    pub dependencies: Vec<Dependency>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirements {
    pub catalogue_revision: u32,
    pub extractor_revision: u32,
    pub provenance: Provenance,
    /// Only required schemas; callers may omit optional/unknown items.
    pub items: Vec<Schema>,
}

impl Manifest {
    pub(super) fn validate(&self, entries: &[Entry]) -> Result<()> {
        if self.item_count as usize != entries.len() || entries.len() > MAX_ITEMS {
            return Err(Error::Invalid("manifest item count"));
        }
        if self.catalogue_revision == 0 || self.extractor_revision == 0 {
            return Err(Error::Invalid("zero manifest revision"));
        }
        identity(&self.engine_commit)?;
        identity(&self.detected.version)?;
        identity(&self.provenance.locale)?;
        if self.provenance.sources.len() > MAX_ITEMS
            || self.methods.len() > MAX_ITEMS
            || self.missing.len() > MAX_ITEMS
            || self.dependencies.len() > MAX_ITEMS
            || self.provenance.patches.len() > MAX_ITEMS
        {
            return Err(Error::Invalid("manifest record limit"));
        }
        let mut sources = BTreeSet::new();
        let mut components = BTreeSet::new();
        for source in &self.provenance.sources {
            identity(&source.component)?;
            if !sources.insert(source.id) || !components.insert(&source.component) {
                return Err(Error::Invalid("duplicate source identity"));
            }
        }
        if !self.provenance.sources.iter().any(|source| {
            source.component == "executable" && source.identity == self.provenance.executable
        }) {
            return Err(Error::Invalid(
                "executable identity missing from source set",
            ));
        }
        let mut patches = BTreeSet::new();
        for id in &self.provenance.patches {
            if !sources.contains(id) || !patches.insert(id) {
                return Err(Error::Invalid("invalid patch reference"));
            }
        }
        let mut methods = BTreeSet::new();
        for method in &self.methods {
            identity(&method.name)?;
            if !methods.insert(method.id) {
                return Err(Error::Invalid("duplicate method identity"));
            }
        }
        let by_key: BTreeMap<_, _> = entries.iter().map(|e| (&e.key, e)).collect();
        for e in entries {
            key_valid(&e.key)?;
            if !sources.contains(&e.source_id) || !methods.contains(&e.method_id) {
                return Err(Error::Invalid("unknown source or method"));
            }
        }
        let mut missing = BTreeSet::new();
        for m in &self.missing {
            let e = by_key
                .get(&m.key)
                .ok_or(Error::Invalid("unknown missing item"))?;
            if m.reason.is_present()
                || e.availability != m.reason
                || !missing.insert(&m.key)
                || m.features.is_empty()
                || m.features.len() > MAX_ITEMS
            {
                return Err(Error::Invalid("contradictory missing item"));
            }
            let mut features = BTreeSet::new();
            for feature in &m.features {
                identity(feature)?;
                if !features.insert(feature) {
                    return Err(Error::Invalid("duplicate affected feature"));
                }
            }
        }
        for e in entries {
            if !e.availability.is_present() && !missing.contains(&e.key) {
                return Err(Error::Invalid("unreported missing item"));
            }
        }
        let mut owners = BTreeSet::new();
        let mut edges = 0usize;
        let mut graph: BTreeMap<&Key, Vec<&Key>> = BTreeMap::new();
        for dep in &self.dependencies {
            let item = by_key
                .get(&dep.item)
                .ok_or(Error::Invalid("unknown dependency owner"))?;
            if !owners.insert(&dep.item) {
                return Err(Error::Invalid("duplicate dependency owner"));
            }
            let mut unique = BTreeSet::new();
            for schema in &dep.requires {
                edges = edges
                    .checked_add(1)
                    .ok_or(Error::Invalid("dependency limit"))?;
                if edges > MAX_ITEMS {
                    return Err(Error::Invalid("dependency limit"));
                }
                let target = by_key
                    .get(&schema.key)
                    .ok_or(Error::Invalid("unknown schema dependency"))?;
                if !unique.insert(&schema.key)
                    || target.minor < schema.minor
                    || target.kind != schema.kind
                {
                    return Err(Error::Invalid("invalid schema dependency"));
                }
                if item.availability.is_present() && !target.availability.is_present() {
                    return Err(Error::Invalid("present item has unavailable dependency"));
                }
                graph.entry(&dep.item).or_default().push(&schema.key);
            }
        }
        // Iterative topological validation avoids untrusted recursion depth.
        let mut incoming: BTreeMap<&Key, usize> = entries.iter().map(|e| (&e.key, 0)).collect();
        for targets in graph.values() {
            for key in targets {
                if let Some(n) = incoming.get_mut(key) {
                    *n += 1;
                }
            }
        }
        let mut ready: Vec<_> = incoming
            .iter()
            .filter_map(|(k, n)| (*n == 0).then_some(*k))
            .collect();
        let mut visited = 0;
        while let Some(key) = ready.pop() {
            visited += 1;
            if let Some(targets) = graph.get(key) {
                for target in targets {
                    if let Some(n) = incoming.get_mut(target) {
                        *n -= 1;
                        if *n == 0 {
                            ready.push(*target);
                        }
                    }
                }
            }
        }
        if visited != entries.len() {
            return Err(Error::Invalid("cyclic schema dependencies"));
        }
        Ok(())
    }
}
