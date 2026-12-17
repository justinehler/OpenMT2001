//! Original 4b0cb0 construction scaffold draw, separate from the growing facade.
use crate::object_scene::Model;
use openmt2001::{
    archive::ArchiveIndex,
    game_data::presentation::SCAFFOLD_MODELS,
    gameplay_values::render::{SCAFFOLD_LAST_FRAME as MAX_FRAME, SCAFFOLD_MODELS_PER_FLOOR},
    lighting::{Palette, SunColors},
    mesh::CachedMesh,
    pe::PeImage,
    render::SurfaceMode,
    render_scene::{OwnedDraw, Scene},
    scene_assets,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

// 4bdc2e..4bdd05 registers these twelve references. Two paths deliberately
// occur twice in the native table, once for a different edge orientation.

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
        let draws = self.draws(pending, buildings, suncols, hour)?;
        scene.vertex_count += draws.iter().map(|draw| draw.vertices.len()).sum::<usize>();
        let start = scene.draws.len();
        scene.draws.extend(draws);
        Ok(start..scene.draws.len())
    }
    pub fn draws(
        &self,
        pending: &openmt2001::pending_world::State,
        buildings: &[[u8; 0x394]],
        suncols: &[u8],
        hour: u32,
    ) -> Result<Vec<OwnedDraw>, String> {
        let light = SunColors::parse(suncols)?.sample(hour, 0)?;
        let palette = Palette::new(light.diffuse, light.ambient, light.diffuse, 0, light.scale);
        let mut draws = self.surfaces.clone();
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
        Ok(draws)
    }

    pub fn empty_draws(&self) -> Vec<OwnedDraw> {
        let mut draws = self.surfaces.clone();
        for draw in &mut draws {
            draw.vertices.resize(3, [0.; 8]);
            draw.specular.as_mut().unwrap().resize(3, [0.; 3]);
        }
        draws
    }
}

/// Read-only presentation publication, independent of the expensive city snapshot.
/// 0x481680 advances transitions, crane paths and dust on logic ticks. The
/// painters 0x4b0cb0/0x4b0270 only read that state on each rendered frame.
#[derive(Clone, Default)]
pub struct Source(Arc<Mutex<Option<Arc<Frame>>>>);

pub struct Frame {
    tick: u32,
    pending: openmt2001::pending_world::State,
    buildings: Vec<openmt2001::pending_world::Building>,
    pub dust: Vec<openmt2001::demolition_effect::Point>,
}

impl Source {
    pub fn publish(
        &self,
        tick: u32,
        pending: &openmt2001::pending_world::State,
        buildings: &[openmt2001::pending_world::Building],
        dust: &[openmt2001::demolition_effect::Point],
    ) {
        let indexed = openmt2001::building_pool::indexed(buildings);
        let mut latest = self.0.lock().unwrap();
        if let Some(previous) = latest.as_ref() {
            let structural = has_structural_building_change(&previous.buildings, indexed);
            if !structural && previous.tick == tick && previous.pending == *pending {
                return;
            }
            // Publish the final empty frame once, then allocate nothing while idle
            // unless a building structurally changed (admitted, completed, removed).
            if !structural
                && !has_active(pending)
                && dust.is_empty()
                && !has_active(&previous.pending)
                && previous.dust.is_empty()
            {
                return;
            }
        }
        *latest = Some(Arc::new(Frame {
            tick,
            pending: pending.clone(),
            buildings: indexed.to_vec(),
            dust: dust.to_vec(),
        }));
    }
}

/// One retained scene's page layout and pose baseline. Only this render copy
/// changes; no transition stepping, particle spawning or RNG runs on the UI.
pub struct Layer {
    source: Source,
    resources: Option<Arc<Resources>>,
    range: std::ops::Range<usize>,
    buildings: Vec<openmt2001::pending_world::Building>,
    active: Vec<usize>,
    last: Option<Arc<Frame>>,
    tick: u32,
    structural_change: bool,
}

fn building_structure_changed(
    old: &openmt2001::pending_world::Building,
    new: &openmt2001::pending_world::Building,
) -> bool {
    if old[0x3f] == 0 && new[0x3f] == 0 {
        return false;
    }
    old[0x3f] != new[0x3f]
        || old[0..0x18] != new[0..0x18]
        || old[0x20..0x28] != new[0x20..0x28]
        || old[0x2c] != new[0x2c]
        || old[0x40..0x44] != new[0x40..0x44]
        || (old[0x170..0x174] != [0; 4]) != (new[0x170..0x174] != [0; 4])
        || old[0x220..0x230] != new[0x220..0x230]
}

fn has_structural_building_change(
    before: &[openmt2001::pending_world::Building],
    after: &[openmt2001::pending_world::Building],
) -> bool {
    let before = openmt2001::building_pool::indexed(before);
    let after = openmt2001::building_pool::indexed(after);
    before.len() != after.len()
        || before
            .iter()
            .zip(after.iter())
            .any(|(old, new)| building_structure_changed(old, new))
}

fn active_buildings(pending: &openmt2001::pending_world::State) -> Vec<usize> {
    pending
        .records
        .iter()
        .filter(|r| submitted(r))
        .map(|r| r[1] as usize)
        .collect()
}

impl Layer {
    pub fn new(
        source: Source,
        resources: Option<Arc<Resources>>,
        range: std::ops::Range<usize>,
        buildings: &[openmt2001::pending_world::Building],
        pending: &openmt2001::pending_world::State,
        tick: u32,
    ) -> Self {
        Self {
            source,
            resources,
            range,
            buildings: openmt2001::building_pool::indexed(buildings).to_vec(),
            active: active_buildings(pending),
            last: None,
            tick,
            structural_change: false,
        }
    }

    /// True once when the simulation admits a new building or finishes removing
    /// one so the frontend can request an immediate city snapshot instead of
    /// waiting for the idle one-second interval.
    pub fn take_structural_change(&mut self) -> bool {
        std::mem::take(&mut self.structural_change)
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.range.clone()
    }

    pub fn buildings(&self) -> &[openmt2001::pending_world::Building] {
        &self.buildings
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    pub fn clear_draws(&self, scene: &mut Scene) -> Result<Vec<usize>, String> {
        let Some(resources) = &self.resources else {
            return Ok(Vec::new());
        };
        let draws = resources.empty_draws();
        if draws.len() != self.range.len() || self.range.end > scene.draws.len() {
            return Err("scaffold render page layout changed".into());
        }
        let mut changed = Vec::with_capacity(self.range.len());
        for (index, draw) in self.range.clone().zip(draws) {
            scene.vertex_count -= scene.draws[index].vertices.len();
            scene.vertex_count += draw.vertices.len();
            scene.draws[index] = draw;
            changed.push(index);
        }
        Ok(changed)
    }

    pub fn dust(&self) -> &[openmt2001::demolition_effect::Point] {
        self.last
            .as_ref()
            .map_or(&[], |frame| frame.dust.as_slice())
    }

    /// Called by the window's draw path every frame, including while a city
    /// snapshot is in flight or planning holds the ordinary refresh gate.
    pub fn step(
        &mut self,
        scene: &mut Scene,
        suncols: &[u8],
        hour: u32,
    ) -> Result<Option<Vec<usize>>, String> {
        let Some(frame) = self.source.0.lock().unwrap().clone() else {
            return Ok(None);
        };
        if (frame.tick.wrapping_sub(self.tick) as i32) < 0 {
            return Ok(None);
        }
        if self
            .last
            .as_ref()
            .is_some_and(|last| Arc::ptr_eq(last, &frame))
        {
            return Ok(None);
        }
        let mut changed = Vec::new();
        let mut after = self.buildings.clone();
        let active = active_buildings(&frame.pending);
        // Copy auxiliary poses into the scene's original structural baseline for
        // every active building slot (not only those still listed in `pending`, so
        // a building whose transition completed before this frame still receives
        // its final scale). Structural edits still go through full snapshots.
        for (slot, (row, new)) in after.iter_mut().zip(frame.buildings.iter()).enumerate() {
            if (row[0x3f] != 0 && new[0x3f] != 0)
                || self.active.contains(&slot)
                || active.contains(&slot)
            {
                row[0x58..0x64].copy_from_slice(&new[0x58..0x64]);
                row[0x70..0x7c].copy_from_slice(&new[0x70..0x7c]);
            }
        }
        if after != self.buildings {
            changed.extend(
                scene
                    .patch_runtime_poses(&self.buildings, &after)?
                    .unwrap_or_default(),
            );
            self.buildings = after;
        }
        self.active = active;
        if let Some(resources) = &self.resources {
            let draws = resources.draws(&frame.pending, &frame.buildings, suncols, hour)?;
            if draws.len() != self.range.len() || self.range.end > scene.draws.len() {
                return Err("scaffold render page layout changed".into());
            }
            for (index, draw) in self.range.clone().zip(draws) {
                scene.vertex_count -= scene.draws[index].vertices.len();
                scene.vertex_count += draw.vertices.len();
                scene.draws[index] = draw;
                changed.push(index);
            }
        }
        if has_structural_building_change(&self.buildings, &frame.buildings) {
            self.structural_change = true;
        }
        self.tick = frame.tick;
        self.last = Some(frame);
        Ok(Some(changed))
    }
}

/// 4b0270: each floor has a perimeter of scaffold pieces. 4b0cb0 admits
/// construction stages 0/1/3 and demolition stages 0/1/2, then passes pending
/// progress (not stage) as the frame source. The native frame is
/// min(24, progress + edge index - floor*25); a negative value suppresses
/// the rest of that edge loop. The width and depth loops start independently.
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
        let model_base = usize::from(floor != 0) * SCAFFOLD_MODELS_PER_FLOOR;
        let frame_at = |segment: usize| {
            i64::from(progress as i32) + segment as i64 - floor as i64 * (MAX_FRAME + 1) as i64
        };
        let mut push = |model: usize, segment: usize, position: [f32; 3], yaw: f32| {
            output.push(Instance {
                model: model_base + model,
                frame: (frame_at(segment) as usize).min(MAX_FRAME),
                position,
                yaw,
            });
        };
        for i in 0..width {
            if frame_at(i) < 0 {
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
            if frame_at(j) < 0 || j + 1 == depth && width > 1 {
                break;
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

    fn synthetic_suncols() -> Vec<u8> {
        let (width, height) = (512usize, 192usize);
        let mut bytes = vec![0; 18 + width * height * 4];
        bytes[2] = 2;
        bytes[12..14].copy_from_slice(&(width as u16).to_le_bytes());
        bytes[14..16].copy_from_slice(&(height as u16).to_le_bytes());
        bytes[16..18].copy_from_slice(&[32, 8]);
        let markers = 18 + (height - 97) * width * 4;
        bytes[markers + 9 * 4] = 63;
        bytes[markers + 280 * 4] = 191;
        bytes
    }

    fn synthetic_resources() -> Arc<Resources> {
        let frames = Arc::new(
            (0..=MAX_FRAME)
                .map(|frame| Model {
                    flags: 0,
                    locators: Vec::new(),
                    parts: vec![crate::object_scene::Part {
                        page: 0,
                        vertices: vec![[frame as f32 + 1., 2., 3., 1., 1., 1., 0., 0.]; 3],
                        normals: vec![[0., 1., 0.]; 3],
                    }],
                })
                .collect(),
        );
        Arc::new(Resources {
            surfaces: vec![OwnedDraw::texture_page(
                SurfaceMode::StaticLit,
                1,
                1,
                Arc::from([255; 4]),
            )],
            models: vec![frames; 12],
        })
    }

    fn pending(
        kind: u32,
        stage: u32,
        progress: u32,
    ) -> (
        openmt2001::pending_world::State,
        Vec<openmt2001::pending_world::Building>,
    ) {
        let mut state = openmt2001::pending_world::State {
            count: 1,
            ..Default::default()
        };
        state.records[0] = [0, 0, kind, stage, progress, 0, 0];
        let mut building = [0; 0x394];
        building[4..8].copy_from_slice(&[1, 1, 2, 2]);
        building[8] = 2;
        (state, vec![building])
    }

    #[test]
    fn window_render_step_reads_each_logic_publication_without_city_snapshots() {
        let resources = synthetic_resources();
        let suncols = synthetic_suncols();
        let source = Source::default();
        let (mut pending, buildings) = pending(1, 0, 0);
        let mut scene = Scene::routing_test_fixture();
        let range = resources
            .append(&mut scene, &pending, &buildings, &suncols, 0)
            .unwrap();
        let mut layer = Layer::new(
            source.clone(),
            Some(resources),
            range.clone(),
            &buildings,
            &pending,
            100,
        );
        let original_buildings = buildings.clone();
        let mut previous = scene.draws[range.start].vertices.clone();
        // 0x4b0270 reads integer logic progress; repeated render frames do not
        // increment it. The window uses this same retained Layer::step path.
        for progress in 1..=6 {
            pending.records[0][4] = progress;
            let saved = pending.to_bytes();
            source.publish(100 + progress, &pending, &buildings, &[]);
            let update = layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
            assert_eq!(update, range.clone().collect::<Vec<_>>());
            assert_ne!(scene.draws[range.start].vertices, previous);
            previous = scene.draws[range.start].vertices.clone();
            source.publish(100 + progress, &pending, &buildings, &[]);
            assert!(layer.step(&mut scene, &suncols, 0).unwrap().is_none());
            assert_eq!(pending.to_bytes(), saved);
            assert_eq!(buildings, original_buildings);
        }
        let old_count = scene.vertex_count;
        // Multiple logic ticks may elapse between renders at increased speed.
        // Sample the new progress directly, rather than advancing from wall time.
        pending.records[0][4] = 31;
        source.publish(180, &pending, &buildings, &[]);
        layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
        assert!(scene.vertex_count > old_count);
        assert_eq!(
            scene.vertex_count,
            scene.draws.iter().map(|d| d.vertices.len()).sum::<usize>()
        );
    }

    #[test]
    fn window_render_step_starts_new_activity_with_reserved_idle_pages() {
        let resources = synthetic_resources();
        let suncols = synthetic_suncols();
        let source = Source::default();
        let idle = openmt2001::pending_world::State::default();
        let (pending, buildings) = pending(1, 0, 3);
        let mut scene = Scene::routing_test_fixture();
        let range = resources
            .append(&mut scene, &idle, &buildings, &suncols, 0)
            .unwrap();
        let mut layer = Layer::new(
            source.clone(),
            Some(resources),
            range.clone(),
            &buildings,
            &idle,
            10,
        );
        assert_eq!(scene.draws[range.start].vertices, vec![[0.; 8]; 3]);
        source.publish(11, &pending, &buildings, &[]);
        layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
        assert!(scene.draws[range.start].vertices.len() > 3);
        assert_eq!(scene.draws.len(), range.end);
    }

    #[test]
    fn window_render_step_clears_demolition_and_keeps_dust_until_drained() {
        let resources = synthetic_resources();
        let suncols = synthetic_suncols();
        let source = Source::default();
        let (mut pending, buildings) = pending(2, 1, 7);
        let mut scene = Scene::routing_test_fixture();
        let range = resources
            .append(&mut scene, &pending, &buildings, &suncols, 0)
            .unwrap();
        let mut layer = Layer::new(
            source.clone(),
            Some(resources),
            range.clone(),
            &buildings,
            &pending,
            10,
        );
        let previous = scene.draws[range.start].vertices.clone();
        pending.records[0][4] -= 1;
        source.publish(11, &pending, &buildings, &[]);
        layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
        assert_ne!(scene.draws[range.start].vertices, previous);
        pending.count = 0;
        pending.records[0][2] = 0;
        let point = openmt2001::demolition_effect::Point {
            position: [3., 4., 5.],
            argb: 0xaabbccdd,
            size: 2.,
            model: 1,
            slot: 0,
        };
        source.publish(12, &pending, &buildings, &[point]);
        layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
        assert_eq!(layer.dust(), &[point]);
        assert_eq!(scene.draws[range.start].vertices, vec![[0.; 8]; 3]);
        source.publish(13, &pending, &buildings, &[]);
        layer.step(&mut scene, &suncols, 0).unwrap().unwrap();
        assert!(layer.dust().is_empty());
        source.publish(14, &pending, &buildings, &[]);
        assert!(layer.step(&mut scene, &suncols, 0).unwrap().is_none());
    }

    #[test]
    fn window_render_step_updates_only_render_pose_and_rejects_older_publications() {
        let source = Source::default();
        let (mut pending, mut buildings) = pending(1, 3, 5);
        let baseline = buildings.clone();
        let mut scene = Scene::routing_test_fixture();
        let mut layer = Layer::new(source.clone(), None, 0..0, &buildings, &pending, 30);
        source.publish(29, &pending, &buildings, &[]);
        assert!(layer.step(&mut scene, &[], 0).unwrap().is_none());
        // A structural stage/status change must not reject a pose-only patch.
        buildings[0][0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
        buildings[0][0x5c..0x60].copy_from_slice(&(-4f32).to_le_bytes());
        buildings[0][0x74..0x78].copy_from_slice(&0.7f32.to_le_bytes());
        pending.records[0][2..4].copy_from_slice(&[2, 2]);
        let saved = pending.to_bytes();
        let live_buildings = buildings.clone();
        source.publish(31, &pending, &buildings, &[]);
        layer.step(&mut scene, &[], 0).unwrap().unwrap();
        assert_eq!(&layer.buildings[0][0x14..0x18], &baseline[0][0x14..0x18]);
        assert_eq!(&layer.buildings[0][0x5c..0x60], &(-4f32).to_le_bytes());
        assert_eq!(&layer.buildings[0][0x74..0x78], &0.7f32.to_le_bytes());
        assert_eq!(pending.to_bytes(), saved);
        assert_eq!(buildings, live_buildings);
    }

    #[test]
    fn negative_floor_progress_stops_each_edge_loop_at_its_first_piece() {
        let stride = (MAX_FRAME + 1) as u32;
        for (width, depth) in [(4u8, 4u8), (1, 4), (4, 1)] {
            let mut building = [0u8; 0x394];
            building[4..8].copy_from_slice(&[1, 1, width, depth]);
            building[8] = 2;
            // Exercise both growth and reverse progress across the floor start.
            for progress in [stride - 2, stride - 1, stride, stride - 1, stride - 2] {
                let pieces = instances(&building, progress).unwrap();
                let upper = pieces
                    .iter()
                    .filter(|p| p.model >= SCAFFOLD_MODELS_PER_FLOOR)
                    .collect::<Vec<_>>();
                if progress == stride - 2 {
                    assert!(
                        upper.is_empty(),
                        "later segments must not bypass the first negative frame"
                    );
                } else if progress == stride - 1 {
                    // Width starts at segment zero and stops; depth starts at
                    // segment one, so that independent loop may already draw.
                    let segments = depth.saturating_sub(if width > 1 { 2 } else { 1 });
                    assert_eq!(upper.len(), usize::from(segments) * 2);
                    if !upper.is_empty() {
                        assert_eq!(upper[0].frame, 0);
                    }
                } else {
                    assert_eq!(upper.len(), pieces.len() - upper.len());
                    assert_eq!(upper[0].frame, 0);
                }
            }
            assert!(instances(&building, (-2i32) as u32).unwrap().is_empty());
        }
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

    #[test]
    fn structural_building_change_triggers_on_admission_and_demolition_only() {
        let mut old_row = [0u8; 0x394];
        let mut new_row = [0u8; 0x394];

        // Pure pose / construction scale change while active stays false.
        old_row[0x3f] = 1;
        new_row[0x3f] = 1;
        new_row[0x18..0x1c].copy_from_slice(&0.5f32.to_le_bytes());
        assert!(!has_structural_building_change(
            std::slice::from_ref(&old_row),
            std::slice::from_ref(&new_row)
        ));

        // New building admitted into an inactive slot triggers structural change.
        old_row[0x3f] = 0;
        new_row[0x3f] = 1;
        assert!(has_structural_building_change(
            std::slice::from_ref(&old_row),
            std::slice::from_ref(&new_row)
        ));

        // Existing building demolished triggers structural change.
        old_row[0x3f] = 1;
        new_row[0x3f] = 0;
        assert!(has_structural_building_change(
            std::slice::from_ref(&old_row),
            std::slice::from_ref(&new_row)
        ));

        // Slot count growth triggers structural change.
        assert!(has_structural_building_change(
            std::slice::from_ref(&old_row),
            &[old_row, new_row]
        ));

        // The planner's temporary preview row at slot COUNT (600) must not
        // trigger false structural changes against the 600 real building slots.
        let mut real_pool = vec![[0u8; 0x394]; openmt2001::building_pool::COUNT];
        real_pool[0][0x3f] = 1;
        let mut with_preview = real_pool.clone();
        let mut preview = [0u8; 0x394];
        preview[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        preview[0x3f] = 1;
        with_preview.push(preview);
        assert!(!has_structural_building_change(&real_pool, &with_preview));
        assert!(!has_structural_building_change(&with_preview, &real_pool));

        // A real building admitted while the preview row is present still triggers.
        with_preview[1][0x3f] = 1;
        assert!(has_structural_building_change(&real_pool, &with_preview));
    }

    #[test]
    fn source_publish_emits_structural_change_even_when_pending_is_idle() {
        let source = Source::default();
        let pending = openmt2001::pending_world::State::default();
        let mut buildings = vec![[0u8; 0x394]; 4];
        source.publish(10, &pending, &buildings, &[]);
        let first = source.0.lock().unwrap().clone().expect("baseline frame");
        // No change while idle -> same Arc (no extra allocation).
        source.publish(11, &pending, &buildings, &[]);
        let second = source.0.lock().unwrap().clone().unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        // Structural admission while pending is idle -> must publish new frame,
        // even on the same tick.
        buildings[2][0x3f] = 1;
        source.publish(10, &pending, &buildings, &[]);
        let third = source.0.lock().unwrap().clone().unwrap();
        assert!(!Arc::ptr_eq(&first, &third));
        assert_eq!(third.buildings[2][0x3f], 1);
    }
}
