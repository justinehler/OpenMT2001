//! Road vehicles from the retained 44d340 projection and group-4 model catalogue.
use crate::{object_scene::Model, people_scene::DrawingDistances};
use openmt2001::{camera, picking::QueryProjection, render_scene::OwnedDraw};
use std::{ops::Range, sync::Arc};

struct Policy {
    distances: DrawingDistances,
}

impl Policy {
    /// Road-vehicle setup 00452630, separate from the resident distances.
    fn from_detail(detail: u32, draw_distance_scale: f32) -> Result<Self, String> {
        let factor = f64::from(crate::people_scene::Policy::distance_factor(detail)?);
        // Both arguments are stored as f32 before 004e0b20 converts them.
        // The far expression uses the first store before its integer conversion.
        let first = (200. * factor + 200.) as f32;
        let far = (500. * factor + f64::from(first) + 300.) as f32;
        Ok(Self {
            distances: DrawingDistances {
                lod_distance: first.trunc(),
                far_distance: camera::scale_draw_distance(far.trunc(), draw_distance_scale),
            },
        })
    }
}

/// 0044d4b0 requires height + 2 to be strictly positive; NaN is excluded.
fn visible_height(height: f32) -> bool {
    f64::from(height) + 2. > 0.
}

/// One session's original vehicle textures and both catalogue LODs.
pub struct Resources {
    surfaces: Vec<OwnedDraw>,
    models: Arc<Vec<Option<Model>>>,
    light_tiers: Option<[u8; 16]>,
}

impl Resources {
    pub fn new(
        session: &openmt2001::session::Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        Self::from_models(&session.vehicle_models, image, index, archive)
    }

    fn from_models(
        vehicle_models: &openmt2001::traffic::road::models::Models<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        use openmt2001::{render::SurfaceMode, scene_assets};
        let textures = scene_assets::vehicle_textures(image, index, archive, 1280)?;
        let (pages, regions) = scene_assets::scenery_pages(&textures)?;
        let mut surfaces: Vec<_> = pages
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
        // 004b61a0 selects 00687c80: the lamp/traffic-signal halo page.
        let entry = index
            .find(openmt2001::light_halos::TEXTURES)
            .ok_or("original vehicle light texture set missing")?;
        let textures_bytes = archive
            .get(entry.offset as usize..(entry.offset + entry.length) as usize)
            .ok_or("vehicle light texture set outside archive")?;
        let halos = openmt2001::texture::TextureSet::parse(textures_bytes)
            .map_err(|error| error.to_string())?;
        let texture = halos.textures.get(2).ok_or("vehicle halo page missing")?;
        let mut halo = OwnedDraw::texture_page(
            SurfaceMode::LightHalos,
            texture.width,
            texture.height,
            texture.texels.into(),
        );
        halo.diffuse_alpha = Some(Vec::new());
        surfaces.push(halo);
        let mut models = Vec::with_capacity(87 * 2);
        for slot in 0..87 {
            for lod in [false, true] {
                let Some(source) = vehicle_models.source(slot, lod) else {
                    models.push(None);
                    continue;
                };
                models.push(Some(Model::from_mesh(source, &textures, &regions, None)?));
            }
        }
        Ok(Self {
            surfaces,
            models: Arc::new(models),
            light_tiers: image
                .game_data()?
                .get(openmt2001::game_data::presentation::LIGHT_HALOS)
                .ok()
                .map(|v| v.thresholds),
        })
    }
}

pub struct Layer {
    records: Box<[[u8; 208]; 200]>,
    auxiliaries: Vec<[u8; 284]>,
    definitions: Vec<Option<[u8; 116]>>,
    models: Arc<Vec<Option<Model>>>,
    light_tiers: Option<[u8; 16]>,
    suncolors: openmt2001::lighting::SunColors,
    surfaces: Vec<OwnedDraw>,
    range: Range<usize>,
    /// Crossing green/amber masks from the same road tick, for the junction
    /// traffic-light glows (0x44dbe0).
    signal_lanes: Vec<[u8; 32]>,
}

impl Layer {
    #[cfg(any(test, feature = "test-support"))]
    pub fn active_count(&self) -> usize {
        self.auxiliaries
            .iter()
            .filter(|auxiliary| {
                let index = u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
                self.records[index][0x14] != 0
            })
            .count()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn first_active_position(&self) -> Option<[f32; 3]> {
        self.auxiliaries.iter().find_map(|auxiliary| {
            let index = u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
            let y = f32::from_le_bytes(auxiliary[8..12].try_into().unwrap());
            (self.records[index][0x14] != 0 && visible_height(y) && auxiliary[0xb8] & 1 != 0).then(
                || {
                    std::array::from_fn(|axis| {
                        f32::from_le_bytes(
                            auxiliary[4 + axis * 4..8 + axis * 4].try_into().unwrap(),
                        )
                    })
                },
            )
        })
    }

    pub fn from_resources(
        session: &openmt2001::session::Session<'_>,
        suncols: &[u8],
        resources: &Resources,
    ) -> Result<Self, String> {
        let suncolors = openmt2001::lighting::SunColors::parse(suncols)?;
        suncolors.sample(session.world.clock.hour(), 0)?;
        let definitions = (0..87)
            .map(|slot| session.vehicle_models.definition(slot).copied())
            .collect();
        Ok(Self {
            records: session.road_traffic.records.clone(),
            auxiliaries: session.road_traffic.auxiliaries.slots()
                [..session.road_traffic.auxiliaries.used()]
                .to_vec(),
            definitions,
            models: Arc::clone(&resources.models),
            light_tiers: resources.light_tiers,
            suncolors,
            surfaces: resources.surfaces.clone(),
            range: 0..0,
            signal_lanes: session.world.road_network.lanes.clone(),
        })
    }

    pub fn signal_lanes(&self) -> &[[u8; 32]] {
        &self.signal_lanes
    }

    pub fn replace_attachment(&mut self, previous: &Self) -> Result<(), String> {
        if self.surfaces.len() != previous.range.len() {
            return Err("road material registry changed within a session".into());
        }
        self.range = previous.range.clone();
        self.surfaces.clear();
        Ok(())
    }

    pub fn attach(&mut self, scene: &mut openmt2001::render_scene::Scene) {
        self.attach_draws(&mut scene.draws);
    }

    fn attach_draws(&mut self, draws: &mut Vec<OwnedDraw>) {
        // Empty material pages still need an uploadable initial vertex buffer.
        // The first reframe below replaces these placeholders before drawing.
        for surface in &mut self.surfaces {
            surface.vertices.resize(3, [0.; 8]);
            if let Some(specular) = &mut surface.specular {
                specular.resize(3, [0.; 3]);
            }
            if let Some(alpha) = &mut surface.diffuse_alpha {
                alpha.resize(3, 0);
            }
        }
        self.range = draws.len()..draws.len() + self.surfaces.len();
        draws.append(&mut self.surfaces);
    }

    pub fn reframe(
        &self,
        scene: &mut openmt2001::render_scene::Scene,
        sample: openmt2001::flyby::CameraSample,
        detail: u32,
    ) -> Result<Range<usize>, String> {
        let draw_distance_scale = scene.draw_distance_scale();
        let world_size = scene.world_size;
        let time = scene
            .daylight_time()
            .ok_or("moving layer needs original scene daylight")?;
        let light = self.suncolors.sample(time.0, time.1)?;
        let draws = scene
            .draws
            .get_mut(self.range.clone())
            .ok_or("road layer is not attached")?;
        self.fill(
            draws,
            sample,
            detail,
            draw_distance_scale,
            &light,
            world_size,
        )?;
        Ok(self.range.clone())
    }

    fn fill(
        &self,
        draws: &mut [OwnedDraw],
        sample: openmt2001::flyby::CameraSample,
        detail: u32,
        draw_distance_scale: f32,
        light: &openmt2001::lighting::SceneLight,
        world_size: [f32; 2],
    ) -> Result<(), String> {
        let palette = openmt2001::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        for draw in draws.iter_mut() {
            draw.vertices.clear();
            draw.specular.as_mut().unwrap().clear();
            if let Some(alpha) = &mut draw.diffuse_alpha {
                alpha.clear();
            }
        }
        let policy = Policy::from_detail(detail, draw_distance_scale)?.distances;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let [near, far] = camera::city_clip(sample.eye[1])?;
        let halo_draw = draws.last_mut().ok_or("vehicle halo draw missing")?;
        halo_draw.view_projection = Some(camera::projection_for_size(
            sample.vertical_fov,
            near,
            far,
            world_size,
            [0., 1., 0., 1.],
        )?);
        let halo_view = glam::Mat4::from_cols_array(&camera::view_with_up(
            sample.eye,
            sample.target,
            sample.up,
        ));
        if near >= policy.far_distance {
            return Ok(());
        }
        let projection = QueryProjection::new(
            world_size[0],
            world_size[1],
            sample.vertical_fov,
            near,
            policy.far_distance,
        )?;
        let color = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        for (index, auxiliary) in self.auxiliaries.iter().enumerate() {
            let vehicle = u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
            if self
                .records
                .get(vehicle)
                .ok_or("road auxiliary vehicle outside pool")?[0x14]
                == 0
            {
                continue;
            }
            let y = f32::from_le_bytes(auxiliary[8..12].try_into().unwrap());
            if !visible_height(y) {
                continue;
            }
            let handle = u32::from_le_bytes(auxiliary[..4].try_into().unwrap());
            let offset = handle
                .checked_sub(0x689080)
                .ok_or("road model below catalogue")?;
            if offset % 16 != 0 || offset / 16 >= 87 {
                return Err("road model outside catalogue".into());
            }
            let slot = (offset / 16) as usize;
            let definition = self.definitions[slot]
                .as_ref()
                .ok_or("active road model absent")?;
            // 0x4e0b50 reads the normal model flags before choosing a LOD.
            let normal = self
                .models
                .get(slot * 2)
                .and_then(Option::as_ref)
                .ok_or("active road model absent")?;
            let Some(lod) =
                policy.initial_pose(auxiliary, definition, normal.flags, view, &projection)?
            else {
                continue;
            };
            let model = self.models[slot * 2 + lod]
                .as_ref()
                .ok_or("visible road model LOD absent")?;
            let matrix = crate::people_scene::object_matrix(auxiliary)?;
            let transform = crate::people_scene::transform(auxiliary)?;
            let sun = crate::people_scene::sunlight(matrix, light.direction);
            // 004b3a37 enables specular before 0044d4b0 submits road vehicles.
            // 004f2390 uses the descriptor position (+4), in world coordinates,
            // then transforms both eye direction and sunlight into object space.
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
            // 004b61a0 indexes the descriptor pool, not the traffic record ID.
            // Body submission above supplies the original visibility and LOD gate.
            if light.night_threshold != 255
                && self
                    .light_tiers
                    .is_some_and(|tiers| tiers[index & 15] > light.night_threshold)
            {
                let facing = crate::people_scene::object_view(view, matrix)[8];
                let draw = draws.last_mut().ok_or("vehicle halo draw missing")?;
                // The point pass reads the reference's first handle even when
                // body submission chose its second (distant) geometry handle.
                let light_model = self.models[slot * 2]
                    .as_ref()
                    .ok_or("visible road model absent")?;
                for locator in &light_model.locators {
                    if let Some(halo) = vehicle_light(*locator, facing, &transform) {
                        openmt2001::light_halos::push_billboard(draw, halo_view, near, far, halo)?;
                    }
                }
            }
        }
        let halo = draws.last_mut().ok_or("vehicle halo draw missing")?;
        halo.specular
            .as_mut()
            .ok_or("vehicle halo specular buffer missing")?
            .resize(halo.vertices.len(), [0.; 3]);
        Ok(())
    }
}

/// 004b61a0: model kinds 1/2 are front/rear lamps. The collector multiplies
/// their sizes by 3 and applies its depth offset after the camera transform.
fn vehicle_light(
    locator: crate::object_scene::Locator,
    facing: f32,
    transform: &openmt2001::people::PeopleTransform,
) -> Option<openmt2001::light_halos::Halo> {
    use openmt2001::gameplay_values::street;
    let alpha = (f64::from(facing) * 255.).trunc() as i32;
    let (rgb, size) = if alpha > 0 && locator.kind == 1 {
        (
            street::VEHICLE_FRONT_LAMP_RGB,
            street::VEHICLE_FRONT_LAMP_SIZE,
        )
    } else if alpha <= 0 && locator.kind == 2 {
        (
            street::VEHICLE_REAR_LAMP_RGB,
            street::VEHICLE_REAR_LAMP_SIZE,
        )
    } else {
        return None;
    };
    Some(openmt2001::light_halos::Halo {
        position: transform.position(locator.position),
        threshold: 0,
        radius: size * street::VEHICLE_LAMP_RADIUS_SCALE,
        depth_offset: street::VEHICLE_LAMP_DEPTH_OFFSET,
        argb: ((alpha.unsigned_abs() & 255) << 24) | rgb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_suncols() -> Vec<u8> {
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&384_u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177_u16.to_le_bytes());
        tga[16..18].copy_from_slice(&[32, 8]);
        let markers = 18 + (177 - 97) * 384 * 4;
        tga[markers] = 64;
        tga[markers + 4] = 192;
        tga
    }

    fn locator_model() -> Model {
        let mut bytes = vec![0; 164];
        bytes[4..6].copy_from_slice(&1_u16.to_le_bytes());
        bytes[12..16].copy_from_slice(&3_u32.to_le_bytes());
        // Deliberately asymmetric front/rear positions from a synthetic car.
        for (position, kind) in [([2_f32, 3., 6.], 1_u32), ([-2., 3., -7.], 2), ([0.; 3], 9)] {
            for value in position.into_iter().chain([0.; 3]) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&kind.to_le_bytes());
        }
        let mesh = openmt2001::mesh::CachedMesh::parse(&bytes).unwrap();
        Model::from_mesh(&mesh, &[], &[], Some(0)).unwrap()
    }

    #[test]
    fn vehicle_locator_kinds_facing_alpha_and_transformed_offsets() {
        let model = locator_model();
        assert_eq!(model.locators.len(), 3);
        let transform = openmt2001::people::PeopleTransform {
            matrix: [[0., 0., 1.], [0., 1., 0.], [1., 0., 0.], [10., 2., 30.]],
            translation_only: false,
        };
        use openmt2001::gameplay_values::street;
        let front = vehicle_light(model.locators[0], 0.55, &transform).unwrap();
        assert_eq!(front.position, [16., 5., 32.]);
        assert_eq!(front.argb, 0x8c00_0000 | street::VEHICLE_FRONT_LAMP_RGB);
        assert_eq!(
            (front.radius, front.depth_offset),
            (
                street::VEHICLE_FRONT_LAMP_SIZE * street::VEHICLE_LAMP_RADIUS_SCALE,
                street::VEHICLE_LAMP_DEPTH_OFFSET,
            )
        );
        let rear = vehicle_light(model.locators[1], -0.55, &transform).unwrap();
        assert_eq!(rear.position, [3., 5., 28.]);
        assert_eq!(rear.argb, 0x8c00_0000 | street::VEHICLE_REAR_LAMP_RGB);
        assert_eq!(
            (rear.radius, rear.depth_offset),
            (
                street::VEHICLE_REAR_LAMP_SIZE * street::VEHICLE_LAMP_RADIUS_SCALE,
                street::VEHICLE_LAMP_DEPTH_OFFSET,
            )
        );
        assert!(vehicle_light(model.locators[0], -0.55, &transform).is_none());
        assert!(vehicle_light(model.locators[1], 0.55, &transform).is_none());
        assert!(vehicle_light(model.locators[2], 0.55, &transform).is_none());
        // The native integer alpha branch admits zero-alpha rear points.
        assert_eq!(
            vehicle_light(model.locators[1], 0.001, &transform)
                .unwrap()
                .argb,
            street::VEHICLE_REAR_LAMP_RGB
        );
    }

    #[test]
    fn road_lights_follow_daylight_pool_tiers_visibility_and_detail_distance() {
        use openmt2001::{lighting, render::SurfaceMode};
        let mut auxiliary = [0; 284];
        auxiliary[..4].copy_from_slice(&0x689080_u32.to_le_bytes());
        // Descriptor slot 0 intentionally refers to traffic record 17.
        auxiliary[0x38..0x3c].copy_from_slice(&17_u32.to_le_bytes());
        auxiliary[0xb8] = 1;
        for (at, value) in [
            (4, 10_f32),
            (8, 2.),
            (12, 30.),
            (0x1c, 1.),
            (0x20, 1.),
            (0x24, 1.),
        ] {
            auxiliary[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut definition = [0; 116];
        for corner in 0..8 {
            for axis in 0..3 {
                let value = if corner & (1 << axis) == 0 {
                    -10_f32
                } else {
                    10.
                };
                let at = corner * 12 + axis * 4;
                definition[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        definition[112..].copy_from_slice(&18_f32.to_le_bytes());
        let mut records: Box<[[u8; 208]; 200]> =
            vec![[0; 208]; 200].into_boxed_slice().try_into().unwrap();
        records[17][0x14] = 1;
        let mut layer = Layer {
            records,
            auxiliaries: vec![auxiliary],
            definitions: vec![Some(definition)],
            models: Arc::new(vec![
                Some(locator_model()),
                Some(Model {
                    flags: 0,
                    parts: vec![],
                    locators: vec![],
                }),
            ]),
            light_tiers: Some([100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            suncolors: lighting::SunColors::parse(&synthetic_suncols()).unwrap(),
            surfaces: vec![],
            range: 0..2,
            signal_lanes: vec![],
        };
        let mut halo = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        halo.diffuse_alpha = Some(Vec::new());
        let mut draws = vec![
            OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, vec![255; 4].into()),
            halo,
        ];
        let mut light = lighting::SceneLight {
            direction: [0., 1., 0.],
            diffuse: 0xffffff,
            ambient: 0,
            scale: 1.,
            night_threshold: 0,
            fog: lighting::SceneFog {
                color: 0,
                start_fraction: 0.,
                range_fraction: 1.,
            },
        };
        let sample = openmt2001::flyby::CameraSample {
            eye: [10., 2., -70.],
            target: [10., 2., 30.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        for (threshold, expected) in [(0, 6), (99, 6), (100, 0), (255, 0), (0, 6)] {
            light.night_threshold = threshold;
            layer
                .fill(&mut draws, sample, 0, 1., &light, [1280., 960.])
                .unwrap();
            let halo = &draws[1];
            assert_eq!(halo.vertices.len(), expected, "threshold {threshold}");
            assert_eq!(halo.diffuse_alpha.as_ref().unwrap().len(), expected);
            assert_eq!(halo.specular.as_ref().unwrap().len(), expected);
            if expected != 0 {
                // Front locator [2,3,6] becomes world [12,5,24], then eye space.
                assert_eq!(halo.vertices[0], [-1., 0., 93.3, 1., 1., 1., 0., 1.]);
                assert_eq!(halo.diffuse_alpha.as_ref().unwrap(), &[255; 6]);
                assert!(halo.view_projection.is_some());
            }
        }
        let rear = openmt2001::flyby::CameraSample {
            eye: [10., 2., 130.],
            ..sample
        };
        layer
            .fill(&mut draws, rear, 0, 1., &light, [1280., 960.])
            .unwrap();
        assert_eq!(draws[1].vertices.len(), 6);
        assert!(draws[1].vertices.iter().all(|v| v[3..6] == [1., 0., 0.]));
        // Low detail's far gate is 500; high detail extends it to 1550.
        let distant = openmt2001::flyby::CameraSample {
            eye: [10., 2., -670.],
            ..sample
        };
        for (detail, expected) in [(0, 0), (100, 6)] {
            layer
                .fill(&mut draws, distant, detail, 1., &light, [1280., 960.])
                .unwrap();
            assert_eq!(draws[1].vertices.len(), expected, "detail {detail}");
        }
        let tiers = layer.light_tiers.take();
        layer
            .fill(&mut draws, sample, 100, 1., &light, [1280., 960.])
            .unwrap();
        assert!(draws[1].vertices.is_empty());
        layer.light_tiers = tiers;
        layer.auxiliaries[0][0xb8] = 0;
        layer
            .fill(&mut draws, sample, 100, 1., &light, [1280., 960.])
            .unwrap();
        assert!(draws[1].vertices.is_empty());
        layer.auxiliaries[0][0xb8] = 1;
        layer.records[17][0x14] = 0;
        layer
            .fill(&mut draws, sample, 100, 1., &light, [1280., 960.])
            .unwrap();
        assert!(draws[1].vertices.is_empty());
    }

    fn clipping_layer(flags: u32) -> Layer {
        let mut auxiliary = [0; 284];
        auxiliary[..4].copy_from_slice(&0x689080_u32.to_le_bytes());
        auxiliary[0xb8] = 1;
        for at in [0x1c, 0x20, 0x24] {
            auxiliary[at..at + 4].copy_from_slice(&1_f32.to_le_bytes());
        }
        auxiliary[8..12].copy_from_slice(&2_f32.to_le_bytes());
        let mut definition = [0; 116];
        for corner in 0..8 {
            for axis in 0..3 {
                let value = if corner & (1 << axis) == 0 {
                    -4_f32
                } else {
                    4.
                };
                let at = corner * 12 + axis * 4;
                definition[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        definition[112..].copy_from_slice(&7_f32.to_le_bytes());
        let mut records: Box<[[u8; 208]; 200]> =
            vec![[0; 208]; 200].into_boxed_slice().try_into().unwrap();
        records[0][0x14] = 1;
        // Different LOD flags catch consulting the selected LOD's flags instead
        // of the normal model's flags, as required by 0x4e0b50.
        let models = [flags, flags ^ 8]
            .into_iter()
            .enumerate()
            .map(|(lod, flags)| {
                Some(Model {
                    flags,
                    locators: vec![],
                    parts: vec![crate::object_scene::Part {
                        page: 0,
                        vertices: vec![[0., 0., 0., 0., 0., 0., lod as f32, 0.]; 3],
                        normals: vec![[0., 0., 1.]; 3],
                    }],
                })
            })
            .collect();
        Layer {
            records,
            auxiliaries: vec![auxiliary],
            definitions: vec![Some(definition)],
            models: Arc::new(models),
            light_tiers: Some([255; 16]),
            suncolors: openmt2001::lighting::SunColors::parse(&synthetic_suncols()).unwrap(),
            surfaces: vec![],
            range: 0..1,
            signal_lanes: vec![],
        }
    }

    #[test]
    fn attached_vehicle_halo_is_borrowable_before_first_reframe() {
        use openmt2001::render::SurfaceMode;
        let mut layer = clipping_layer(0x1001);
        let mut halo = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        halo.diffuse_alpha = Some(Vec::new());
        layer.surfaces = vec![
            OwnedDraw::texture_page(SurfaceMode::StaticOpaque, 1, 1, vec![255; 4].into()),
            halo,
        ];
        let mut draws = vec![OwnedDraw::texture_page(
            SurfaceMode::StaticOpaque,
            1,
            1,
            vec![255; 4].into(),
        )];
        // City loading attaches the materials, then borrows every draw for
        // renderer preparation before the first vehicle visibility update.
        layer.attach_draws(&mut draws);
        assert_eq!(layer.range, 1..3);
        assert!(layer.surfaces.is_empty());
        for draw in &draws[layer.range.clone()] {
            assert_eq!(draw.borrowed().vertices.len(), 3);
            assert_eq!(draw.specular.as_ref().unwrap().len(), 3);
        }
        assert_eq!(draws[2].diffuse_alpha.as_ref().unwrap().len(), 3);

        let light = layer.suncolors.sample(12, 0).unwrap();
        for depth in [30., 5000., 30.] {
            layer
                .fill(
                    &mut draws[layer.range.clone()],
                    openmt2001::flyby::CameraSample {
                        eye: [0., 2., -depth],
                        target: [0., 2., 0.],
                        up: [0., 1., 0.],
                        vertical_fov: 45.,
                    },
                    100,
                    1.,
                    &light,
                    [640., 480.],
                )
                .unwrap();
            for draw in &draws[layer.range.clone()] {
                let borrowed = draw.borrowed();
                assert_eq!(borrowed.vertices.len(), draw.vertices.len());
                assert_eq!(borrowed.specular.unwrap().len(), draw.vertices.len());
                if let Some(alpha) = borrowed.diffuse_alpha {
                    assert_eq!(alpha.len(), draw.vertices.len());
                }
            }
        }
    }

    #[test]
    fn road_drawing_uses_normal_mesh_flags_at_depth_boundaries() {
        let sample = openmt2001::flyby::CameraSample {
            eye: [0., 2., 0.],
            target: [0., 2., 1.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        let mut draws = vec![OwnedDraw::texture_page(
            openmt2001::render::SurfaceMode::StaticOpaque,
            1,
            1,
            vec![255; 4].into(),
        )];
        let mut halo = OwnedDraw::texture_page(
            openmt2001::render::SurfaceMode::LightHalos,
            1,
            1,
            vec![255; 4].into(),
        );
        halo.diffuse_alpha = Some(Vec::new());
        draws.push(halo);
        for flags in [0x1001, 0x1009] {
            let mut layer = clipping_layer(flags);
            let light = layer.suncolors.sample(12, 0).unwrap();
            for scale in [1_f32, 2.] {
                let far = 500. * scale;
                for (depth, visible, lod) in [
                    (100., true, 0.),
                    (far - 8., true, 1.),
                    (far, flags & 8 == 0, 1.),
                    (far + 0.25, flags & 8 == 0, 1.),
                    (far + 8., false, 1.),
                    (-0.25, flags & 8 == 0, 0.),
                    (-8., false, 0.),
                ] {
                    layer.auxiliaries[0][12..16].copy_from_slice(&depth.to_le_bytes());
                    layer
                        .fill(&mut draws, sample, 0, scale, &light, [1280., 960.])
                        .unwrap();
                    let context = format!("flags {flags:x}, scale {scale}, depth {depth}");
                    assert_eq!(!draws[0].vertices.is_empty(), visible, "{context}");
                    if visible {
                        assert_eq!(draws[0].vertices[0][6], lod, "{context}");
                    }
                }
            }
            layer.auxiliaries[0][12..16].copy_from_slice(&100_f32.to_le_bytes());
            layer.auxiliaries[0][0xb8] = 0;
            layer
                .fill(&mut draws, sample, 0, 1., &light, [1280., 960.])
                .unwrap();
            assert!(draws[0].vertices.is_empty());
        }
    }

    #[test]
    fn road_submission_uses_object_position_and_rotated_eye_and_sun() {
        use openmt2001::{lighting, render::SurfaceMode};
        let mut auxiliary = [0; 284];
        auxiliary[..4].copy_from_slice(&0x689080_u32.to_le_bytes());
        auxiliary[0xb8] = 1;
        for (at, value) in [
            (4, 10_f32),
            (8, 2.),
            (12, 30.),
            (0x14, 90.),
            (0x1c, 1.),
            (0x20, 1.),
            (0x24, 1.),
        ] {
            auxiliary[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut definition = [0; 116];
        for corner in 0..8 {
            for axis in 0..3 {
                let value = if corner & (1 << axis) == 0 {
                    -32_f32
                } else {
                    32.
                };
                let at = corner * 12 + axis * 4;
                definition[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        definition[112..].copy_from_slice(&55_f32.to_le_bytes());
        let mut records: Box<[[u8; 208]; 200]> =
            vec![[0; 208]; 200].into_boxed_slice().try_into().unwrap();
        records[0][0x14] = 1;
        let mut layer = Layer {
            records,
            auxiliaries: vec![auxiliary],
            definitions: vec![Some(definition)],
            models: Arc::new(vec![Some(Model {
                flags: 0x1001,
                locators: vec![],
                parts: vec![crate::object_scene::Part {
                    page: 0,
                    vertices: vec![[1., 20., 3., 0., 0., 0., 0.25, 0.75]; 3],
                    normals: vec![[0., 0., 1.]; 3],
                }],
            })]),
            light_tiers: Some([255; 16]),
            suncolors: lighting::SunColors::parse(&synthetic_suncols()).unwrap(),
            surfaces: vec![],
            range: 0..1,
            signal_lanes: vec![],
        };
        let light = lighting::SceneLight {
            direction: [1., 0., 0.],
            diffuse: 0x808080,
            ambient: 0x202020,
            scale: 1.,
            night_threshold: 0,
            fog: lighting::SceneFog {
                color: 0,
                start_fraction: 0.,
                range_fraction: 1.,
            },
        };
        let mut draws = vec![OwnedDraw::texture_page(
            SurfaceMode::StaticOpaque,
            1,
            1,
            vec![255; 4].into(),
        )];
        let mut halo = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        halo.diffuse_alpha = Some(Vec::new());
        draws.push(halo);
        let sample = openmt2001::flyby::CameraSample {
            eye: [110., 2., 30.],
            target: [10., 2., 30.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        layer
            .fill(&mut draws, sample, 50, 1., &light, [1280., 960.])
            .unwrap();
        assert_eq!(draws[0].vertices.len(), 3);
        assert_eq!(draws[0].vertices[0][3..6], [159. / 255.; 3]);
        assert_eq!(draws[0].vertices[0][6..], [0.25, 0.75]);
        assert_eq!(
            draws[0].specular.as_ref().unwrap(),
            &vec![[128. / 255.; 3]; 3]
        );
        // Move this object across the same eye: its eye direction now opposes
        // the sun. This also catches using the world origin or the vertex
        // position instead of the descriptor's per-object position.
        layer.auxiliaries[0][4..8].copy_from_slice(&210_f32.to_le_bytes());
        let away = openmt2001::flyby::CameraSample {
            target: [210., 2., 30.],
            ..sample
        };
        layer
            .fill(&mut draws, away, 50, 1., &light, [1280., 960.])
            .unwrap();
        assert_eq!(draws[0].vertices.len(), 3);
        assert_eq!(draws[0].vertices[0][3..6], [159. / 255.; 3]);
        assert_eq!(draws[0].specular.as_ref().unwrap(), &vec![[0.; 3]; 3]);
    }

    #[test]
    #[ignore = "requires original vehicle models, executable and halo textures"]
    fn original_vehicle_locator_rows_and_lamp_page_are_retained() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("EXE");
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let models =
            openmt2001::traffic::road::models::Models::from_original(&image, &index, &archive)
                .unwrap();
        let resources = Resources::from_models(&models, &image, &index, &archive).unwrap();
        let mut kinds = [0; 3];
        for slot in 0..87 {
            for lod in [false, true] {
                let Some(source) = models.source(slot, lod) else {
                    continue;
                };
                let model = resources.models[slot * 2 + usize::from(lod)]
                    .as_ref()
                    .unwrap();
                assert_eq!(model.locators.len() * 28, source.opaque_records_28.len());
                for (locator, row) in model
                    .locators
                    .iter()
                    .zip(source.opaque_records_28.as_chunks::<28>().0.iter())
                {
                    assert_eq!(
                        locator.kind,
                        u32::from_le_bytes(row[24..28].try_into().unwrap())
                    );
                    for axis in 0..3 {
                        assert_eq!(
                            locator.position[axis].to_bits(),
                            u32::from_le_bytes(row[axis * 4..axis * 4 + 4].try_into().unwrap())
                        );
                    }
                    if let Some(count) = kinds.get_mut(locator.kind as usize) {
                        *count += 1;
                    }
                }
            }
        }
        assert!(
            kinds[1] > 0 && kinds[2] > 0,
            "original front/rear locators absent"
        );
        let halo = resources.surfaces.last().unwrap();
        assert_eq!(halo.mode, openmt2001::render::SurfaceMode::LightHalos);
        assert!(halo.width > 1 && halo.height > 1);
        assert!(
            halo.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|texel| texel[..3] != [255; 3])
        );
        assert_eq!(
            resources.light_tiers.unwrap().as_slice(),
            image.at(0x545568, 16).unwrap()
        );
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original city assets and GPU capture path"]
    fn captures_road_vehicles_at_midday() {
        use openmt2001::{
            render_scene::{self, OriginalAssets, Request, Source},
            traffic::road::{construction, models, routes, runtime},
        };
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("EXE");
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let board = openmt2001::board::Board::from_v14(&image).unwrap();
        let (roads, segment_count) = board.traffic_roads().unwrap();
        let mut categories = [[0; 380]; 52];
        for (i, row) in categories.iter_mut().enumerate() {
            row[4] = board.category_enabled()[i];
            for (axis, value) in board.category_geometry().centers[i].into_iter().enumerate() {
                let at = 0xe0 + axis * 4;
                row[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        let mut network = construction::RoadNetwork::build(
            &roads,
            segment_count,
            &mut categories,
            52,
            &construction::ConstructionSettings::from_v14(&image).unwrap(),
        )
        .unwrap();
        let table = read("ROAD_ROUTE_TABLE");
        let routes = routes::RoadRoutes::from_bytes(&table, segment_count as u32).unwrap();
        let mut models = models::Models::from_original(&image, &index, &archive).unwrap();
        let resources = Resources::from_models(&models, &image, &index, &archive).unwrap();
        let mut traffic = runtime::RoadTraffic::fresh(
            &image,
            network.entry_count,
            [1, 2, 3],
            &mut [0; 284],
            0x700000,
            &mut models,
        )
        .unwrap();
        for _ in 0..500 {
            traffic
                .advance(
                    &mut network,
                    &routes,
                    runtime::Tick {
                        hour: 12,
                        era: 3,
                        frequencies: &[[10; 6], [0; 6], [6; 6]],
                        camera: [0.; 3],
                    },
                    &mut models,
                )
                .unwrap();
        }
        traffic.project(&mut network, 0.).unwrap();
        let suncols = read("SUNCOLS");
        let mut layer = Layer {
            records: traffic.records,
            auxiliaries: traffic.auxiliaries.slots()[..traffic.auxiliaries.used()].to_vec(),
            definitions: (0..87)
                .map(|slot| models.definition(slot).copied())
                .collect(),
            models: Arc::clone(&resources.models),
            light_tiers: resources.light_tiers,
            suncolors: openmt2001::lighting::SunColors::parse(&suncols).unwrap(),
            surfaces: resources.surfaces,
            range: 0..0,
            signal_lanes: network.lanes,
        };
        let focus = layer.first_active_position().unwrap();
        let sample = openmt2001::flyby::CameraSample {
            eye: [focus[0] + 6., focus[1] + 12., focus[2] - 8.],
            target: focus,
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        let build_file = read("BUILD_FILE");
        let map = read("MAP");
        let mut scene = render_scene::assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &exe,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(12),
            camera: Some(sample),
            width: 1280,
            height: 960,
            animated: true,
        })
        .unwrap();
        layer.attach(&mut scene);
        let range = layer.reframe(&mut scene, sample, 50).unwrap();
        assert!(
            scene.draws[range.clone()]
                .iter()
                .any(|draw| !draw.vertices.is_empty())
        );
        assert!(scene.draws[range.clone()].iter().any(|draw| {
            draw.specular
                .as_ref()
                .unwrap()
                .iter()
                .any(|color| color.iter().any(|&c| c > 0.))
        }));
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        let out = openmt2001::fixtures::scratch("road-specular");
        crate::capture_test::capture(
            &renderer,
            None,
            &scene,
            out.join("midday-specular.png").to_str().unwrap(),
        );
        // Rebuild only the comparison's secondary words with the former plain
        // diffuse path. Keep the same geometry, time, camera and palette.
        let light = layer.suncolors.sample(12, 0).unwrap();
        let palette = openmt2001::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        let distances = Policy::from_detail(50, 1.).unwrap().distances;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let near = camera::city_clip(sample.eye[1]).unwrap()[0];
        let projection = QueryProjection::new(
            crate::frame_target::LOGICAL_SIZE[0] as f32,
            crate::frame_target::LOGICAL_SIZE[1] as f32,
            sample.vertical_fov,
            near,
            distances.far_distance,
        )
        .unwrap();
        let mut secondary = vec![Vec::new(); range.len()];
        for auxiliary in &layer.auxiliaries {
            let vehicle = u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
            let y = f32::from_le_bytes(auxiliary[8..12].try_into().unwrap());
            if layer.records[vehicle][0x14] == 0 || !visible_height(y) {
                continue;
            }
            let handle = u32::from_le_bytes(auxiliary[..4].try_into().unwrap());
            let slot = ((handle - 0x689080) / 16) as usize;
            let Some(lod) = distances
                .initial_pose(
                    auxiliary,
                    layer.definitions[slot].as_ref().unwrap(),
                    layer.models[slot * 2].as_ref().unwrap().flags,
                    view,
                    &projection,
                )
                .unwrap()
            else {
                continue;
            };
            let sun = crate::people_scene::sunlight(
                crate::people_scene::object_matrix(auxiliary).unwrap(),
                light.direction,
            );
            for part in &layer.models[slot * 2 + lod].as_ref().unwrap().parts {
                for &normal in &part.normals {
                    let color = palette.shade_static(normal, sun).unwrap()[1];
                    secondary[part.page]
                        .push([16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.));
                }
            }
        }
        let mut highlighted = 0;
        for (draw, colors) in scene.draws[range].iter_mut().zip(secondary) {
            assert_eq!(draw.vertices.len(), colors.len());
            highlighted += draw
                .specular
                .as_ref()
                .unwrap()
                .iter()
                .zip(&colors)
                .filter(|(actual, plain)| actual != plain)
                .count();
            draw.specular = Some(colors);
        }
        assert!(highlighted > 0, "no car vertices gained a midday highlight");
        eprintln!("midday road capture: focus {focus:?}, {highlighted} highlighted vertices");
        crate::capture_test::capture(
            &renderer,
            None,
            &scene,
            out.join("midday-plain.png").to_str().unwrap(),
        );
    }

    #[test]
    fn draw_distance_scale_preserves_original_and_lod() {
        for detail in 0..=100 {
            let factor = f64::from(crate::people_scene::Policy::distance_factor(detail).unwrap());
            let first = (200. * factor + 200.) as f32;
            let lod = first.trunc();
            let far = ((500. * factor + f64::from(first) + 300.) as f32).trunc();
            for scale in [1., 1.5, 2.] {
                let actual = Policy::from_detail(detail, scale).unwrap().distances;
                assert_eq!(
                    actual.lod_distance.to_bits(),
                    lod.to_bits(),
                    "LOD at {detail}/{scale}"
                );
                let expected_far = if scale == 1. { far } else { far * scale };
                assert_eq!(
                    actual.far_distance.to_bits(),
                    expected_far.to_bits(),
                    "far at {detail}/{scale}"
                );
            }
        }
    }

    #[test]
    fn road_vehicle_drawing_distances() {
        for (detail, expected) in [(0, [200., 500.]), (50, [300., 850.]), (100, [500., 1550.])] {
            let distances = Policy::from_detail(detail, 1.).unwrap().distances;
            assert_eq!([distances.lod_distance, distances.far_distance], expected);
        }
    }

    #[test]
    fn road_vehicle_distances_store_floats_before_conversion() {
        // At 1%, truncating the extended expressions before their f32 stores
        // would produce 201 and 506 rather than 202 and 507.
        let distances = Policy::from_detail(1, 1.).unwrap().distances;
        assert_eq!(
            [distances.lod_distance, distances.far_distance],
            [202., 507.]
        );
    }

    #[test]
    fn hidden_height_boundary_is_strict() {
        assert!(!visible_height(f32::from_bits((-2_f32).to_bits() + 1)));
        assert!(!visible_height(-2.));
        assert!(visible_height(f32::from_bits((-2_f32).to_bits() - 1)));
        assert!(!visible_height(f32::NAN));
    }
}
