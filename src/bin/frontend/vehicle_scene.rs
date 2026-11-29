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
        })
    }
}

pub struct Layer {
    records: Box<[[u8; 208]; 200]>,
    auxiliaries: Vec<[u8; 284]>,
    definitions: Vec<Option<[u8; 116]>>,
    models: Arc<Vec<Option<Model>>>,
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
        // Empty material pages still need an uploadable initial vertex buffer.
        // The first reframe below replaces these placeholders before drawing.
        for surface in &mut self.surfaces {
            surface.vertices.resize(3, [0.; 8]);
            surface.specular.as_mut().unwrap().resize(3, [0.; 3]);
        }
        self.range = scene.draws.len()..scene.draws.len() + self.surfaces.len();
        scene.draws.append(&mut self.surfaces);
    }

    /// 500220's descriptor narrow phase, gated by the same active/height/LOD
    /// policy as 44d4b0's visible vehicles. Preserve the auxiliary instance ID.
    pub fn pick(
        &self,
        sample: openmt2001::flyby::CameraSample,
        detail: u32,
        scale: f32,
        world_size: [f32; 2],
        point: [i32; 2],
        nearest: &mut f32,
    ) -> Result<Option<usize>, String> {
        let policy = Policy::from_detail(detail, scale)?.distances;
        let [near, _] = camera::city_clip(sample.eye[1])?;
        if near >= policy.far_distance {
            return Ok(None);
        }
        let projection = QueryProjection::new(
            world_size[0],
            world_size[1],
            sample.vertical_fov,
            near,
            policy.far_distance,
        )?;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let mut hit = None;
        for (id, auxiliary) in self.auxiliaries.iter().enumerate() {
            let vehicle = u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
            let y = f32::from_le_bytes(auxiliary[8..12].try_into().unwrap());
            if self
                .records
                .get(vehicle)
                .ok_or("road auxiliary vehicle outside pool")?[0x14]
                == 0
                || !visible_height(y)
            {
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
            let model = self
                .models
                .get(slot * 2)
                .and_then(Option::as_ref)
                .ok_or("active road model absent")?;
            let definition = self.definitions[slot]
                .as_ref()
                .ok_or("active road model absent")?;
            if policy
                .initial_pose(auxiliary, definition, model.flags, view, &projection)?
                .is_none()
            {
                continue;
            }
            let object_view = crate::people_scene::object_view(
                view,
                crate::people_scene::object_matrix(auxiliary)?,
            );
            let d = |at| f32::from_le_bytes(definition[at..at + 4].try_into().unwrap());
            let bounds = std::array::from_fn(|i| {
                camera::transform_scene_point(
                    object_view,
                    [d(i * 12), d(i * 12 + 4), d(i * 12 + 8)],
                )
            });
            let center = camera::transform_scene_point(object_view, [d(96), d(100), d(104)]);
            if projection.query(&bounds, center, d(112), point, nearest)? {
                hit = Some(id);
            }
        }
        Ok(hit)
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
        }
        let policy = Policy::from_detail(detail, draw_distance_scale)?.distances;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let [near, _] = camera::city_clip(sample.eye[1])?;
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
        for auxiliary in &self.auxiliaries {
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
        }
        Ok(())
    }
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
            suncolors: openmt2001::lighting::SunColors::parse(&synthetic_suncols()).unwrap(),
            surfaces: vec![],
            range: 0..1,
            signal_lanes: vec![],
        }
    }

    #[test]
    fn road_drawing_and_picking_use_normal_mesh_flags_at_depth_boundaries() {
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
                    assert_eq!(
                        layer
                            .pick(sample, 0, scale, [1280., 960.], [640, 480], &mut 1_000_000.)
                            .unwrap(),
                        visible.then_some(0),
                        "{context}",
                    );
                }
            }
            layer.auxiliaries[0][12..16].copy_from_slice(&100_f32.to_le_bytes());
            layer.auxiliaries[0][0xb8] = 0;
            layer
                .fill(&mut draws, sample, 0, 1., &light, [1280., 960.])
                .unwrap();
            assert!(draws[0].vertices.is_empty());
            assert_eq!(
                layer
                    .pick(sample, 0, 1., [1280., 960.], [640, 480], &mut 1_000_000.)
                    .unwrap(),
                None
            );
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
                parts: vec![crate::object_scene::Part {
                    page: 0,
                    vertices: vec![[1., 20., 3., 0., 0., 0., 0.25, 0.75]; 3],
                    normals: vec![[0., 0., 1.]; 3],
                }],
            })]),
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
        let sample = openmt2001::flyby::CameraSample {
            eye: [110., 2., 30.],
            target: [10., 2., 30.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        assert_eq!(
            layer
                .pick(sample, 50, 1., [1280., 960.], [640, 480], &mut 1_000_000.)
                .unwrap(),
            Some(0)
        );
        assert_eq!(
            layer
                .pick(sample, 50, 1., [1280., 960.], [640, 480], &mut 1.)
                .unwrap(),
            None
        );
        layer.records[0][0x14] = 0;
        assert_eq!(
            layer
                .pick(sample, 50, 1., [1280., 960.], [640, 480], &mut 1_000_000.)
                .unwrap(),
            None
        );
        layer.records[0][0x14] = 1;
        layer.auxiliaries[0][8..12].copy_from_slice(&(-2_f32).to_le_bytes());
        assert_eq!(
            layer
                .pick(sample, 50, 1., [1280., 960.], [640, 480], &mut 1_000_000.)
                .unwrap(),
            None
        );
        layer.auxiliaries[0][8..12].copy_from_slice(&2_f32.to_le_bytes());
        // The vertical FOV is fixed, so a 16:9 viewport moves the same pick
        // region right by half the added width. A 4:3 pick would not move it.
        let wide = crate::frame_target::world_logical_size(
            [1920, 1080],
            crate::render_settings::FrameLayout::Stretch,
        );
        let region = |size: [f32; 2]| -> Vec<i32> {
            (0..size[0] as i32)
                .filter(|&x| {
                    layer
                        .pick(sample, 50, 1., size, [x, 480], &mut 1_000_000.)
                        .unwrap()
                        == Some(0)
                })
                .collect()
        };
        let (narrow, shifted) = (region([1280., 960.]), region(wide));
        assert!(narrow[0] > 0, "the region must not be clipped at the edge");
        let offset = ((wide[0] - 1280.) / 2.).round() as i32;
        assert!((shifted[0] - narrow[0] - offset).abs() <= 1);
        assert!((shifted[shifted.len() - 1] - narrow[narrow.len() - 1] - offset).abs() <= 1);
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
