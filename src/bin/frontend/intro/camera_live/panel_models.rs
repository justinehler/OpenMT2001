//! Concrete supplied-model frame consumer for common panel transition shells.
//! Immutable archive assets are borrowed only while loading; no original bytes
//! are embedded in source. Actual descriptor position/alpha stays in UiGraph.
use super::ui_graph::PanelId;
use openmt2001::mesh::CachedMesh;
use std::collections::BTreeMap;

/// Fixed fresh Primary catalog: each slot labels one distinct successful load.
/// The lower loader allocates fresh mutable model payloads even for A/G. This
/// label is not a native handle or general model identity: shared references,
/// geometry transfer and later lifetimes are outside this initial-factory API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub panel: PanelId,
    pub path: String,
    pub offset: u64,
    pub length: u64,
    pub metadata: [u32; 13],
}
pub struct CpuPart {
    pub indices: Vec<usize>,
}
/// Owns parsed products after the archive borrow ends. Positions are exactly
/// CachedMesh::positions (cached wire coordinates); 43b770 mutates their Z.
/// Serialized definition bytes are retained, not recomputed after UI binding.
pub struct CpuModel {
    pub source: Source,
    pub header: [u8; 164],
    pub definition: [u8; 116],
    pub frames: Vec<Vec<[f32; 3]>>,
    pub parts: Vec<CpuPart>,
    pub records35: Vec<[u8; 35]>,
}
impl CpuModel {
    /// Invoke at an existing successful mesh parse, not from a frame-count
    /// argument or synthetic production provider. No missing-resource fallback.
    pub fn parsed(
        panel: PanelId,
        entry: &openmt2001::archive::ArchiveEntry,
        mesh: &CachedMesh<'_>,
    ) -> Result<Self, String> {
        if mesh.frames == 0 || mesh.frames > u16::MAX as usize {
            return Err("CPU UI model has no native frame domain".into());
        }
        let index_bytes = if mesh.parts.is_empty() {
            0
        } else {
            4 + mesh.parts.iter().map(|p| p.indices.len()).sum::<usize>()
        };
        let wire_length = 164
            + mesh.vertex_bytes.len()
            + mesh.uv_bytes.len()
            + mesh.normal_bytes.len()
            + mesh.opaque_records_35.len()
            + mesh.opaque_records_28.len()
            + mesh.parts.len() * 20
            + index_bytes
            + mesh
                .texture_names
                .iter()
                .map(|n| n.len() + 1)
                .sum::<usize>();
        if entry.length != wire_length as u64
            || entry.offset != u64::from(entry.metadata[1])
            || entry.length != u64::from(entry.metadata[2])
        {
            return Err("CPU UI source entry/parsed mesh range mismatch".into());
        }
        let frames = (0..mesh.frames)
            .map(|f| mesh.positions(f))
            .collect::<Result<Vec<_>, _>>()?;
        if frames.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err("CPU UI binding requires finite supplied XYZ samples".into());
        }
        let parts = mesh
            .parts
            .iter()
            .map(|p| CpuPart {
                indices: p.vertex_indices().collect(),
            })
            .collect();
        let records35 = mesh.opaque_records_35.as_chunks::<35>().0.to_vec();
        Ok(Self {
            source: Source {
                panel,
                path: entry.path.clone(),
                offset: entry.offset,
                length: entry.length,
                metadata: entry.metadata,
            },
            header: *mesh.header,
            definition: mesh.header[48..164].try_into().unwrap(),
            frames,
            parts,
            records35,
        })
    }
    pub fn frame_count(&self) -> u32 {
        self.frames.len() as u32
    }
    /// Native uppercases each ACTUAL record it visits, stopping at first match.
    /// Desired bytes are not uppercased. Preserve duplicate-name first-match,
    /// record ordinal versus part identity, and the unvisited record tails.
    pub fn find(&mut self, desired: Option<&[u8]>) -> Result<u32, String> {
        let Some(desired) = desired.filter(|n| !n.is_empty()) else {
            return Ok(u32::MAX);
        };
        if desired.contains(&0) || !desired.is_ascii() {
            return Err("UI desired region requires bounded ASCII NTBS bytes".into());
        }
        for record in &mut self.records35 {
            let n = record[..33]
                .iter()
                .position(|&b| b == 0)
                .ok_or("UI actual region name lacks terminator")?;
            if !record[..n].is_ascii() {
                return Err("UI region uppercase requires unsupplied locale consumer".into());
            }
            record[..n].make_ascii_uppercase();
            if &record[..n] == desired {
                return Ok(u32::from(record[33]));
            }
        }
        Ok(u32::MAX)
    }
    ///43aca0 -1 is a NO-WRITE result. Empty indexed parts retain the native
    /// extrema; unknown frame/part is an error, never a zero rectangle.
    pub fn region(&self, part: u32, frame: usize) -> Result<Option<[f32; 4]>, String> {
        if part == u32::MAX {
            return Ok(None);
        }
        let positions = self
            .frames
            .get(frame)
            .ok_or("UI region frame outside actual model")?;
        let part = self
            .parts
            .get(part as usize)
            .ok_or("UI region part outside actual model")?;
        let mut lo = [99999f32; 2];
        let mut hi = [-99999f32; 2];
        for &i in &part.indices {
            let p = positions
                .get(i)
                .ok_or("UI region index outside actual model")?;
            for a in 0..2 {
                if p[a] < lo[a] {
                    lo[a] = p[a]
                }
                if p[a] > hi[a] {
                    hi[a] = p[a]
                }
            }
        }
        Ok(Some([lo[0], -hi[1], hi[0], -lo[1]]))
    }
    pub fn parent(&self, frame: usize) -> Result<[f32; 4], String> {
        let positions = self
            .frames
            .get(frame)
            .ok_or("UI parent frame outside actual model")?;
        let mut lo = [99999f32; 2];
        let mut hi = [-99999f32; 2];
        for p in positions {
            for a in 0..2 {
                if p[a] < lo[a] {
                    lo[a] = p[a]
                }
                if p[a] > hi[a] {
                    hi[a] = p[a]
                }
            }
        }
        Ok([lo[0], -hi[1], hi[0], -lo[1]])
    }
}
/// Explicit initialized descriptor FIELD PROJECTION, not a 284-byte fake
/// zero allocation. The native descriptor reset writes these fields; Primary43cc60 selects
/// angleX180/kind11 and model0 reference. Unconsumed carrier bytes stay absent.
/// Model identity/reference is typed; no guessed native registry key exists.
pub struct CpuDescriptor {
    pub slot: PanelId,
    pub reference: Option<PanelId>,
    pub position: [f32; 3],
    #[cfg(test)]
    pub frame: u16,
    pub definition: [u8; 116],
}
impl CpuDescriptor {
    pub fn primary(model: &CpuModel) -> Result<Self, String> {
        if !super::registration::PRIMARY.iter().any(|e| {
            e.id == model.source.panel
                && matches!(e.descriptor, super::registration::Descriptor::Model(_))
        }) {
            return Err(
                "Primary descriptor producer requires actual model registration slot".into(),
            );
        }
        Ok(Self {
            slot: model.source.panel,
            reference: Some(model.source.panel),
            position: [0.; 3],
            #[cfg(test)]
            frame: 0,
            definition: model.definition,
        })
    }
}
/// A single source-owned registry. A reference must resolve to the same actual
/// initial catalog slot and source path. Duplicate insertion never replaces owners.
/// Definition equality below is a bounded construction invariant, not native identity.
pub struct CpuResources {
    pub(super) models: BTreeMap<PanelId, CpuModel>,
    pub(super) descriptors: BTreeMap<PanelId, CpuDescriptor>,
}
impl CpuResources {
    pub fn new() -> Self {
        Self {
            models: BTreeMap::new(),
            descriptors: BTreeMap::new(),
        }
    }
    pub fn insert_primary(
        &mut self,
        models: &openmt2001::game_data::interface::PanelModels,
        model: CpuModel,
    ) -> Result<(), String> {
        let id = model.source.panel;
        let entry = super::registration::PRIMARY
            .iter()
            .find(|e| e.id == id)
            .ok_or("No actual Primary model slot")?;
        let super::registration::Descriptor::Model(ordinal) = entry.descriptor else {
            return Err("Generated descriptor is not an archive model".into());
        };
        let actual =
            super::registration::asset(models, super::navigation::Group::Primary, ordinal)?;
        let normalize = |s: &str| s.replace('\\', "/").to_ascii_lowercase();
        if normalize(&actual) != normalize(&model.source.path) {
            return Err("CPU model source path differs from actual descriptor asset".into());
        }
        if self.models.contains_key(&id) || self.descriptors.contains_key(&id) {
            return Err("CPU UI descriptor/model alias already owned".into());
        }
        let descriptor = CpuDescriptor::primary(&model)?;
        self.models.insert(id, model);
        self.descriptors.insert(id, descriptor);
        Ok(())
    }
    pub fn descriptor(&self, id: PanelId) -> Result<&CpuDescriptor, String> {
        self.descriptors
            .get(&id)
            .ok_or_else(|| "CPU UI descriptor missing".into())
    }
    pub fn model(&self, id: PanelId) -> Result<&CpuModel, String> {
        self.models
            .get(&id)
            .ok_or_else(|| "CPU UI model missing".into())
    }
    pub(super) fn resolve(&self, id: PanelId) -> Result<Option<PanelId>, String> {
        let d = self.descriptor(id)?;
        if d.slot != id {
            return Err("CPU descriptor slot alias mismatch".into());
        }
        let Some(key) = d.reference else {
            return Ok(None);
        };
        if key != id {
            return Err("CPU descriptor/model reference alias mismatch".into());
        }
        let model = self.model(key)?;
        if model.source.panel != key || model.definition != d.definition {
            return Err("CPU descriptor/model definition identity mismatch".into());
        }
        Ok(Some(key))
    }
}
