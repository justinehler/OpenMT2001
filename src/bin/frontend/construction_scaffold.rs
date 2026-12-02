//! Original 4b0cb0 construction scaffold draw, separate from the growing facade.
use crate::object_scene::Model;
use openmt2001::{
    archive::ArchiveIndex,
    game_data::presentation::SCAFFOLD_MODELS,
    lighting::{Palette, SunColors},
    mesh::CachedMesh,
    pe::PeImage,
    render::SurfaceMode,
    render_scene::{ModelDetailLighting, OwnedDraw, Scene},
    scene_assets,
};
use std::{collections::BTreeMap, sync::Arc};

// 4bdc2e..4bdd05 registers these twelve references. Two paths deliberately
// occur twice in the native table, once for a different edge orientation.
const MAX_FRAME: usize = 24;

pub struct Resources {
    surfaces: Vec<OwnedDraw>,
    models: Vec<Arc<Vec<Model>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Instance {
    model: usize,
    frame: usize,
    position: [f32; 3],
    yaw: f32,
}

fn word(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(row[at..at + 4].try_into().unwrap())
}

fn submitted(record: &[u32; 7]) -> bool {
    matches!((record[2], record[3]), (1, 0..=1 | 3) | (2, 0..=2))
}

pub fn has_active(pending: &openmt2001::pending_world::State) -> bool {
    pending.records.iter().any(submitted)
}

impl Resources {
    pub fn new(image: &PeImage<'_>, index: &ArchiveIndex, archive: &[u8]) -> Result<Self, String> {
        let textures = scene_assets::scenery_textures(image, index, archive, 1280)?;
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
        let paths = &image
            .game_data()?
            .get(SCAFFOLD_MODELS)
            .map_err(|error| error.to_string())?
            .paths;
        let mut distinct = BTreeMap::<&str, Arc<Vec<Model>>>::new();
        let mut models = Vec::with_capacity(paths.len());
        for path in paths {
            if let Some(existing) = distinct.get(path.as_str()) {
                models.push(Arc::clone(existing));
                continue;
            }
            let entry = index.find(path).ok_or("original scaffold model absent")?;
            let data = archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or("original scaffold model exceeds archive")?;
            let mesh = CachedMesh::parse(data)?;
            if mesh.frames <= MAX_FRAME {
                return Err(
                    "original scaffold animation shorter than native 25-frame range".into(),
                );
            }
            let frames = (0..=MAX_FRAME)
                .map(|frame| Model::from_mesh_frame(&mesh, &textures, &regions, None, frame))
                .collect::<Result<Vec<_>, _>>()?;
            let frames = Arc::new(frames);
            distinct.insert(path, Arc::clone(&frames));
            models.push(frames);
        }
        Ok(Self { surfaces, models })
    }

    /// Append a stable page layout on every live snapshot after first use.
    /// Cached city draws remain untouched while pending records change.
    pub fn append(
        &self,
        scene: &mut Scene,
        pending: &openmt2001::pending_world::State,
        buildings: &[[u8; 0x394]],
        suncols: &[u8],
        hour: u32,
    ) -> Result<std::ops::Range<usize>, String> {
        let light = SunColors::parse(suncols)?.sample(hour, 0)?;
        let palette = Palette::new(light.diffuse, light.ambient, light.diffuse, 0, light.scale);
        let mut draws = self.surfaces.clone();
        let mut lighting = Vec::new();
        let color = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        for record in pending.records.iter().filter(|record| submitted(record)) {
            let building = buildings
                .get(record[1] as usize)
                .ok_or("scaffold pending building leaves runtime pool")?;
            for instance in instances(building, record[4])? {
                let model = &self.models[instance.model][instance.frame];
                let angle =
                    f64::from((f64::from(instance.yaw) * f64::from(0.017453292_f32)) as f32);
                let (sine, cosine) = angle.sin_cos();
                let matrix = [
                    [cosine as f32, 0., sine as f32],
                    [0., 1., 0.],
                    [-(sine as f32), 0., cosine as f32],
                    instance.position,
                ];
                let transform = crate::people_scene::transform_from_matrix(matrix);
                let sunlight = crate::people_scene::sunlight(matrix, light.direction);
                for part in &model.parts {
                    let draw = draws
                        .get_mut(part.page)
                        .ok_or("scaffold texture page absent")?;
                    lighting.push(ModelDetailLighting {
                        draw: part.page,
                        start: draw.vertices.len(),
                        normals: part.normals.clone(),
                        matrix,
                        view_specular: true,
                    });
                    for (vertex, &normal) in part.vertices.iter().zip(&part.normals) {
                        let mut vertex = *vertex;
                        let local = [vertex[0], vertex[1], vertex[2]];
                        vertex[..3].copy_from_slice(&transform.position(local));
                        let shades = palette.shade_static(normal, sunlight)?;
                        vertex[3..6].copy_from_slice(&color(shades[0]));
                        draw.vertices.push(vertex);
                        draw.specular.as_mut().unwrap().push(color(shades[1]));
                    }
                }
            }
        }
        // The retained renderer keeps one GPU buffer per material page. Empty
        // pages use a degenerate triangle, as other dynamic scene layers do.
        for draw in &mut draws {
            if draw.vertices.is_empty() {
                draw.vertices.resize(3, [0.; 8]);
                draw.specular.as_mut().unwrap().resize(3, [0.; 3]);
            }
        }
        scene.vertex_count += draws.iter().map(|draw| draw.vertices.len()).sum::<usize>();
        let start = scene.draws.len();
        scene.draws.extend(draws);
        for span in &mut lighting {
            span.draw += start;
        }
        // 4b3870 enables view lighting around 4b0cb0. Resolve the current
        // retained counter and camera before uploading this new page layout.
        scene.retain_model_detail_lighting(lighting)?;
        Ok(start..scene.draws.len())
    }
}

/// 4b0270: each floor has a perimeter of scaffold pieces. 4b0cb0 admits
/// construction stages 0/1/3 and demolition stages 0/1/2, then passes pending
/// progress (not stage) as the frame source. The native frame is
/// min(24, progress + edge index - floor*25); a negative first frame stops
/// the whole edge loop until its floor begins growing.
fn instances(building: &[u8; 0x394], progress: u32) -> Result<Vec<Instance>, String> {
    let [x0, y0, x1, y1] = [building[4], building[5], building[6], building[7]];
    if x1 < x0 || y1 < y0 || x1 > 6 || y1 > 6 {
        return Err("scaffold lot outside original seven-cell grid".into());
    }
    let width = usize::from(x1 - x0 + 1);
    let depth = usize::from(y1 - y0 + 1);
    let center = [
        f32::from_bits(word(building, 0xc)),
        f32::from_bits(word(building, 0x10)),
    ];
    if !center.iter().all(|v| v.is_finite()) {
        return Err("nonfinite scaffold building center".into());
    }
    let hx = (width as f32 - 1.) * 5.;
    let hz = (depth as f32 - 1.) * 5.;
    let floors = usize::from(building[8]);
    let mut output = Vec::with_capacity((width + depth) * 2 * floors);
    for floor in 0..floors {
        let elevation = 0.5 + floor as f32 * 7.;
        let model_base = usize::from(floor != 0) * 6;
        let remaining = i64::from(progress as i32) - floor as i64 * 25;
        let mut push = |model: usize, segment: usize, position: [f32; 3], yaw: f32| {
            let frame = remaining + segment as i64;
            if frame >= 0 {
                output.push(Instance {
                    model: model_base + model,
                    frame: (frame as usize).min(MAX_FRAME),
                    position,
                    yaw,
                });
            }
        };
        for i in 0..width {
            if remaining + (i as i64) < 0 {
                break;
            }
            let front = if i == 0 {
                if x0 == 0 {
                    1 + usize::from(y0 == 0)
                } else if y0 == 0 {
                    3
                } else {
                    0
                }
            } else if i + 1 == width && depth > 1 {
                if x1 == 6 {
                    3 - usize::from(y0 == 0)
                } else {
                    usize::from(y0 == 0)
                }
            } else {
                4 + usize::from(y0 == 0)
            };
            push(
                front,
                i,
                [center[0] - hx + i as f32 * 10., elevation, center[1] - hz],
                if i + 1 == width && width > 1 && depth > 1 {
                    0.
                } else {
                    -90.
                },
            );
            let back = if i == 0 {
                if x1 == 6 {
                    1 + usize::from(y1 == 6)
                } else if y1 == 6 {
                    3
                } else {
                    0
                }
            } else if i + 1 == width && depth > 1 {
                if x0 == 0 {
                    3 - usize::from(y1 == 6)
                } else {
                    usize::from(y1 == 6)
                }
            } else {
                4 + usize::from(y1 == 6)
            };
            push(
                back,
                i,
                [center[0] + hx - i as f32 * 10., elevation, center[1] + hz],
                if i + 1 == width && width > 1 && depth > 1 {
                    180.
                } else {
                    90.
                },
            );
        }
        for j in 1..depth {
            if remaining + (j as i64) < 0 {
                break;
            }
            if j + 1 == depth && width > 1 {
                continue;
            }
            push(
                4 + usize::from(x0 == 0),
                j,
                [center[0] - hx, elevation, center[1] - hz + j as f32 * 10.],
                180.,
            );
            push(
                4 + usize::from(x1 == 6),
                j,
                [center[0] + hx, elevation, center[1] + hz - j as f32 * 10.],
                0.,
            );
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invented_suncolors() -> Vec<u8> {
        let mut bytes = vec![0; 18 + 400 * 200 * 4];
        bytes[2] = 2;
        bytes[12..14].copy_from_slice(&400u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&200u16.to_le_bytes());
        bytes[16..18].copy_from_slice(&[32, 8]);
        let row = |y: usize, x: usize| 18 + (200 - y) * 400 * 4 + x * 4;
        bytes[row(97, 37)] = 64;
        bytes[row(97, 297)] = 192;
        for i in 0..400 {
            bytes[row(33, i)..row(33, i) + 4].copy_from_slice(&[64, 64, 64, 255]);
            bytes[row(65, i)..row(65, i) + 4].copy_from_slice(&[45, 30, (20 + i % 160) as u8, 255]);
        }
        bytes
    }

    fn camera(eye: [f32; 3]) -> openmt2001::flyby::CameraSample {
        openmt2001::flyby::CameraSample {
            eye,
            target: [0.; 3],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        }
    }

    fn check_retained_lighting(resources: Resources, colors: &[u8]) {
        let first_camera = camera([150., 180., 220.]);
        let mut scene =
            Scene::lighting_test_fixture(SunColors::parse(colors).unwrap(), 8, 0, first_camera)
                .unwrap();
        let mut pending = openmt2001::pending_world::State {
            count: 1,
            ..Default::default()
        };
        pending.records[0] = [0, 0, 1, 0, 25, 0, 0];
        let mut building = [0; 0x394];
        building[4..9].copy_from_slice(&[1, 1, 2, 2, 2]);
        building[0xc..0x10].copy_from_slice(&17_f32.to_le_bytes());
        building[0x10..0x14].copy_from_slice(&23_f32.to_le_bytes());
        let span = resources
            .append(&mut scene, &pending, &[building], colors, 8)
            .unwrap();
        let rgb = |scene: &Scene| {
            scene.draws[span.clone()]
                .iter()
                .flat_map(|draw| {
                    draw.vertices
                        .iter()
                        .map(|vertex| [vertex[3], vertex[4], vertex[5]])
                })
                .collect::<Vec<_>>()
        };
        let before = rgb(&scene);
        let changed = scene.advance_daylight(8, 512, first_camera).unwrap();
        assert!(
            changed.iter().any(|index| span.contains(index)),
            "scaffold must retain daylight spans"
        );
        assert_ne!(
            before,
            rgb(&scene),
            "within-hour scaffold colors must advance"
        );
        let changed = scene.reframe(camera([-150., 180., -220.])).unwrap();
        assert!(
            changed.iter().any(|index| span.contains(index)),
            "camera-only updates must shade scaffold highlights"
        );
        assert!(
            scene.draws[span]
                .iter()
                .flat_map(|draw| &draw.vertices)
                .flatten()
                .all(|value| value.is_finite())
        );
    }

    #[test]
    fn scaffold_retains_within_hour_and_view_lighting() {
        let frames = Arc::new(
            (0..32)
                .map(|_| Model {
                    flags: 0,
                    parts: vec![crate::object_scene::Part {
                        page: 0,
                        vertices: [[0., 0., 0.], [0., 0., 3.], [2., 0., 0.]]
                            .map(|position| {
                                [position[0], position[1], position[2], 1., 1., 1., 0., 0.]
                            })
                            .to_vec(),
                        normals: vec![[0., 1., 0.]; 3],
                    }],
                    locators: Vec::new(),
                })
                .collect(),
        );
        check_retained_lighting(
            Resources {
                surfaces: vec![OwnedDraw::texture_page(
                    SurfaceMode::StaticOpaque,
                    1,
                    1,
                    Arc::from([77, 99, 123, 255]),
                )],
                models: vec![frames; 16],
            },
            &invented_suncolors(),
        );
    }

    #[test]
    #[ignore = "requires original PE, scenery archive and sun colors"]
    fn supplied_scaffold_resources_retain_daylight_and_camera_updates() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let executable = read("EXE");
        let image = PeImage::parse(&executable).unwrap();
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        check_retained_lighting(
            Resources::new(&image, &index, &archive).unwrap(),
            &read("SUNCOLS"),
        );
    }

    #[test]
    fn negative_first_frame_stops_each_scaffold_edge_loop() {
        let mut building = [0; 0x394];
        building[4..9].copy_from_slice(&[1, 1, 3, 4, 2]);
        building[0xc..0x10].copy_from_slice(&17_f32.to_le_bytes());
        building[0x10..0x14].copy_from_slice(&23_f32.to_le_bytes());
        let before = instances(&building, 23).unwrap();
        assert!(before.iter().all(|instance| instance.position[1] == 0.5));
        let boundary = instances(&building, 24).unwrap();
        let upper = boundary
            .iter()
            .filter(|instance| instance.position[1] > 0.5)
            .collect::<Vec<_>>();
        assert_eq!(
            upper.len(),
            4,
            "only the side loop has a nonnegative first frame"
        );
        assert!(
            upper
                .iter()
                .all(|instance| instance.position[0] == 7. || instance.position[0] == 27.)
        );
        let started = instances(&building, 25).unwrap();
        assert_eq!(
            started
                .iter()
                .filter(|instance| instance.position[1] > 0.5)
                .count(),
            10
        );
    }

    #[test]
    fn native_scaffold_progress_selects_frame_and_floor() {
        let mut building = [0u8; 0x394];
        building[4..8].copy_from_slice(&[1, 1, 3, 2]);
        building[0xc..0x10].copy_from_slice(&100f32.to_le_bytes());
        building[0x10..0x14].copy_from_slice(&200f32.to_le_bytes());
        building[8] = 3;
        let foundation = instances(&building, 0).unwrap();
        let growing = instances(&building, 25).unwrap();
        assert_eq!(foundation.len(), 6);
        assert_eq!(foundation[0].position, [90., 0.5, 195.]);
        assert_eq!(foundation[1].position, [110., 0.5, 205.]);
        assert_eq!(foundation[0].frame, 0);
        assert_eq!(growing[0].frame, 24);
        assert_eq!(foundation[0].model, 0);
        assert_eq!(growing.len(), 12);
        assert_eq!(growing[6].model, 6);
        assert_eq!(growing[6].frame, 0);
        assert_eq!(growing[6].position, [90., 7.5, 195.]);
        building[4..8].copy_from_slice(&[0, 0, 6, 0]);
        let full_edge = instances(&building, 0).unwrap();
        assert_eq!(full_edge.len(), 14);
        assert_eq!(full_edge[12].frame, 6);
    }

    #[test]
    fn native_corner_models_and_one_cell_lot() {
        let mut building = [0u8; 0x394];
        building[4..8].copy_from_slice(&[0, 0, 1, 1]);
        building[8] = 2;
        building[0xc..0x10].copy_from_slice(&100f32.to_le_bytes());
        building[0x10..0x14].copy_from_slice(&200f32.to_le_bytes());
        let pieces = instances(&building, 25).unwrap();
        assert_eq!(pieces.len(), 8);
        assert_eq!(
            pieces[..4].iter().map(|p| p.model).collect::<Vec<_>>(),
            [2, 0, 1, 3]
        );
        assert_eq!(
            pieces[4..].iter().map(|p| p.model).collect::<Vec<_>>(),
            [8, 6, 7, 9]
        );
        assert_eq!(pieces[4].position, [95., 7.5, 195.]);
        assert_eq!(pieces[6].yaw, 0.);
        building[4..8].copy_from_slice(&[1, 1, 1, 3]);
        let narrow = instances(&building, 0).unwrap();
        assert_eq!(narrow.len(), 6);
        assert_eq!(narrow[4].position, [100., 0.5, 210.]);
        assert_eq!(narrow[5].position, [100., 0.5, 190.]);
    }
}
