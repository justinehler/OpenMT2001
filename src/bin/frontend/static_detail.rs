//! Original v1.4 flag-zero 485200 rooftop and landscape details.
//!
//! 4846f0 copies a preloaded TM registration into each matching descriptor
//! row and clears its active flag. 485520 skips those rows, but the ordinary
//! 4b81cd renderer walk still submits their +0x28 model handles. This module
//! retains those original meshes and the checked row pose.

use std::collections::BTreeMap;

use crate::{object_scene, save_appearance};
use openmt2001::{
    archive::ArchiveIndex,
    lighting::{Palette, SunColors},
    mesh::CachedMesh,
    pe::PeImage,
    render::SurfaceMode,
    render_scene::{ModelDetailLighting, OwnedDraw},
    save::appearance::RendererTemplate,
    scene::SceneBuilding,
    scene_assets,
};

pub const ROOFTOP11_DESCRIPTOR: u32 = 0x0200_000f;

/// Vertex span for one category's original registry detail in a shared page.
pub struct DrawSpan {
    pub category: usize,
    pub draw: usize,
    pub vertices: std::ops::Range<usize>,
    pub pivot_y: f32,
}

/// Snapshot pages, visibility spans and retained model-lighting inputs.
pub type LitDraws = (Vec<OwnedDraw>, Vec<DrawSpan>, Vec<ModelDetailLighting>);

struct Source {
    descriptors: &'static [u32],
    path: ModelPath,
}

#[derive(Debug)]
enum ModelPath {
    Roof(usize),
    Static(usize),
}
impl ModelPath {
    fn counts(&self) -> openmt2001::gameplay_values::models::StaticModelCounts {
        match *self {
            Self::Roof(row) => openmt2001::gameplay_values::models::ROOF_MODEL_COUNTS[row],
            Self::Static(row) => openmt2001::gameplay_values::models::STATIC_MODEL_COUNTS[row],
        }
    }

    fn resolve<'a>(&'a self, image: &'a PeImage<'_>) -> Result<Option<&'a str>, String> {
        match self {
            Self::Roof(row) => {
                let data = image.game_data()?;
                let Ok(models) = data.get(openmt2001::game_data::presentation::ROOF_MODELS) else {
                    return Ok(None);
                };
                models
                    .paths
                    .get(*row)
                    .map(|path| Some(path.as_str()))
                    .ok_or_else(|| "roof model selector outside catalogue".into())
            }
            Self::Static(row) => {
                let data = image.game_data()?;
                let Ok(models) = data.get(openmt2001::game_data::presentation::STATIC_MODELS)
                else {
                    return Ok(None);
                };
                models
                    .paths
                    .get(*row)
                    .map(|path| Some(path.as_str()))
                    .ok_or_else(|| "static model selector outside catalogue".into())
            }
        }
    }
}

// Each path and registry pointer is linked by the original 4846f0 dispatch.
// Both brick-corner descriptor encodings read the same 0x688bb8 pointer.
const SOURCES: &[Source] = &[
    Source {
        descriptors: &[0x0200_0002],
        path: ModelPath::Static(0),
    },
    Source {
        descriptors: &[0x0200_0003],
        path: ModelPath::Static(1),
    },
    Source {
        descriptors: &[0x0200_0005],
        path: ModelPath::Roof(0),
    },
    Source {
        descriptors: &[0x0200_0006],
        path: ModelPath::Roof(1),
    },
    Source {
        descriptors: &[0x0200_0007],
        path: ModelPath::Roof(2),
    },
    Source {
        descriptors: &[0x0200_0008],
        path: ModelPath::Roof(3),
    },
    Source {
        descriptors: &[0x0200_0009],
        path: ModelPath::Roof(4),
    },
    Source {
        descriptors: &[0x0200_000a],
        path: ModelPath::Roof(5),
    },
    Source {
        descriptors: &[0x0200_000b],
        path: ModelPath::Roof(6),
    },
    Source {
        descriptors: &[0x0200_000c],
        path: ModelPath::Roof(7),
    },
    Source {
        descriptors: &[0x0200_000d],
        path: ModelPath::Roof(8),
    },
    Source {
        descriptors: &[0x0200_000e],
        path: ModelPath::Roof(9),
    },
    Source {
        descriptors: &[ROOFTOP11_DESCRIPTOR],
        path: ModelPath::Roof(10),
    },
    Source {
        descriptors: &[0x0200_0010],
        path: ModelPath::Roof(11),
    },
    Source {
        descriptors: &[0x0200_0011],
        path: ModelPath::Roof(12),
    },
    Source {
        descriptors: &[0x0200_0012],
        path: ModelPath::Roof(13),
    },
    Source {
        descriptors: &[0x0200_0013],
        path: ModelPath::Roof(14),
    },
    Source {
        descriptors: &[0x0200_0014],
        path: ModelPath::Roof(15),
    },
    Source {
        descriptors: &[0x0200_0015],
        path: ModelPath::Roof(16),
    },
    Source {
        descriptors: &[0x0200_0016],
        path: ModelPath::Roof(17),
    },
    Source {
        descriptors: &[0x0200_0017],
        path: ModelPath::Roof(18),
    },
    Source {
        descriptors: &[0x0200_0018],
        path: ModelPath::Roof(19),
    },
    Source {
        descriptors: &[0x0200_0026],
        path: ModelPath::Static(2),
    },
    Source {
        descriptors: &[0x0200_0037],
        path: ModelPath::Static(3),
    },
    Source {
        descriptors: &[0x0200_003b],
        path: ModelPath::Static(4),
    },
    Source {
        descriptors: &[0x0200_003e],
        path: ModelPath::Static(5),
    },
    Source {
        descriptors: &[0x0200_003f],
        path: ModelPath::Static(6),
    },
    Source {
        descriptors: &[0x0200_0041],
        path: ModelPath::Static(7),
    },
    Source {
        descriptors: &[0x0200_0042],
        path: ModelPath::Static(8),
    },
    Source {
        descriptors: &[0x44, 0x0200_0044],
        path: ModelPath::Static(9),
    },
    Source {
        descriptors: &[0x0200_0049],
        path: ModelPath::Static(10),
    },
    Source {
        descriptors: &[0x0200_004a],
        path: ModelPath::Static(11),
    },
    Source {
        descriptors: &[0x0200_004b],
        path: ModelPath::Static(12),
    },
    Source {
        descriptors: &[0x0200_004c],
        path: ModelPath::Static(13),
    },
    Source {
        descriptors: &[0x0200_004d],
        path: ModelPath::Static(14),
    },
    Source {
        descriptors: &[0x0200_004e],
        path: ModelPath::Static(15),
    },
    Source {
        descriptors: &[0x0200_004f],
        path: ModelPath::Static(16),
    },
];

pub fn supports(descriptor: u32) -> bool {
    SOURCES
        .iter()
        .any(|source| source.descriptors.contains(&descriptor))
}

/// Retained, session-owned static models and their original atlas pages.
/// The native 4fff00 material registration is represented by the shared
/// scenery atlas. Exact GPU material state after 4e0d00 is not yet probed.
pub struct Resources {
    surfaces: Vec<OwnedDraw>,
    models: Vec<object_scene::Model>,
    descriptor_models: BTreeMap<u32, usize>,
}

impl Resources {
    pub fn load(image: &PeImage<'_>, index: &ArchiveIndex, archive: &[u8]) -> Result<Self, String> {
        let textures = scene_assets::static_detail_textures(image, index, archive, 1280)?;
        let (pages, regions) = scene_assets::scenery_pages(&textures)?;
        let mut models = Vec::with_capacity(SOURCES.len());
        let mut descriptor_models = BTreeMap::new();
        for source in SOURCES {
            let Some(path) = source.path.resolve(image)? else {
                continue;
            };
            let entry = index
                .find(path)
                .ok_or_else(|| format!("original static TM absent: {path}"))?;
            let data = archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or_else(|| format!("original static TM exceeds archive: {path}"))?;
            let mesh = CachedMesh::parse(data)?;
            let counts = source.path.counts();
            if mesh.frames != 1
                || mesh.vertex_count != counts.vertices
                || mesh.parts.len() != counts.parts
                || mesh
                    .parts
                    .iter()
                    .map(|part| part.indices.len() / 6)
                    .sum::<usize>()
                    != counts.triangles
            {
                return Err(format!("static TM topology changed: {path}"));
            }
            let model = object_scene::Model::from_mesh(&mesh, &textures, &regions, None)?;
            for &descriptor in source.descriptors {
                descriptor_models.insert(descriptor, models.len());
            }
            models.push(model);
        }
        let surfaces = pages
            .into_iter()
            .map(|page| {
                OwnedDraw::texture_page(
                    if openmt2001::texture::uploaded_page_flags(page.flags) & 0x8000 != 0 {
                        SurfaceMode::StaticOpaque
                    } else {
                        SurfaceMode::StaticLit
                    },
                    page.side,
                    page.side,
                    page.rgba.into(),
                )
            })
            .collect();
        Ok(Self {
            surfaces,
            models,
            descriptor_models,
        })
    }

    /// Build one snapshot's static instances. `save_appearance` implements
    /// the checked 488230 local-to-world row transform; the shared object
    /// preparation preserves original TM frame, UV and part ordering.
    pub fn draws(
        &self,
        instances: &[(&SceneBuilding, &RendererTemplate)],
        suncols: &[u8],
        hour: u32,
    ) -> Result<Vec<OwnedDraw>, String> {
        Ok(self.draws_with_spans(instances, suncols, hour)?.0)
    }

    pub fn draws_with_spans(
        &self,
        instances: &[(&SceneBuilding, &RendererTemplate)],
        suncols: &[u8],
        hour: u32,
    ) -> Result<(Vec<OwnedDraw>, Vec<DrawSpan>), String> {
        let (draws, spans, _) = self.draws_with_lighting(instances, suncols, hour)?;
        Ok((draws, spans))
    }

    pub fn draws_with_lighting(
        &self,
        instances: &[(&SceneBuilding, &RendererTemplate)],
        suncols: &[u8],
        hour: u32,
    ) -> Result<LitDraws, String> {
        if instances.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new()));
        }
        let light = SunColors::parse(suncols)?.sample(hour, 0)?;
        let palette = Palette::new(light.diffuse, light.ambient, light.diffuse, 0, light.scale);
        let rgb = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        let mut draws = self.surfaces.clone();
        let category_base = draws.len();
        draws.extend(self.surfaces.iter().cloned().map(|mut draw| {
            draw.mode = SurfaceMode::StaticCutout;
            draw
        }));
        let mut spans = Vec::new();
        let mut lighting = Vec::new();
        for &(building, row) in instances {
            let model = self
                .descriptor_models
                .get(&row.descriptor)
                .and_then(|&index| self.models.get(index))
                .ok_or("static draw received an unsupported descriptor")?;
            if u32::from_le_bytes(row.row[..4].try_into().unwrap()) != 0 {
                return Err("static draw received an active row".into());
            }
            let pose = save_appearance::saved_detail_pose(building, row)?;
            let scale: [f32; 3] = std::array::from_fn(|axis| {
                f32::from_le_bytes(row.row[24 + axis * 4..28 + axis * 4].try_into().unwrap())
            });
            if !scale
                .into_iter()
                .all(|component| component.is_finite() && component > 0.)
            {
                return Err("static row has invalid native scale".into());
            }
            let native_matrix = [
                (pose.x_axis * scale[0]).truncate().to_array(),
                (pose.y_axis * scale[1]).truncate().to_array(),
                ((-pose.z_axis) * scale[2]).truncate().to_array(),
                pose.w_axis.truncate().to_array(),
            ];
            let transform = crate::people_scene::transform_from_matrix(native_matrix);
            let sunlight = crate::people_scene::sunlight(native_matrix, light.direction);
            // 004b7bbf submits fixed utility details directly, without the
            // category pass's Y lift or its distance/detail visibility gate.
            let fixed = building.spec.kind == openmt2001::city_structures::FIXED_KIND;
            let y_offset = if fixed {
                0.
            } else {
                crate::category_distance::PASS3_Y_OFFSET
            };
            for part in &model.parts {
                let page = part.page + if fixed { 0 } else { category_base };
                let draw = draws
                    .get_mut(page)
                    .ok_or("static part page leaves original atlas")?;
                let start = draw.vertices.len();
                for (vertex, &normal) in part.vertices.iter().zip(&part.normals) {
                    let position = transform.position([vertex[0], vertex[1], vertex[2]]);
                    let shades = palette.shade_static_detail(normal, sunlight)?;
                    let diffuse = rgb(shades[0]);
                    draw.vertices.push([
                        position[0],
                        position[1] + y_offset,
                        position[2],
                        diffuse[0],
                        diffuse[1],
                        diffuse[2],
                        vertex[6],
                        vertex[7],
                    ]);
                    draw.specular.as_mut().unwrap().push(rgb(shades[1]));
                }
                if draw.vertices.len() > start {
                    lighting.push(ModelDetailLighting {
                        draw: page,
                        start,
                        normals: part.normals.clone(),
                        matrix: native_matrix,
                        view_specular: fixed,
                    });
                    spans.push((
                        building.block_id,
                        page,
                        start..draw.vertices.len(),
                        pose.w_axis.y + y_offset,
                    ));
                }
            }
        }
        let mut indexed = draws
            .into_iter()
            .enumerate()
            .filter(|(_, draw)| !draw.vertices.is_empty())
            .collect::<Vec<_>>();
        indexed.sort_by_key(|(_, draw)| u8::from(draw.mode != SurfaceMode::StaticOpaque));
        let page_to_draw = indexed
            .iter()
            .enumerate()
            .map(|(draw, (page, _))| (*page, draw))
            .collect::<BTreeMap<_, _>>();
        for inputs in &mut lighting {
            inputs.draw = *page_to_draw
                .get(&inputs.draw)
                .ok_or("static lighting page has no draw")?;
        }
        let spans = spans
            .into_iter()
            .map(|(category, page, vertices, pivot_y)| {
                Ok(DrawSpan {
                    category,
                    draw: *page_to_draw
                        .get(&page)
                        .ok_or("static detail page has no draw")?,
                    vertices,
                    pivot_y,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok((
            indexed.into_iter().map(|(_, draw)| draw).collect(),
            spans,
            lighting,
        ))
    }

    /// Cached variant of `draws_with_lighting`: caches each transformed and
    /// shaded `(building, row)` static detail instance for the current hour so
    /// 1-building rebuilds reuse unchanged building & fixed-structure details.
    pub fn draws_with_lighting_cached(
        &self,
        instances: &[(&SceneBuilding, &RendererTemplate)],
        suncols: &[u8],
        hour: u32,
        cache: &mut StaticDetailCache,
    ) -> Result<LitDraws, String> {
        if instances.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new()));
        }
        if cache.hour != Some(hour) {
            cache.instances.clear();
            cache.hour = Some(hour);
        }
        let light = SunColors::parse(suncols)?.sample(hour, 0)?;
        let palette = Palette::new(light.diffuse, light.ambient, light.diffuse, 0, light.scale);
        let rgb = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        let mut draws = self.surfaces.clone();
        let category_base = draws.len();
        draws.extend(self.surfaces.iter().cloned().map(|mut draw| {
            draw.mode = SurfaceMode::StaticCutout;
            draw
        }));
        let mut spans = Vec::new();
        let mut lighting = Vec::new();
        for &(building, row) in instances {
            let fixed = building.spec.kind == openmt2001::city_structures::FIXED_KIND;
            let key = StaticDetailInstanceKey {
                center_bits: [building.center[0].to_bits(), building.center[1].to_bits()],
                canonical_size: building.canonical_size,
                angle_bits: building.angle.to_bits(),
                mirror: building.mirror,
                transposed: building.selected.transposed,
                fixed,
                descriptor: row.descriptor,
                row: row.row,
            };
            let entry = if let Some(hit) = cache.instances.get(&key) {
                std::sync::Arc::clone(hit)
            } else {
                let model = self
                    .descriptor_models
                    .get(&row.descriptor)
                    .and_then(|&index| self.models.get(index))
                    .ok_or("static draw received an unsupported descriptor")?;
                if u32::from_le_bytes(row.row[..4].try_into().unwrap()) != 0 {
                    return Err("static draw received an active row".into());
                }
                let pose = save_appearance::saved_detail_pose(building, row)?;
                let scale: [f32; 3] = std::array::from_fn(|axis| {
                    f32::from_le_bytes(row.row[24 + axis * 4..28 + axis * 4].try_into().unwrap())
                });
                if !scale
                    .into_iter()
                    .all(|component| component.is_finite() && component > 0.)
                {
                    return Err("static row has invalid native scale".into());
                }
                let native_matrix = [
                    (pose.x_axis * scale[0]).truncate().to_array(),
                    (pose.y_axis * scale[1]).truncate().to_array(),
                    ((-pose.z_axis) * scale[2]).truncate().to_array(),
                    pose.w_axis.truncate().to_array(),
                ];
                let transform = crate::people_scene::transform_from_matrix(native_matrix);
                let sunlight = crate::people_scene::sunlight(native_matrix, light.direction);
                let y_offset = if fixed {
                    0.
                } else {
                    crate::category_distance::PASS3_Y_OFFSET
                };
                let mut parts = Vec::with_capacity(model.parts.len());
                for part in &model.parts {
                    let page = part.page + if fixed { 0 } else { category_base };
                    if page >= draws.len() {
                        return Err("static part page leaves original atlas".into());
                    }
                    let mut vertices = Vec::with_capacity(part.vertices.len());
                    let mut specular = Vec::with_capacity(part.vertices.len());
                    for (vertex, &normal) in part.vertices.iter().zip(&part.normals) {
                        let position = transform.position([vertex[0], vertex[1], vertex[2]]);
                        let shades = palette.shade_static_detail(normal, sunlight)?;
                        let diffuse = rgb(shades[0]);
                        vertices.push([
                            position[0],
                            position[1] + y_offset,
                            position[2],
                            diffuse[0],
                            diffuse[1],
                            diffuse[2],
                            vertex[6],
                            vertex[7],
                        ]);
                        specular.push(rgb(shades[1]));
                    }
                    if !vertices.is_empty() {
                        parts.push(CachedStaticDetailPart {
                            page,
                            vertices,
                            specular,
                            normals: part.normals.clone(),
                            matrix: native_matrix,
                            view_specular: fixed,
                            pivot_y: pose.w_axis.y + y_offset,
                        });
                    }
                }
                let built = std::sync::Arc::new(parts);
                cache.instances.insert(key, std::sync::Arc::clone(&built));
                built
            };

            for part in entry.iter() {
                let draw = draws
                    .get_mut(part.page)
                    .ok_or("static part page leaves original atlas")?;
                let start = draw.vertices.len();
                draw.vertices.extend_from_slice(&part.vertices);
                draw.specular
                    .as_mut()
                    .unwrap()
                    .extend_from_slice(&part.specular);
                lighting.push(ModelDetailLighting {
                    draw: part.page,
                    start,
                    normals: part.normals.clone(),
                    matrix: part.matrix,
                    view_specular: part.view_specular,
                });
                spans.push((
                    building.block_id,
                    part.page,
                    start..draw.vertices.len(),
                    part.pivot_y,
                ));
            }
        }
        let mut indexed = draws
            .into_iter()
            .enumerate()
            .filter(|(_, draw)| !draw.vertices.is_empty())
            .collect::<Vec<_>>();
        indexed.sort_by_key(|(_, draw)| u8::from(draw.mode != SurfaceMode::StaticOpaque));
        let page_to_draw = indexed
            .iter()
            .enumerate()
            .map(|(draw, (page, _))| (*page, draw))
            .collect::<BTreeMap<_, _>>();
        for inputs in &mut lighting {
            inputs.draw = *page_to_draw
                .get(&inputs.draw)
                .ok_or("static lighting page has no draw")?;
        }
        let spans = spans
            .into_iter()
            .map(|(category, page, vertices, pivot_y)| {
                Ok(DrawSpan {
                    category,
                    draw: *page_to_draw
                        .get(&page)
                        .ok_or("static detail page has no draw")?,
                    vertices,
                    pivot_y,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok((
            indexed.into_iter().map(|(_, draw)| draw).collect(),
            spans,
            lighting,
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct StaticDetailInstanceKey {
    center_bits: [u32; 2],
    canonical_size: [u8; 2],
    angle_bits: u32,
    mirror: bool,
    transposed: bool,
    fixed: bool,
    descriptor: u32,
    row: [u8; 52],
}

struct CachedStaticDetailPart {
    page: usize,
    vertices: Vec<[f32; 8]>,
    specular: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    matrix: [[f32; 3]; 4],
    view_specular: bool,
    pivot_y: f32,
}

/// Per-instance cache of transformed and shaded static TM details for one hour.
#[derive(Default)]
pub struct StaticDetailCache {
    hour: Option<u32>,
    instances: std::collections::HashMap<
        StaticDetailInstanceKey,
        std::sync::Arc<Vec<CachedStaticDetailPart>>,
    >,
}

impl StaticDetailCache {
    pub fn clear(&mut self) {
        self.hour = None;
        self.instances.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::{
        build_file::{BuildFile, ModelMatch},
        save::appearance,
        scene::{BuildingSpec, SceneBuilding},
    };

    #[test]
    fn ordinary_static_rows_use_the_category_cutout_state() {
        let mut suncols = vec![0; 18 + 384 * 177 * 4];
        suncols[2] = 2;
        suncols[12..14].copy_from_slice(&384_u16.to_le_bytes());
        suncols[14..16].copy_from_slice(&177_u16.to_le_bytes());
        suncols[16..18].copy_from_slice(&[32, 8]);
        let marker = 18 + (177 - 97) * 384 * 4;
        suncols[marker + 37 * 4] = 64;
        suncols[marker + 297 * 4] = 192;
        let resources = Resources {
            surfaces: vec![OwnedDraw::texture_page(
                SurfaceMode::StaticOpaque,
                1,
                1,
                std::sync::Arc::from([31, 67, 99, 0]),
            )],
            models: vec![object_scene::Model {
                flags: 0,
                locators: Vec::new(),
                parts: vec![object_scene::Part {
                    page: 0,
                    vertices: vec![[0., 0., 0., 1., 1., 1., 0., 0.]; 3],
                    normals: vec![[0., 0., 1.]; 3],
                }],
            }],
            descriptor_models: BTreeMap::from([(0xa100_0001, 0)]),
        };
        let mut building = SceneBuilding {
            spec: BuildingSpec {
                block: "Invented roof".into(),
                lot: [0, 0, 1, 1],
                height: 2,
                kind: 0,
                variation: 0,
                quality: 0,
                businesses: Vec::new(),
            },
            block_id: 0,
            center: [11., 29.],
            selected: ModelMatch {
                index: 0,
                transposed: false,
            },
            model_variants: 1,
            angle: 0.,
            mirror: false,
            canonical_size: [1, 1],
            layers: Vec::new(),
        };
        let mut row = RendererTemplate {
            detail_slot: 0,
            descriptor: 0xa100_0001,
            row: [0; 52],
        };
        for at in [24, 28, 32] {
            row.row[at..at + 4].copy_from_slice(&1_f32.to_le_bytes());
        }
        let ordinary = resources.draws(&[(&building, &row)], &suncols, 9).unwrap();
        assert_eq!(ordinary.len(), 1);
        assert_eq!(ordinary[0].mode, SurfaceMode::StaticCutout);
        building.spec.kind = openmt2001::city_structures::FIXED_KIND;
        let fixed = resources.draws(&[(&building, &row)], &suncols, 9).unwrap();
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].mode, SurfaceMode::StaticOpaque);
    }

    #[test]
    fn roof_selectors_use_retained_names_and_optional_absence() {
        use openmt2001::{
            executable::notice::Report,
            game_data::{
                Absence, Requirement, SourceId, StoreBuilder,
                presentation::{ROOF_MODELS, RoofModels},
            },
        };
        // An empty authored PE has no source name regions to fall back to.
        let mut bytes = vec![0; 0xc0];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        for present in [true, false] {
            let report = Report::default();
            let mut builder = StoreBuilder::new(report.clone());
            builder
                .declare(
                    ROOF_MODELS,
                    SourceId(0),
                    0,
                    vec![Requirement::Optional("Rooftop details")],
                    vec![],
                )
                .unwrap();
            if present {
                builder
                    .insert(
                        ROOF_MODELS,
                        RoofModels {
                            paths: std::array::from_fn(|i| format!("authored\\roof-{i}.mesh")),
                        },
                        false,
                    )
                    .unwrap();
            } else {
                builder.unavailable(ROOF_MODELS, Absence::Missing).unwrap();
            }
            let data = builder.finish().unwrap();
            let image = PeImage::with_game_data(&bytes, &data).unwrap();
            let mut rows = Vec::new();
            for source in SOURCES {
                if let ModelPath::Roof(row) = source.path {
                    rows.push(row);
                    let path = source.path.resolve(&image).unwrap();
                    assert_eq!(
                        path.map(str::to_owned),
                        present.then(|| format!("authored\\roof-{row}.mesh"))
                    );
                }
            }
            assert_eq!(rows, (0..20).collect::<Vec<_>>());
            if present {
                assert!(ModelPath::Roof(20).resolve(&image).is_err());
            }
            assert_eq!(report.notices().len(), usize::from(!present));
        }
    }

    fn word(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    #[ignore = "requires pinned v1.4 original BuildFile, archive and native rooftop fixture"]
    fn rooftop11_static_row_reaches_original_mesh_and_draw_pose() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let image = PeImage::parse(&executable).unwrap();
        let file_bytes = read("OPENMT2001_BUILD_FILE");
        let file = BuildFile::parse(&file_bytes).unwrap();
        let identity = appearance::model_identity(
            &file,
            ModelMatch {
                index: 1059,
                transposed: false,
            },
            1,
        )
        .unwrap();
        assert_eq!(identity.renderer_templates.len(), 2);
        let row = &identity.renderer_templates[1];
        assert_eq!(row.descriptor, ROOFTOP11_DESCRIPTOR);
        assert_eq!(word(&row.row, 0), 0);

        let fixture =
            std::fs::read(openmt2001::fixtures::path("APPEARANCE_GAP_ROOFTOP_DRAW")).unwrap();
        assert_eq!(&fixture[..8], b"MTROOFT1");
        assert_eq!(word(&fixture, 40), 0x037f);
        assert_eq!(word(&fixture, 44), 1059);
        let native_row = &fixture[48 + 52..48 + 104];
        assert_eq!(word(native_row, 0), 0);
        assert_eq!(word(native_row, 4), ROOFTOP11_DESCRIPTOR);
        for offset in (0..52).step_by(4).filter(|&offset| offset != 0x28) {
            assert_eq!(
                word(&row.row, offset),
                word(native_row, offset),
                "registry +{offset:#x}"
            );
        }
        let context = &fixture[48 + 104..48 + 104 + 0x60];
        assert_eq!(word(context, 0), word(native_row, 0x28));
        assert_eq!(&context[4..16], &native_row[12..24]);

        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let resources = Resources::load(&image, &index, &archive).unwrap();
        let rooftop = &resources.models[resources.descriptor_models[&ROOFTOP11_DESCRIPTOR]];
        let rooftop_counts = openmt2001::gameplay_values::models::ROOF_MODEL_COUNTS[10];
        assert_eq!(rooftop.parts.len(), rooftop_counts.parts);
        assert_eq!(
            rooftop
                .parts
                .iter()
                .map(|part| part.vertices.len())
                .sum::<usize>(),
            rooftop_counts.triangles * 3
        );

        let building = SceneBuilding {
            spec: BuildingSpec {
                block: "PACIFIC_AVENUE".into(),
                lot: [0, 1, 1, 3],
                height: 1,
                kind: 0,
                variation: 0,
                quality: 0,
                businesses: Vec::new(),
            },
            block_id: 0,
            center: [0., 0.],
            selected: ModelMatch {
                index: 1059,
                transposed: false,
            },
            model_variants: 0, // Explicit profile fixture; no template query.
            angle: 0.,
            mirror: false,
            canonical_size: [1, 3],
            layers: file.profile(1059, 1).unwrap(),
        };
        // The fixture's 485200/4b81cd row verifies local pose and scale.
        // World placement follows the separately checked 488230 transform.
        let world = save_appearance::saved_detail_pose(&building, row).unwrap();
        assert_eq!(world.w_axis.truncate().to_array(), [-0.625, 7.5, 10.]);
        let suncols = read("OPENMT2001_SUNCOLS");
        let draws = resources.draws(&[(&building, row)], &suncols, 9).unwrap();
        assert_eq!(
            draws.iter().map(|draw| draw.vertices.len()).sum::<usize>(),
            30
        );
        assert!(
            draws
                .iter()
                .flat_map(|draw| &draw.vertices)
                .all(|vertex| vertex.iter().all(|value| value.is_finite()))
        );
    }

    #[test]
    #[ignore = "requires pinned v1.4 original BuildFile, PE, TM archive and suncols"]
    fn fixed_city_structures_submit_all_industrial_details_without_category_lift() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let executable = read("EXE");
        let image = PeImage::parse(&executable).unwrap();
        let file_bytes = read("BUILD_FILE");
        let file = BuildFile::parse(&file_bytes).unwrap();
        let board = openmt2001::board::Board::from_v14(&image).unwrap();
        let buildings = openmt2001::city_structures::buildings(&board, &file).unwrap();
        let templates = buildings
            .iter()
            .map(|building| {
                openmt2001::save::appearance::renderer_templates(&file, building.selected, 1)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let instances = buildings
            .iter()
            .zip(&templates)
            .flat_map(|(building, rows)| rows.iter().map(move |row| (building, row)))
            .collect::<Vec<_>>();
        assert_eq!(instances.len(), 14);
        assert!(instances.iter().all(|(_, row)| supports(row.descriptor)));
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let resources = Resources::load(&image, &index, &archive).unwrap();
        let (draws, spans) = resources
            .draws_with_spans(&instances, &read("SUNCOLS"), 13)
            .unwrap();
        let expected_vertices = instances
            .iter()
            .map(|(_, row)| {
                resources.models[resources.descriptor_models[&row.descriptor]]
                    .parts
                    .iter()
                    .map(|part| part.vertices.len())
                    .sum::<usize>()
            })
            .sum::<usize>();
        assert_eq!(
            draws.iter().map(|draw| draw.vertices.len()).sum::<usize>(),
            expected_vertices
        );
        for span in spans {
            assert!(instances.iter().any(|(building, row)| {
                building.block_id == span.category
                    && save_appearance::saved_detail_origin(building, row).unwrap()[1]
                        == span.pivot_y
            }));
        }
    }

    #[test]
    #[ignore = "requires pinned v1.4 original BuildFile, PE, TM archive and suncols"]
    fn additional_static_classes_use_original_mesh_and_registry_rows() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let image = PeImage::parse(&executable).unwrap();
        let file_bytes = read("OPENMT2001_BUILD_FILE");
        let file = BuildFile::parse(&file_bytes).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let resources = Resources::load(&image, &index, &archive).unwrap();
        assert_eq!(resources.models.len(), SOURCES.len());
        for source in SOURCES {
            let model = &resources.models[resources.descriptor_models[&source.descriptors[0]]];
            let counts = source.path.counts();
            assert_eq!(model.parts.len(), counts.parts, "{:?}", source.path);
            assert_eq!(
                model
                    .parts
                    .iter()
                    .map(|part| part.vertices.len())
                    .sum::<usize>(),
                counts.triangles * 3,
                "{:?}",
                source.path
            );
        }
        assert_eq!(
            resources.descriptor_models[&0x44],
            resources.descriptor_models[&0x0200_0044]
        );
        let suncols = read("OPENMT2001_SUNCOLS");
        for (index, descriptor, vertices) in [
            (261, 0x0200_0002, 72),
            (252, 0x0200_0003, 252),
            (1, 0x0200_0007, 36),
            (359, 0x0200_0012, 102),
            (13, 0x0200_0014, 36),
            (81, 0x0200_0015, 60),
            (45, 0x0200_0016, 60),
            (296, 0x0200_0026, 396),
            (297, 0x0200_0037, 180),
            (295, 0x0200_003b, 372),
            (299, 0x0200_003e, 378),
            (295, 0x0200_003f, 378),
            (299, 0x0200_0041, 942),
            (299, 0x0200_0042, 762),
            (233, 0x0200_0044, 30),
            (234, 0x44, 30),
            (232, 0x0200_0049, 270),
            (235, 0x0200_004b, 294),
            (267, 0x0200_004f, 1296),
        ] {
            let selected = ModelMatch {
                index,
                transposed: false,
            };
            let identity = appearance::model_identity(&file, selected, 1).unwrap();
            let row = identity
                .renderer_templates
                .iter()
                .find(|row| row.descriptor == descriptor)
                .unwrap();
            assert_eq!(word(&row.row, 0), 0, "descriptor {descriptor:#x}");
            let model = &resources.models[resources.descriptor_models[&descriptor]];
            assert_eq!(
                model
                    .parts
                    .iter()
                    .map(|part| part.vertices.len())
                    .sum::<usize>(),
                vertices
            );
            let building = SceneBuilding {
                spec: BuildingSpec {
                    block: "PACIFIC_AVENUE".into(),
                    lot: [0, 1, 1, 3],
                    height: 1,
                    kind: 0,
                    variation: 0,
                    quality: 0,
                    businesses: Vec::new(),
                },
                block_id: 0,
                center: [0., 0.],
                selected,
                model_variants: 0, // Explicit profile fixture; no template query.
                angle: 0.,
                mirror: false,
                canonical_size: [1, 3],
                layers: file.profile(index, 1).unwrap(),
            };
            let draws = resources.draws(&[(&building, row)], &suncols, 9).unwrap();
            assert_eq!(
                draws.iter().map(|draw| draw.vertices.len()).sum::<usize>(),
                vertices,
                "descriptor {descriptor:#x}"
            );
            assert!(
                draws
                    .iter()
                    .flat_map(|draw| &draw.vertices)
                    .all(|vertex| vertex.iter().all(|value| value.is_finite()))
            );
        }
    }
}
