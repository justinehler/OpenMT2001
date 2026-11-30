//! Original004bebf0 vehicle registration and004dfa40 model binding.
use super::{ModelExtent, float, put, runtime::VehicleModels, word};
use crate::{archive::ArchiveIndex, mesh::CachedMesh, pe::PeImage};

pub struct Models<'a> {
    paths: Vec<String>,
    meshes: Vec<Option<CachedMesh<'a>>>,
    definitions: Vec<Option<[u8; 116]>>,
}
impl<'a> Models<'a> {
    pub fn from_original(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &'a [u8],
    ) -> Result<Self, String> {
        let mut paths = Vec::with_capacity(174);
        let mut meshes = Vec::with_capacity(174);
        let mut definitions = Vec::with_capacity(87);
        let references =
            crate::executable::model_references::RoadModelReferences::extract(image.raw())?;
        for pair in references.vehicles {
            for (lod, path) in pair.into_iter().enumerate() {
                let mesh = if let Some(entry) = index.find(&path) {
                    let start =
                        usize::try_from(entry.offset).map_err(|_| "vehicle offset overflow")?;
                    let length =
                        usize::try_from(entry.length).map_err(|_| "vehicle length overflow")?;
                    let end = start.checked_add(length).ok_or("vehicle range overflow")?;
                    Some(CachedMesh::parse(
                        archive.get(start..end).ok_or("vehicle outside archive")?,
                    )?)
                } else {
                    None
                };
                if lod == 0 {
                    definitions.push(
                        mesh.as_ref()
                            .map(CachedMesh::model_definition)
                            .transpose()?,
                    );
                }
                paths.push(path.to_owned());
                meshes.push(mesh);
            }
        }
        Ok(Self {
            paths,
            meshes,
            definitions,
        })
    }
    pub fn path(&self, slot: usize, lod: bool) -> Option<&str> {
        self.paths
            .get(slot.checked_mul(2)?.checked_add(usize::from(lod))?)
            .map(String::as_str)
    }
    pub fn source(&self, slot: usize, lod: bool) -> Option<&CachedMesh<'a>> {
        let mesh = self
            .meshes
            .get(slot.checked_mul(2)?.checked_add(usize::from(lod))?)?
            .as_ref();
        if lod && mesh.is_none() && self.definition(slot).is_some() {
            crate::content_notice::once(
                crate::content_notice::Feature::RoadModels,
                "transport.road_model_references: optional vehicle LOD unavailable; check source assets.",
            );
        }
        mesh
    }
    pub fn definition(&self, slot: usize) -> Option<&[u8; 116]> {
        self.definitions.get(slot)?.as_ref()
    }
    fn slot(reference: u32) -> Result<usize, String> {
        let offset = reference
            .checked_sub(0x689080)
            .ok_or("vehicle model reference below table")?;
        if offset % 16 != 0 || offset / 16 >= 87 {
            return Err("vehicle model reference outside table".into());
        }
        Ok((offset / 16) as usize)
    }
}
impl VehicleModels for Models<'_> {
    fn bind(&mut self, reference: u32, auxiliary: &mut [u8; 284]) -> Result<(), String> {
        let slot = Self::slot(reference)?;
        let definition = self.definition(slot).ok_or_else(|| {
            format!(
                "missing vehicle model {}",
                self.path(slot, false).unwrap_or("unknown")
            )
        })?;
        put(auxiliary, 0, reference);
        auxiliary[0x44..0xb8].copy_from_slice(definition);
        Ok(())
    }
    fn extent(&self, auxiliary: &[u8; 284]) -> Result<ModelExtent, String> {
        let slot = Self::slot(word(auxiliary, 0))?;
        let definition = self.definition(slot).ok_or("vehicle model has no bounds")?;
        Ok(ModelExtent {
            low: float(definition, 8),
            high: float(definition, 92),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires original vehicle assets"]
    fn shipped_road_meshes_skip_origin_depth_gate() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("EXE");
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&read("ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let models = Models::from_original(&image, &index, &archive).unwrap();
        let mut count = 0;
        for slot in 0..87 {
            for lod in [false, true] {
                if let Some(mesh) = models.source(slot, lod) {
                    assert_eq!(mesh.flags, 0x1001, "slot {slot}, lod {lod}");
                    assert_eq!(mesh.flags & 8, 0);
                    count += 1;
                }
            }
        }
        assert_eq!(count, 126);
    }

    #[test]
    #[ignore = "requires original vehicle assets"]
    fn loads_road_admission_models() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            ArchiveIndex::parse(&read("OPENMT2001_ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let mut models = Models::from_original(&image, &index, &archive).unwrap();
        let data = read("OPENMT2001_NATIVE_VEHICLE_MODELS");
        assert_eq!(&data[..8], b"MTVMODL1");
        let mut at = 20;
        for _ in 0..word(&data, 16) {
            let slot = word(&data, at + 4) as usize;
            let lod = word(&data, at + 8) != 0;
            assert_eq!(word(&data, at + 12), 0x689080 + slot as u32 * 16);
            let length = word(&data, at + 32) as usize;
            let path_length = word(&data, at + 36) as usize;
            at += 40;
            assert_eq!(
                models.path(slot, lod).unwrap().as_bytes(),
                &data[at..at + path_length]
            );
            at += path_length;
            if length != 0 {
                let definition = models
                    .source(slot, lod)
                    .unwrap()
                    .model_definition()
                    .unwrap();
                assert_eq!(
                    &definition[..],
                    &data[at..at + length],
                    "slot{slot} lod{lod}"
                );
            } else {
                assert!(models.source(slot, lod).is_none());
            }
            at += length;
        }
        assert_eq!(at, data.len());
        for era in 0..3 {
            for kind in [0, 3].into_iter().chain(5..24) {
                let slot = era * 29 + kind;
                let mut auxiliary = [0; 284];
                models
                    .bind(0x689080 + slot as u32 * 16, &mut auxiliary)
                    .unwrap();
                let extent = models.extent(&auxiliary).unwrap();
                assert!(extent.high > extent.low);
                assert!(models.source(slot, false).is_some());
            }
        }
    }
}
