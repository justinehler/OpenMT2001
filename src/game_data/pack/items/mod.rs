//! V1 item schemas. Catalogue requirements are trusted engine declarations;
//! packs contain values and ID references, never code, paths or Rust layouts.
use super::*;
use crate::executable::notice::Report;
use crate::game_data::{
    self as data, Absence, GameDataStore, GameItem, ItemId, ItemKey, Requirement, SourceId,
    StoreBuilder,
};
use std::any::TypeId;
use std::collections::BTreeSet;
mod economy;
mod presentation;
mod scalars;
#[cfg(test)]
mod tests;

/// Each schema must explicitly encode fields in declaration order. A minor
/// change requires a decoder change; V1 never guesses at trailing fields.
trait Value: GameItem + Sized {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()>;
    fn decode(input: &mut Input<'_>) -> Result<Self>;
    fn validate(&self, _id: ItemId) -> Result<()> {
        Ok(())
    }
}
type LoadItem = fn(&mut StoreBuilder, &Entry, Option<&[u8]>, &SchemaCodec) -> Result<()>;

struct SchemaCodec {
    id: ItemId,
    type_id: TypeId,
    feature: &'static str,
    dependencies: &'static [ItemId],
    encode: fn(&data::Entry, ItemId) -> Result<Vec<u8>>,
    load: LoadItem,
}
fn schema<T: Value>(key: ItemKey<T>, feature: &'static str) -> SchemaCodec {
    SchemaCodec {
        id: key.id(),
        type_id: TypeId::of::<T>(),
        feature,
        dependencies: &[],
        encode: |entry, id| {
            if entry.type_id != TypeId::of::<T>() {
                return Err(Error::Invalid("catalogue type mismatch"));
            }
            let value = entry
                .value
                .as_ref()
                .and_then(|v| v.downcast_ref::<T>())
                .ok_or(Error::Invalid("missing typed payload"))?;
            value.validate(id)?;
            let mut out = Vec::new();
            value.encode(&mut out)?;
            if out.len() as u64 > MAX_ITEM {
                return Err(Error::Invalid("item size limit"));
            }
            Ok(out)
        },
        load: |builder, entry, payload, codec| {
            let key = ItemKey::<T>::new(codec.id.namespace, codec.id.name, codec.id.major);
            builder
                .declare(
                    key,
                    SourceId(entry.source_id),
                    entry.minor,
                    vec![Requirement::Optional(codec.feature)],
                    codec.dependencies.to_vec(),
                )
                .map_err(|_| Error::Invalid("item declaration"))?;
            if let Some(payload) = payload {
                let mut input = Input(payload);
                let value = T::decode(&mut input)?;
                value.validate(codec.id)?;
                if !input.0.is_empty() {
                    return Err(Error::Invalid("trailing item bytes"));
                }
                builder.insert(key, value, entry.availability == Availability::Derived)
            } else {
                builder.unavailable(key, absence(entry.availability)?)
            }
            .map_err(|_| Error::Invalid("typed item insertion"))
        },
    }
}
fn catalogue() -> Vec<SchemaCodec> {
    use data::{economy::*, presentation::*, transport::*};
    vec![
        schema(data::OFFER_RETRY, "AI offer retry"),
        schema(data::BUSINESS_LABELS, "Business labels"),
        schema(data::COMMODITY_LABELS, "Commodity labels"),
        schema(ROAD_SIGNALS, "Road traffic"),
        schema(ROAD_GEOMETRY, "Road traffic"),
        schema(ROAD_MOTION, "Road traffic"),
        schema(ROAD_CONSTRUCTION, "Road traffic"),
        schema(ROAD_PROJECTION, "Road traffic"),
        schema(TRAIN_MOTION, "Train motion"),
        schema(AMBIENT_DEFAULTS, "Ambient transport"),
        schema(TREES, "Trees"),
        schema(PULSE_LIGHTS, "Pulse lights"),
        schema(LIGHT_HALOS, "Road light halos"),
        schema(MATERIALS, "Building materials"),
        schema(STARS, "Stars"),
        schema(APPEARANCE_MATERIALS, "Appearance materials"),
        schema(CONSTRUCTION_PARAMETERS, "building construction and rent"),
        schema(BUILDING_DEFAULTS, "building defaults"),
        schema(PLACEMENT_PARAMETERS, "building placement"),
        schema(BUSINESS_INITIALIZATION, "business initialization"),
        schema(BUSINESS_CONVERSION, "business script conversion"),
        schema(BUSINESS_DEFINITIONS, "business definitions"),
        schema(CONSTRUCTION_ALLOWANCE, "construction allowance"),
        schema(DEMOLITION_PARAMETERS, "demolition dust"),
    ]
}
impl From<ItemId> for Key {
    fn from(id: ItemId) -> Self {
        Self {
            namespace: id.namespace.into(),
            name: id.name.into(),
            major: id.major,
        }
    }
}
fn availability(value: data::Availability) -> Result<Availability> {
    Ok(match value {
        data::Availability::Resolved => Availability::Resolved,
        data::Availability::Derived => Availability::Derived,
        data::Availability::Unavailable(reason) => match reason {
            Absence::Missing => Availability::Missing,
            Absence::Ambiguous => Availability::Ambiguous,
            Absence::Malformed => Availability::Malformed,
            Absence::DependencyMissing => Availability::DependencyMissing,
            Absence::UnsupportedSchema => Availability::UnsupportedSchema,
            Absence::Uncatalogued => return Err(Error::Invalid("uncatalogued item")),
        },
    })
}
fn absence(value: Availability) -> Result<Absence> {
    Ok(match value {
        Availability::Missing => Absence::Missing,
        Availability::Ambiguous => Absence::Ambiguous,
        Availability::Malformed => Absence::Malformed,
        Availability::DependencyMissing => Absence::DependencyMissing,
        Availability::UnsupportedSchema => Absence::UnsupportedSchema,
        _ => return Err(Error::Invalid("present item has no absence")),
    })
}
impl Pack {
    /// Build an inert pack from a populated store. The caller supplies source
    /// identities and extraction method metadata; no executable is opened here.
    /// Counts, absences and schema references are generated from the store.
    pub fn from_store(
        store: &GameDataStore,
        mut manifest: Manifest,
        method_id: u32,
    ) -> Result<Self> {
        let codecs = catalogue();
        manifest.catalogue_revision = data::CATALOGUE_REVISION.into();
        manifest.item_count =
            u32::try_from(store.entries.len()).map_err(|_| Error::Invalid("item count"))?;
        manifest.missing.clear();
        manifest.dependencies.clear();
        let mut items = Vec::new();
        for (id, entry) in &store.entries {
            let codec = codecs
                .iter()
                .find(|c| c.id == *id)
                .ok_or(Error::Invalid("item has no encoding"))?;
            if entry.type_id != codec.type_id
                || entry.info.schema_minor != 0
                || entry.requirements != vec![Requirement::Optional(codec.feature)]
                || entry.dependencies != codec.dependencies
            {
                return Err(Error::Invalid(
                    "catalogue declaration differs from encoding",
                ));
            }
            let status = availability(entry.info.availability)?;
            if !status.is_present() {
                manifest.missing.push(Missing {
                    key: (*id).into(),
                    reason: status,
                    features: entry
                        .affected
                        .iter()
                        .map(|v| feature_id(v).map(str::to_owned))
                        .collect::<Result<_>>()?,
                });
            }
            if !entry.dependencies.is_empty() {
                manifest.dependencies.push(Dependency {
                    item: (*id).into(),
                    requires: entry
                        .dependencies
                        .iter()
                        .map(|id| Schema {
                            key: (*id).into(),
                            minor: 0,
                            kind: 1,
                        })
                        .collect(),
                });
            }
            items.push(Item {
                key: (*id).into(),
                minor: 0,
                kind: 1,
                codec: CODEC_NONE,
                availability: status,
                source_id: entry.info.source.0,
                method_id,
                payload: if status.is_present() {
                    (codec.encode)(entry, codec.id)?
                } else {
                    vec![]
                },
            });
        }
        let pack = Self::decode(Self::encode(&manifest, &items)?)?;
        pack.to_store(Report::default())?;
        Ok(pack)
    }
    /// Decode every supported item, validate references, and expose the existing
    /// immutable store interface. Unknown optional schemas remain skippable only
    /// after the container has checked all extents and integrity.
    pub fn to_store(&self, report: Report) -> Result<GameDataStore> {
        self.load_store(report, &catalogue())
    }
    /// Open only the pack file; runtime sources may be entirely offline.
    pub fn open_store(path: &Path, report: Report) -> Result<GameDataStore> {
        Self::open(path)?.to_store(report)
    }
    fn load_store(&self, report: Report, codecs: &[SchemaCodec]) -> Result<GameDataStore> {
        if self.manifest.catalogue_revision != data::CATALOGUE_REVISION as u32 {
            return Err(Error::Rebuild("catalogue revision changed"));
        }
        let mut builder = StoreBuilder::new(Report::default());
        for entry in self.entries() {
            let Some(codec) = codecs.iter().find(|c| Key::from(c.id) == entry.key) else {
                if codecs
                    .iter()
                    .any(|c| c.id.namespace == entry.key.namespace && c.id.name == entry.key.name)
                {
                    return Err(Error::Rebuild("known item major changed"));
                }
                continue;
            };
            if entry.minor != 0 || entry.kind != 1 {
                return Err(Error::Rebuild("item schema changed"));
            }
            let required: BTreeSet<_> =
                codec.dependencies.iter().map(|id| Key::from(*id)).collect();
            let actual: BTreeSet<_> = self
                .manifest
                .dependencies
                .iter()
                .filter(|d| d.item == entry.key)
                .flat_map(|d| d.requires.iter().map(|s| s.key.clone()))
                .collect();
            if actual != required {
                return Err(Error::Invalid("catalogue dependencies differ"));
            }
            let payload = if entry.availability.is_present() {
                self.payload(&entry.key)?
            } else {
                None
            };
            (codec.load)(&mut builder, entry, payload, codec)?;
        }
        let mut store = builder
            .finish()
            .map_err(|_| Error::Invalid("catalogue references"))?;
        for (id, entry) in &store.entries {
            if let data::Availability::Unavailable(reason) = entry.info.availability {
                let missing = self
                    .manifest
                    .missing
                    .iter()
                    .find(|m| m.key == Key::from(*id))
                    .ok_or(Error::Invalid("missing feature report"))?;
                let expected: BTreeSet<_> = entry
                    .affected
                    .iter()
                    .map(|v| feature_id(v))
                    .collect::<Result<_>>()?;
                if availability(data::Availability::Unavailable(reason))? != missing.reason
                    || expected != missing.features.iter().map(String::as_str).collect()
                {
                    return Err(Error::Invalid("affected features differ from catalogue"));
                }
            }
        }
        // Publish capabilities only after every schema and reference is valid.
        for row in store.capabilities.snapshot() {
            report.record(&row.feature, &row.dependency, row.state, &row.remedy);
        }
        store.capabilities = report;
        Ok(store)
    }
}

impl BuildLock {
    /// Reopen and validate typed schemas and references before publication, in
    /// addition to the container's atomic generation and private-file checks.
    pub fn write_store_generation(
        &self,
        generation: &str,
        store: &GameDataStore,
        manifest: Manifest,
        method_id: u32,
    ) -> Result<std::path::PathBuf> {
        let pack = Pack::from_store(store, manifest, method_id)?;
        let items = pack
            .entries()
            .iter()
            .map(|entry| {
                Ok(Item {
                    key: entry.key.clone(),
                    minor: entry.minor,
                    kind: entry.kind,
                    codec: entry.codec,
                    availability: entry.availability,
                    source_id: entry.source_id,
                    method_id: entry.method_id,
                    payload: if entry.availability.is_present() {
                        pack.payload(&entry.key)?
                            .ok_or(Error::Invalid("missing payload"))?
                            .to_vec()
                    } else {
                        Vec::new()
                    },
                })
            })
            .collect::<Result<Vec<_>>>()?;
        self.write_with(generation, pack.manifest(), &items, |stage, path| {
            if stage == super::generation::Stage::Validated {
                Pack::open_store(path, Report::default()).map_err(io::Error::other)?;
            }
            Ok(())
        })
    }
}

fn feature_id(feature: &str) -> Result<&'static str> {
    match feature {
        "AI offer retry" => Ok("ai_offer_retry"),
        "Road traffic" => Ok("road_traffic"),
        "Business labels" => Ok("business_labels"),
        "Commodity labels" => Ok("commodity_labels"),
        "Train motion" => Ok("train_motion"),
        "Ambient transport" => Ok("ambient_transport"),
        "Trees" => Ok("trees"),
        "Pulse lights" => Ok("pulse_lights"),
        "Road light halos" => Ok("road_light_halos"),
        "Building materials" => Ok("building_materials"),
        "Stars" => Ok("stars"),
        "Appearance materials" => Ok("appearance_materials"),
        "building construction and rent" => Ok("building_construction_and_rent"),
        "building defaults" => Ok("building_defaults"),
        "building placement" => Ok("building_placement"),
        "business initialization" => Ok("business_initialization"),
        "business script conversion" => Ok("business_script_conversion"),
        "business definitions" => Ok("business_definitions"),
        "construction allowance" => Ok("construction_allowance"),
        "demolition dust" => Ok("demolition_dust"),
        _ => Err(Error::Invalid("uncatalogued affected feature")),
    }
}

/// Every fixed table count is validated before reading rows. No V1 family
/// currently contains text; text families must add an explicit encoding tag.
struct Input<'a>(&'a [u8]);
impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let bytes = self.0.get(..n).ok_or(Error::Invalid("truncated item"))?;
        self.0 = &self.0[n..];
        Ok(bytes)
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.take(2)?
                .try_into()
                .map_err(|_| Error::Invalid("u16"))?,
        ))
    }
    fn f64(&mut self) -> Result<f64> {
        let value = f64::from_bits(u64::from_le_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| Error::Invalid("u64"))?,
        ));
        if !value.is_finite() {
            return Err(Error::Invalid("nonfinite f64"));
        }
        Ok(value)
    }
    fn boolean(&mut self) -> Result<bool> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Invalid("noncanonical boolean")),
        }
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| Error::Invalid("u32"))?,
        ))
    }
    fn f32(&mut self) -> Result<f32> {
        let value = f32::from_bits(self.u32()?);
        if !value.is_finite() {
            return Err(Error::Invalid("nonfinite scalar"));
        }
        Ok(value)
    }
    fn rows(&mut self, expected: u32) -> Result<()> {
        if self.u32()? != expected {
            return Err(Error::Invalid("table row count"));
        }
        Ok(())
    }
}
fn float(out: &mut Vec<u8>, v: f32) -> Result<()> {
    if !v.is_finite() {
        return Err(Error::Invalid("nonfinite scalar"));
    }
    out.extend(v.to_bits().to_le_bytes());
    Ok(())
}
