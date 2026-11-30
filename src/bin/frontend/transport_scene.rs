//! Train, aircraft and scene-effect submission from the retained 44f0b0 frame,
//! followed by the harbour crane pass 44e8c0.
use crate::{object_scene::Model, people_scene::DrawingDistances};
use openmt2001::{
    camera, picking::QueryProjection, render_scene::OwnedDraw, traffic::models as transport,
};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

struct Policy {
    distances: DrawingDistances,
}

impl Policy {
    /// Constant setup 004524b0 immediately precedes transport pass 0044f0b0.
    const fn new() -> Self {
        Self {
            distances: DrawingDistances {
                lod_distance: 999_999.,
                far_distance: 999_999.,
            },
        }
    }

    fn projection(
        &self,
        sample: openmt2001::flyby::CameraSample,
        world_size: [f32; 2],
    ) -> Result<Option<QueryProjection>, String> {
        let [near, _] = camera::city_clip(sample.eye[1])?;
        if near >= self.distances.far_distance {
            return Ok(None);
        }
        QueryProjection::new(
            world_size[0],
            world_size[1],
            sample.vertical_fov,
            near,
            self.distances.far_distance,
        )
        .map(Some)
    }

    fn pose(
        &self,
        auxiliary: &[u8; 284],
        model: &Model,
        view: [f32; 12],
        projection: &QueryProjection,
    ) -> Result<Option<[[f32; 3]; 4]>, String> {
        if auxiliary[0xb8] & 8 != 0 {
            return Err("transport callback lacks producer matrix".into());
        }
        let definition: [u8; 116] = auxiliary[0x44..0xb8].try_into().unwrap();
        let matrix = submitted_matrix(auxiliary);
        let visible = self.distances.pose_with_matrix(
            auxiliary,
            &definition,
            model.flags,
            view,
            projection,
            matrix,
        )?;
        Ok(visible.map(|_| matrix))
    }
}

fn reference(auxiliary: &[u8; 284]) -> u32 {
    u32::from_le_bytes(auxiliary[..4].try_into().unwrap())
}

fn submitted_matrix(auxiliary: &[u8; 284]) -> [[f32; 3]; 4] {
    std::array::from_fn(|row| {
        std::array::from_fn(|axis| {
            let at = 0xbc + row * 12 + axis * 4;
            f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap())
        })
    })
}

/// The models 44e8c0 draws: base, arm, hook, the three cargo models and rope.
fn is_crane_model(reference: u32) -> bool {
    matches!(
        reference,
        transport::CRANE_BASE
            | transport::CRANE_ARM
            | transport::CRANE_HOOK
            | transport::CRANE_ROPE
    ) || (transport::CRANE_CARGO..transport::CRANE_CARGO + 0x30).contains(&reference)
}

pub struct Resources {
    surfaces: Vec<OwnedDraw>,
    models: Arc<BTreeMap<u32, Model>>,
    rope_sources: Arc<Vec<Vec<usize>>>,
}

fn submitted_model(reference: u32) -> bool {
    matches!(
        reference,
        0x6887e0
            | 0x6887f0
            | 0x688800
            | 0x688880
            | 0x688890
            | 0x6888a0
            | 0x688db0
            | 0x688dc0
            | 0x688dd0
            | 0x688de0
            | 0x689970
            | 0x688b98
            | 0x6896e8
            | 0x687830
    ) || is_crane_model(reference)
}

/// For each rope model part vertex, a rope mesh vertex with the same frame-0
/// position. 44e8c0 applies the same scaling to every vertex, so vertices that
/// start equal stay equal, and any matching one gives the live position.
fn rope_sources(model: &Model, positions: &[[f32; 3]]) -> Result<Vec<Vec<usize>>, String> {
    model
        .parts
        .iter()
        .map(|part| {
            part.vertices
                .iter()
                .map(|vertex| {
                    positions
                        .iter()
                        .position(|p| (0..3).all(|i| p[i].to_bits() == vertex[i].to_bits()))
                        .ok_or_else(|| "rope model vertex absent from its mesh".to_string())
                })
                .collect()
        })
        .collect()
}

impl Resources {
    pub fn new(
        catalogue: &openmt2001::traffic::models::Models<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        use openmt2001::{render::SurfaceMode, scene_assets};
        let textures = scene_assets::transport_textures(image, index, archive, 1280)?;
        let (pages, regions) = scene_assets::scenery_pages(&textures)?;
        let mut surfaces: Vec<OwnedDraw> = pages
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
        let untextured_page = surfaces.len();
        surfaces.push(OwnedDraw::texture_page(
            SurfaceMode::StaticLit,
            4,
            4,
            vec![255; 4 * 4 * 4].into(),
        ));
        let mut models = BTreeMap::new();
        for (reference, mesh) in catalogue.registered_meshes() {
            // 44f0b0 submits planes, trains, four static boats and the four
            // hourly ships selected from original539d50. The other
            // registrations retain route/ship/aircraft locators, the separate
            // helicopter auxiliary and crane base. This callback never submits
            // those identities to4e0d00 as draw models.
            if !submitted_model(reference)
                || (is_crane_model(reference) && !catalogue.crane_available())
            {
                continue;
            }
            models.insert(
                reference,
                Model::from_mesh(mesh, &textures, &regions, Some(untextured_page))
                    .map_err(|error| format!("transport model {reference:08x}: {error}"))?,
            );
        }
        let rope_sources = if catalogue.crane_available() {
            let rope = models
                .get(&transport::CRANE_ROPE)
                .ok_or("crane rope model absent from group 10")?;
            rope_sources(rope, &catalogue.mesh(transport::CRANE_ROPE)?.positions(0)?)?
        } else {
            Vec::new()
        };
        Ok(Self {
            surfaces,
            models: Arc::new(models),
            rope_sources: Arc::new(rope_sources),
        })
    }
}

pub struct Layer {
    auxiliaries: Vec<[u8; 284]>,
    models: Arc<BTreeMap<u32, Model>>,
    rope_sources: Arc<Vec<Vec<usize>>>,
    /// The crane rope's live mesh positions after this frame's 44e8c0 rescale.
    rope_positions: Vec<[f32; 3]>,
    suncolors: openmt2001::lighting::SunColors,
    surfaces: Vec<OwnedDraw>,
    range: Range<usize>,
}

impl Layer {
    pub fn from_resources(
        session: &openmt2001::session::Session<'_>,
        suncols: &[u8],
        resources: &Resources,
        auxiliaries: Vec<[u8; 284]>,
    ) -> Result<Self, String> {
        Self::from_parts(
            suncols,
            session.world.clock.hour(),
            resources,
            auxiliaries,
            session.transport.environment.rope.positions.clone(),
        )
    }

    fn from_parts(
        suncols: &[u8],
        hour: u32,
        resources: &Resources,
        auxiliaries: Vec<[u8; 284]>,
        rope_positions: Vec<[f32; 3]>,
    ) -> Result<Self, String> {
        let suncolors = openmt2001::lighting::SunColors::parse(suncols)?;
        suncolors.sample(hour, 0)?;
        Ok(Self {
            auxiliaries,
            models: Arc::clone(&resources.models),
            rope_sources: Arc::clone(&resources.rope_sources),
            rope_positions,
            suncolors,
            surfaces: resources.surfaces.clone(),
            range: 0..0,
        })
    }

    pub fn replace_attachment(&mut self, previous: &Self) -> Result<(), String> {
        if self.surfaces.len() != previous.range.len() {
            return Err("transport material registry changed within a session".into());
        }
        self.range = previous.range.clone();
        self.surfaces.clear();
        Ok(())
    }

    pub fn attach(&mut self, scene: &mut openmt2001::render_scene::Scene) {
        for surface in &mut self.surfaces {
            surface.vertices.resize(3, [0.; 8]);
            surface.specular.as_mut().unwrap().resize(3, [0.; 3]);
        }
        self.range = scene.draws.len()..scene.draws.len() + self.surfaces.len();
        scene.draws.append(&mut self.surfaces);
    }

    pub fn reframe(
        &self,
        scene: &mut openmt2001::render_scene::Scene,
        sample: openmt2001::flyby::CameraSample,
        _detail: u32,
    ) -> Result<Range<usize>, String> {
        let time = scene
            .daylight_time()
            .ok_or("moving layer needs original scene daylight")?;
        let light = self.suncolors.sample(time.0, time.1)?;
        let palette = openmt2001::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        let world_size = scene.world_size;
        let draws = scene
            .draws
            .get_mut(self.range.clone())
            .ok_or("transport layer is not attached")?;
        for draw in draws.iter_mut() {
            draw.vertices.clear();
            draw.specular.as_mut().unwrap().clear();
        }
        let policy = Policy::new();
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let Some(projection) = policy.projection(sample, world_size)? else {
            return Ok(self.range.clone());
        };
        let color = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        for auxiliary in &self.auxiliaries {
            let reference = reference(auxiliary);
            let model = self
                .models
                .get(&reference)
                .ok_or_else(|| format!("transport model {reference:08x} absent from group 10"))?;
            let Some(matrix) = policy.pose(auxiliary, model, view, &projection)? else {
                continue;
            };
            let transform = crate::people_scene::transform_from_matrix(matrix);
            let sun = crate::people_scene::sunlight(matrix, light.direction);
            if is_crane_model(reference) {
                // 4b7b40 turns the specular switch back off before 44e8c0, so
                // the crane takes plain diffuse shading.
                let rope = reference == transport::CRANE_ROPE;
                for (index, part) in model.parts.iter().enumerate() {
                    let draw = &mut draws[part.page];
                    for (corner, (vertex, &normal)) in
                        part.vertices.iter().zip(&part.normals).enumerate()
                    {
                        let mut vertex = *vertex;
                        if rope {
                            let source = self.rope_sources[index][corner];
                            vertex[1] = self
                                .rope_positions
                                .get(source)
                                .ok_or("crane rope state lacks a model vertex")?[1];
                        }
                        let position = transform.position([vertex[0], vertex[1], vertex[2]]);
                        vertex[..3].copy_from_slice(&position);
                        let shades = palette.shade_static(normal, sun)?;
                        vertex[3..6].copy_from_slice(&color(shades[0]));
                        draw.vertices.push(vertex);
                        draw.specular.as_mut().unwrap().push(color(shades[1]));
                    }
                }
                continue;
            }
            // 0x4b3870 turns the specular switch (009701e0) on before the
            // 44f0b0 transport pass, so 004f2390 gives every train, aircraft
            // and boat a half-vector highlight. Its eye direction starts at
            // the descriptor position (+4), not the matrix translation: the
            // train and effect callbacks leave it at 004df9c0's origin.
            let position = std::array::from_fn(|axis| {
                let at = 4 + axis * 4;
                f32::from_le_bytes(std::array::from_fn(|byte| auxiliary[at + byte]))
            });
            let eye = openmt2001::lighting::eye_direction(sample.eye, position)?;
            let half = openmt2001::lighting::specular_half_vector(
                sun,
                crate::people_scene::sunlight(matrix, eye),
            );
            for part in &model.parts {
                let draw = &mut draws[part.page];
                for (vertex, &normal) in part.vertices.iter().zip(&part.normals) {
                    let mut vertex = *vertex;
                    let position = transform.position([vertex[0], vertex[1], vertex[2]]);
                    vertex[..3].copy_from_slice(&position);
                    let shades = palette.shade_specular(normal, sun, half)?;
                    vertex[3..6].copy_from_slice(&color(shades[0]));
                    draw.vertices.push(vertex);
                    draw.specular.as_mut().unwrap().push(color(shades[1]));
                }
            }
        }
        Ok(self.range.clone())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn submitted_references(&self) -> impl Iterator<Item = u32> + '_ {
        self.auxiliaries
            .iter()
            .map(|auxiliary| u32::from_le_bytes(auxiliary[..4].try_into().unwrap()))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn first_position(&self) -> Option<[f32; 3]> {
        self.auxiliaries.first().map(|auxiliary| {
            std::array::from_fn(|axis| {
                let at = 0xbc + 36 + axis * 4;
                f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(reference: u32, position: [f32; 3]) -> [u8; 284] {
        let mut auxiliary = [0_u8; 284];
        auxiliary[..4].copy_from_slice(&reference.to_le_bytes());
        auxiliary[0xb8] = 1;
        // Unit cube definition with its center at the local origin.
        for corner in 0..8 {
            for axis in 0..3 {
                let value = if corner & (1 << axis) == 0 {
                    -1_f32
                } else {
                    1.
                };
                let at = 0x44 + corner * 12 + axis * 4;
                auxiliary[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        auxiliary[0x44 + 112..0x44 + 116].copy_from_slice(&2_f32.to_le_bytes());
        for (axis, coordinate) in position.into_iter().enumerate() {
            let at = 0xbc + axis * 12 + axis * 4;
            auxiliary[at..at + 4].copy_from_slice(&1_f32.to_le_bytes());
            let at = 0xbc + 36 + axis * 4;
            auxiliary[at..at + 4].copy_from_slice(&coordinate.to_le_bytes());
            let at = 4 + axis * 4;
            auxiliary[at..at + 4].copy_from_slice(&coordinate.to_le_bytes());
        }
        auxiliary
    }

    fn model(flags: u32) -> Model {
        // One untextured triangle, parsed and prepared by the production loader.
        let mut bytes = vec![0_u8; 164];
        bytes[..2].copy_from_slice(&3_u16.to_le_bytes());
        bytes[2..4].copy_from_slice(&1_u16.to_le_bytes());
        bytes[4..6].copy_from_slice(&1_u16.to_le_bytes());
        bytes[16..20].copy_from_slice(&flags.to_le_bytes());
        for point in [[-1_f32, -1., 0.], [1., -1., 0.], [0., 1., 0.]] {
            for coordinate in point {
                bytes.extend(coordinate.to_le_bytes());
            }
        }
        bytes.resize(bytes.len() + 3 * (8 + 12), 0);
        let mut part = [0_u8; 20];
        part[6..8].copy_from_slice(&3_u16.to_le_bytes());
        part[16..20].copy_from_slice(&2_u32.to_le_bytes());
        bytes.extend(part);
        bytes.extend(3_u32.to_le_bytes());
        for index in 0..3_u16 {
            bytes.extend(index.to_le_bytes());
        }
        let mesh = openmt2001::mesh::CachedMesh::parse(&bytes).unwrap();
        let model = Model::from_mesh(&mesh, &[], &[], Some(0)).unwrap();
        assert_eq!(model.flags, flags);
        assert_eq!(model.parts[0].vertices.len(), 3);
        model
    }

    fn sample() -> openmt2001::flyby::CameraSample {
        openmt2001::flyby::CameraSample {
            eye: [0., 6000., 0.],
            target: [0., 6000., 1.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        }
    }

    #[test]
    fn transport_depth_gate_uses_mesh_flag_and_descriptor_position() {
        let sample = sample();
        let policy = Policy::new();
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let projection = policy.projection(sample, [1280., 960.]).unwrap().unwrap();
        for flags in [0x1001, 0x1009] {
            let model = model(flags);
            // Geometry is visible at matrix Z=1000, but the descriptor's
            // position is behind the eye or exactly at the early far cutoff.
            for depth in [-10_f32, policy.distances.far_distance] {
                let mut auxiliary = descriptor(0x6887e0, [0., 6000., 1000.]);
                auxiliary[12..16].copy_from_slice(&depth.to_le_bytes());
                assert_eq!(
                    policy
                        .pose(&auxiliary, &model, view, &projection)
                        .unwrap()
                        .is_some(),
                    flags & 8 == 0,
                    "mesh flags {flags:x}, descriptor depth {depth}"
                );
            }
            // Reverse the disagreement: matrix origin behind the eye, local
            // bounds in view, and descriptor position inside the depth gate.
            let mut auxiliary = descriptor(0x6887e0, [0., 6000., -10.]);
            auxiliary[12..16].copy_from_slice(&1000_f32.to_le_bytes());
            for corner in 0..9 {
                let at = 0x44 + corner * 12 + 8;
                let z = f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap());
                auxiliary[at..at + 4].copy_from_slice(&(z + 1010.).to_le_bytes());
            }
            assert!(
                policy
                    .pose(&auxiliary, &model, view, &projection)
                    .unwrap()
                    .is_some()
            );
        }
    }

    #[test]
    fn transport_beyond_resident_distance_uses_constant_setup() {
        let sample = sample();
        let policy = Policy::new();
        let model = model(0x1001);
        assert_eq!(
            [policy.distances.lod_distance, policy.distances.far_distance],
            [999_999.; 2]
        );
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let projection = policy.projection(sample, [1280., 960.]).unwrap().unwrap();
        for detail in [0, 100] {
            let resident = crate::people_scene::Policy::from_detail(detail, 1.)
                .unwrap()
                .distances;
            // This camera's near plane also exceeds the resident far distance.
            assert!(camera::city_clip(sample.eye[1]).unwrap()[0] >= resident.far_distance);
            for reference in [0x6887e0, 0x688880] {
                // Aircraft and train.
                assert!(submitted_model(reference));
                let auxiliary = descriptor(reference, [0., 6000., 1000.]);
                assert!(
                    resident
                        .pose_with_matrix(
                            &auxiliary,
                            &auxiliary[0x44..0xb8].try_into().unwrap(),
                            8,
                            view,
                            &projection,
                            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 6000., 1000.]],
                        )
                        .unwrap()
                        .is_none()
                );
                let matrix = policy
                    .pose(&auxiliary, &model, view, &projection)
                    .unwrap()
                    .unwrap();
                assert_eq!(matrix[3], [0., 6000., 1000.]);
            }
        }
    }

    #[test]
    fn transport_retains_visibility_enable_and_matrix_gates() {
        let sample = sample();
        let policy = Policy::new();
        let model = model(0x1001);
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let projection = policy.projection(sample, [1280., 960.]).unwrap().unwrap();
        for position in [
            [0., 6000., -1000.],
            [0., 6000., 100.],
            [10000., 6000., 1000.],
            [0., 6000., 1_000_010.],
        ] {
            assert!(
                policy
                    .pose(&descriptor(0x6887e0, position), &model, view, &projection)
                    .unwrap()
                    .is_none()
            );
        }
        let mut auxiliary = descriptor(0x6887e0, [0., 6000., 1000.]);
        auxiliary[0xb8] = 0;
        assert!(
            policy
                .pose(&auxiliary, &model, view, &projection)
                .unwrap()
                .is_none()
        );
        auxiliary[0xb8] = 9;
        assert!(
            policy
                .pose(&auxiliary, &model, view, &projection)
                .unwrap_err()
                .contains("producer matrix")
        );
        auxiliary[0xb8] = 1;
        auxiliary[0xbc..0xc0].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(policy.pose(&auxiliary, &model, view, &projection).is_err());
    }

    #[test]
    fn crane_parts_skip_the_early_depth_gate() {
        // The crane base's origin is the city origin; with the camera past it,
        // that origin is behind the eye while the crane itself is in view.
        let sample = sample();
        let policy = Policy::new();
        let model = model(0x1001);
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let projection = policy.projection(sample, [1280., 960.]).unwrap().unwrap();
        let shifted = |reference| {
            let mut auxiliary = descriptor(reference, [0., 6000., -10.]);
            for corner in 0..9 {
                let at = 0x44 + corner * 12 + 8;
                let z = f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap());
                let z = if corner == 8 { 1010. } else { z + 1010. };
                auxiliary[at..at + 4].copy_from_slice(&f32::to_le_bytes(z));
            }
            auxiliary
        };
        for reference in [
            transport::CRANE_BASE,
            transport::CRANE_ARM,
            transport::CRANE_HOOK,
            transport::CRANE_CARGO + 0x20,
            transport::CRANE_ROPE,
        ] {
            assert!(submitted_model(reference));
            let matrix = policy
                .pose(&shifted(reference), &model, view, &projection)
                .unwrap();
            assert_eq!(matrix.unwrap()[3], [0., 6000., -10.]);
        }
        // Aircraft with the same mesh flags also skip the early gate.
        assert!(
            policy
                .pose(&shifted(0x6887e0), &model, view, &projection)
                .unwrap()
                .is_some()
        );
        // Locators are never drawn.
        assert!(!submitted_model(transport::CRANE_HOOK_LOCATOR));
    }

    #[test]
    #[ignore = "requires original v1.4 executable and archive"]
    fn loads_original_group10_transport_materials() {
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let catalogue =
            openmt2001::traffic::models::Models::from_original(&image, &index, &archive).unwrap();
        for (reference, mesh) in catalogue.registered_meshes() {
            assert_eq!(mesh.flags, 0x1001, "transport model {reference:08x}");
        }
        let animated: Vec<_> = catalogue
            .registered_meshes()
            .filter(|(reference, _)| submitted_model(*reference))
            .filter(|(_, mesh)| mesh.frames != 1)
            .map(|(reference, mesh)| (reference, mesh.frames))
            .collect();
        assert!(
            animated.is_empty(),
            "transport frame selection needs animated meshes: {animated:?}"
        );
        let textures =
            openmt2001::scene_assets::transport_textures(&image, &index, &archive, 1280).unwrap();
        let mut source_groups = std::collections::BTreeSet::new();
        for (_, mesh) in catalogue
            .registered_meshes()
            .filter(|(reference, _)| submitted_model(*reference))
        {
            for name in &mesh.texture_names {
                let key = name.rsplit('\\').next().unwrap();
                let record = textures
                    .iter()
                    .find(|texture| {
                        texture.name.as_ref().is_some_and(|name| {
                            name.as_bytes()
                                .get(..key.len())
                                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
                        })
                    })
                    .unwrap();
                source_groups.insert(record.group);
            }
        }
        assert!(source_groups.is_subset(&[0, 4, 6, 9, 10].into()));
        let resources = Resources::new(&catalogue, &image, &index, &archive).unwrap();
        // 44f0b0's 14 transport models and 44e8c0's seven crane models.
        assert_eq!(resources.models.len(), 21);
        let rope = &resources.models[&transport::CRANE_ROPE];
        assert_eq!(
            resources
                .rope_sources
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            rope.parts
                .iter()
                .map(|part| part.vertices.len())
                .collect::<Vec<_>>()
        );
        assert!(!resources.surfaces.is_empty());
        // Derive ship coverage from the actual scheduler table, independently
        // of the renderer admission list. Its fourth entry is the crash model.
        let ships = std::array::from_fn::<_, 4, _>(|i| {
            u32::from_le_bytes(
                image
                    .at(0x539d50 + i as u32 * 4, 4)
                    .unwrap()
                    .try_into()
                    .unwrap(),
            )
        });
        assert_eq!(ships[3], 0x687830);
        for reference in [0x6887e0, 0x688880, 0x688db0].into_iter().chain(ships) {
            assert!(resources.models.get(&reference).is_some());
            assert!(
                resources.models[&reference]
                    .parts
                    .iter()
                    .any(|part| !part.vertices.is_empty())
            );
        }
    }

    /// Harbour crane capture in the original city: base only, mid-sequence
    /// with each cargo, and the hook lowered near the end of the sequence.
    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original city assets and GPU capture path"]
    fn captures_harbour_crane_in_original_city() {
        use openmt2001::render_scene::{self, OriginalAssets, Request, Source};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let build_file = read("BUILD_FILE");
        let map = read("MAP");
        let suncols = read("SUNCOLS");
        let models = transport::Models::from_original(&image, &index, &archive).unwrap();
        let resources = Resources::new(&models, &image, &index, &archive).unwrap();
        // Look at the hook from the harbour side at each sequence tick.
        let camera = |tick| {
            let hook = models
                .locator_matrix(transport::CRANE_HOOK_LOCATOR, tick)
                .unwrap();
            openmt2001::flyby::CameraSample {
                eye: [hook[9] + 55., hook[10] + 15., hook[11] + 55.],
                target: [hook[9], hook[10] - 10., hook[11]],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            }
        };
        let city = render_scene::assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &exe,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(12),
            camera: Some(camera(1)),
            width: crate::frame_target::LOGICAL_SIZE[0],
            height: crate::frame_target::LOGICAL_SIZE[1],
            animated: true,
        })
        .unwrap();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        let out = openmt2001::fixtures::scratch("harbour-crane");
        let mut transport = openmt2001::traffic::scene::Scene::fresh(&image, [0; 3]).unwrap();
        for (name, tick, active, cargo) in [
            ("base-only", 1, 0, 0),
            ("mid-sequence-crate", 800, 1, 0),
            ("mid-sequence-elephant", 800, 1, 1),
            ("mid-sequence-shark", 800, 1, 2),
            ("late-sequence-crate", 1400, 1, 0),
        ] {
            transport.hourly.model_choice = 1;
            transport.hourly.variant = cargo;
            transport.environment.sequence_tick = tick;
            transport.environment.sequence_active = active;
            let mut auxiliaries = Vec::new();
            transport
                .crane_frame(&models, [0; 284], |auxiliary| {
                    auxiliaries.push(*auxiliary);
                    Ok(())
                })
                .unwrap();
            assert_eq!(auxiliaries.len(), 4 + usize::from(active));
            let mut layer = Layer::from_parts(
                &suncols,
                12,
                &resources,
                auxiliaries,
                transport.environment.rope.positions.clone(),
            )
            .unwrap();
            let mut scene = city.clone();
            layer.attach(&mut scene);
            scene.reframe(camera(tick)).unwrap();
            let range = layer.reframe(&mut scene, camera(tick), 35).unwrap();
            let drawn: usize = scene.draws[range].iter().map(|d| d.vertices.len()).sum();
            assert!(drawn > 0, "{name}: no crane vertices in view");
            let prepared = renderer
                .prepare(
                    &scene
                        .draws
                        .iter()
                        .map(OwnedDraw::borrowed)
                        .collect::<Vec<_>>(),
                    scene.camera,
                    scene.fog,
                )
                .unwrap();
            let path = out.join(format!("{name}.png"));
            crate::capture_test::capture_prepared(
                &renderer,
                &scene,
                &prepared,
                &path.to_string_lossy(),
            );
            eprintln!("{name}: {drawn} crane vertices, {}", path.display());
        }
    }
}
