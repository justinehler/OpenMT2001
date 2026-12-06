//! Original 4b0cb0 construction scaffold draw, separate from the growing facade.
use crate::object_scene::Model;
use openmt2001::{
    archive::ArchiveIndex,
    game_data::presentation::SCAFFOLD_MODELS,
    gameplay_values::render::{
        CONSTRUCTION_SCALE_STEP, LOGIC_CALLBACK_HZ, SCAFFOLD_LAST_FRAME as MAX_FRAME,
        SCAFFOLD_MODELS_PER_FLOOR,
    },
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
    time::{Duration, Instant},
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
    fn draws(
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
}

/// Read-only presentation publication, independent of the expensive city snapshot.
/// 0x481680 advances transitions, crane paths and dust on logic ticks. The
/// painters 0x4b0cb0/0x4b0270 only read that state on each rendered frame.
///
/// The original runs on one thread, so a frame never sees a stale logic tick.
/// Here the worker thread also assembles city snapshots, and a rebuild of the
/// whole scene keeps it from ticking for seconds. The worker therefore also
/// reports a heartbeat (when it last looked, and how many logic ticks per
/// second it is running): while the heartbeat goes stale the presentation
/// continues the pending transitions by the ticks the worker owes, with the
/// same per-tick rules as 0x4b0810, and never changes the simulation.
#[derive(Clone, Default)]
pub struct Source(Arc<Mutex<Shared>>);

#[derive(Default)]
struct Shared {
    latest: Option<Arc<Frame>>,
    beat: Option<Beat>,
}

#[derive(Clone, Copy, Debug)]
struct Beat {
    at: Instant,
    ticks_per_second: f64,
}

/// A stall longer than this is not bridged: the worker is probably not coming
/// back soon, and predicting further would only have to be undone.
const BRIDGE_LIMIT: Duration = Duration::from_secs(10);

impl Beat {
    /// Whole logic ticks the worker owes at `now`; zero while paused or stopped.
    fn owed(self, now: Instant) -> u32 {
        let stale = now.saturating_duration_since(self.at).min(BRIDGE_LIMIT);
        // The margin absorbs binary rounding of exact multiples of a tick.
        (stale.as_secs_f64() * self.ticks_per_second + 1e-6) as u32
    }
}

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
        let mut shared = self.0.lock().unwrap();
        let latest = &mut shared.latest;
        if let Some(previous) = latest.as_ref() {
            if previous.tick == tick && previous.pending == *pending {
                return;
            }
            // Publish the final empty frame once, then allocate nothing while idle.
            if !has_active(pending)
                && dust.is_empty()
                && !has_active(&previous.pending)
                && previous.dust.is_empty()
            {
                return;
            }
        } else if !has_active(pending) && dust.is_empty() {
            return;
        }
        *latest = Some(Arc::new(Frame {
            tick,
            pending: pending.clone(),
            buildings: buildings.to_vec(),
            dust: dust.to_vec(),
        }));
    }

    /// The worker is alive at `now`, running `ticks_per_second` logic ticks
    /// (0 while paused or stopped). Call at every worker loop turn, after
    /// `publish`; a worker stuck in a snapshot cannot, and that staleness is
    /// what the render side bridges.
    pub fn beat(&self, now: Instant, ticks_per_second: f64) {
        self.0.lock().unwrap().beat = Some(Beat {
            at: now,
            ticks_per_second,
        });
    }

    /// Logic ticks per second of a running worker at `speed` scheduler iterations.
    pub fn running_rate(speed: u32) -> f64 {
        LOGIC_CALLBACK_HZ * f64::from(speed)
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
    /// Logic ticks the last drawn frame was continued by (see `Source`).
    bridged: u32,
    tick: u32,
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
            buildings: buildings.to_vec(),
            active: active_buildings(pending),
            last: None,
            bridged: 0,
            tick,
        }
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
        self.step_at(Instant::now(), scene, suncols, hour)
    }

    /// `step` with an explicit frame time.
    pub fn step_at(
        &mut self,
        now: Instant,
        scene: &mut Scene,
        suncols: &[u8],
        hour: u32,
    ) -> Result<Option<Vec<usize>>, String> {
        let (frame, beat) = {
            let shared = self.source.0.lock().unwrap();
            (shared.latest.clone(), shared.beat)
        };
        let Some(frame) = frame else {
            return Ok(None);
        };
        if (frame.tick.wrapping_sub(self.tick) as i32) < 0 {
            return Ok(None);
        }
        let owed = beat.map_or(0, |beat| beat.owed(now));
        let same = self
            .last
            .as_ref()
            .is_some_and(|last| Arc::ptr_eq(last, &frame));
        if same && (owed == self.bridged || !has_active(&frame.pending)) {
            return Ok(None);
        }
        let (pending, scales) = if owed == 0 {
            (std::borrow::Cow::Borrowed(&frame.pending), Vec::new())
        } else {
            let (pending, scales) = bridge(&frame.pending, &frame.buildings, owed);
            (std::borrow::Cow::Owned(pending), scales)
        };
        let mut changed = Vec::new();
        let mut after = self.buildings.clone();
        let active = active_buildings(&frame.pending);
        // Copy only auxiliary poses into the scene's original structural
        // baseline. Admission/completion and all other world edits still go
        // through full snapshots; they must not block an existing pose patch.
        for &slot in self.active.iter().chain(&active) {
            if let (Some(new), Some(row)) = (frame.buildings.get(slot), after.get_mut(slot)) {
                row[0x58..0x64].copy_from_slice(&new[0x58..0x64]);
                row[0x70..0x7c].copy_from_slice(&new[0x70..0x7c]);
            }
        }
        for (slot, scale) in scales {
            if let Some(row) = after.get_mut(slot) {
                for (at, value) in [0x70, 0x74, 0x78].into_iter().zip(scale) {
                    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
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
            let draws = resources.draws(&pending, &frame.buildings, suncols, hour)?;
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
        self.tick = frame.tick;
        self.bridged = owed;
        self.last = Some(frame);
        Ok(Some(changed))
    }
}

/// Continue the pending transitions by `ticks` logic ticks with the rules of
/// 0x4b0810, on a copy and for drawing only: no completion, payment, effect or
/// removal ever runs, and a record that the real tick would release simply
/// stops being drawn. Returns the continued records and the scale each
/// growing building has reached.
///
/// A demolition that reaches its sinking stage is held there: the sink depth
/// needs the model height, which only the simulation owns.
fn bridge(
    pending: &openmt2001::pending_world::State,
    buildings: &[openmt2001::pending_world::Building],
    ticks: u32,
) -> (openmt2001::pending_world::State, Vec<(usize, [f32; 3])>) {
    let mut state = pending.clone();
    let mut scales = Vec::new();
    for record in state.records.iter_mut().filter(|r| submitted(r)) {
        let slot = record[1] as usize;
        let Some(row) = buildings.get(slot) else {
            continue;
        };
        let limit = i64::from(row[8]) * (MAX_FRAME as i64 + 1);
        let mut scale = [0x70, 0x74, 0x78].map(|at| f32::from_bits(word(row, at)));
        let (kind, mut stage, mut progress) = (record[2], record[3], i64::from(record[4] as i32));
        let mut grew = false;
        for _ in 0..ticks {
            match (kind, stage) {
                (_, 0) if progress >= limit => {
                    stage = if kind == 1 { 3 } else { 2 };
                }
                (_, 0) => progress += 1,
                (1, 3) => {
                    scale =
                        scale.map(|v| (f64::from(v) + f64::from(CONSTRUCTION_SCALE_STEP)) as f32);
                    grew = true;
                    if f64::from(scale[1]) >= 1. {
                        stage = 1;
                        progress = limit;
                        scale = [1.; 3];
                    }
                }
                (_, 1) if progress < 0 => {
                    // The real tick releases this record; stop drawing it.
                    record[2] = 0;
                    break;
                }
                (_, 1) => progress -= 1,
                _ => break,
            }
        }
        if record[2] != 0 {
            record[3] = stage;
            record[4] = progress as u32;
        }
        if grew {
            scales.push((slot, scale));
        }
    }
    (state, scales)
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

    /// One retained scene, its layer and the worker's publication channel.
    struct Rig {
        source: Source,
        layer: Layer,
        scene: Scene,
        range: std::ops::Range<usize>,
        suncols: Vec<u8>,
    }

    impl Rig {
        fn new(
            pending: &openmt2001::pending_world::State,
            buildings: &[openmt2001::pending_world::Building],
        ) -> Self {
            let resources = synthetic_resources();
            let suncols = synthetic_suncols();
            let source = Source::default();
            let mut scene = Scene::routing_test_fixture();
            let range = resources
                .append(&mut scene, pending, buildings, &suncols, 0)
                .unwrap();
            let layer = Layer::new(
                source.clone(),
                Some(resources),
                range.clone(),
                buildings,
                pending,
                100,
            );
            Self {
                source,
                layer,
                scene,
                range,
                suncols,
            }
        }

        fn step(&mut self, now: Instant) -> Vec<Vec<[f32; 8]>> {
            self.layer
                .step_at(now, &mut self.scene, &self.suncols, 0)
                .unwrap();
            self.range
                .clone()
                .map(|index| self.scene.draws[index].vertices.clone())
                .collect()
        }
    }

    fn three_floor_lot(
        kind: u32,
        stage: u32,
        progress: u32,
    ) -> (
        openmt2001::pending_world::State,
        Vec<openmt2001::pending_world::Building>,
    ) {
        let (state, mut buildings) = pending(kind, stage, progress);
        buildings[0][8] = 3;
        (state, buildings)
    }

    const TICK: Duration = Duration::from_millis(40);

    #[test]
    fn stalled_worker_scaffold_keeps_growing_one_tick_at_a_time() {
        // The worker is stuck in a city rebuild: it published tick 100 and
        // then reported no heartbeat. The window must keep drawing exactly the
        // stage the simulation reaches tick by tick, like a worker that ticks.
        let started = Instant::now();
        let (base, buildings) = three_floor_lot(1, 0, 10);
        let mut stalled = Rig::new(&base, &buildings);
        stalled.source.publish(100, &base, &buildings, &[]);
        stalled.source.beat(started, Source::running_rate(1));
        let mut previous = stalled.step(started);
        let mut holds = 0;
        for tick in 1..=60u32 {
            let mut truth = base.clone();
            truth.records[0][4] = 10 + tick;
            let mut reference = Rig::new(&base, &buildings);
            reference
                .source
                .publish(100 + tick, &truth, &buildings, &[]);
            let expected = reference.step(started);
            let drawn = stalled.step(started + TICK * tick);
            assert_eq!(
                drawn, expected,
                "tick {tick}: drawn stage differs from the simulation"
            );
            holds += usize::from(drawn == previous);
            previous = drawn;
        }
        assert_eq!(holds, 0, "the scaffold held while the worker owed ticks");
    }

    #[test]
    fn scaffold_holds_without_a_heartbeat_as_before() {
        // No heartbeat reported (static previews, tests): nothing is invented.
        let started = Instant::now();
        let (base, buildings) = three_floor_lot(1, 0, 10);
        let mut rig = Rig::new(&base, &buildings);
        rig.source.publish(100, &base, &buildings, &[]);
        let first = rig.step(started);
        for tick in 1..=60u32 {
            assert_eq!(rig.step(started + TICK * tick), first);
        }
    }

    #[test]
    fn paused_worker_scaffold_does_not_advance() {
        let started = Instant::now();
        let (base, buildings) = three_floor_lot(1, 0, 10);
        let mut rig = Rig::new(&base, &buildings);
        rig.source.publish(100, &base, &buildings, &[]);
        rig.source.beat(started, 0.);
        let first = rig.step(started);
        assert_eq!(rig.step(started + Duration::from_secs(5)), first);
    }

    #[test]
    fn healthy_worker_scaffold_is_never_ahead_of_its_publications() {
        // A worker that turns every 16 ms and ticks every 40 ms leaves at most
        // 16 ms of staleness: no tick is ever owed, so nothing is predicted.
        let started = Instant::now();
        let (mut base, buildings) = three_floor_lot(1, 0, 10);
        let mut rig = Rig::new(&base, &buildings);
        for tick in 0..30u32 {
            base.records[0][4] = 10 + tick;
            let at = started + TICK * tick;
            rig.source.publish(100 + tick, &base, &buildings, &[]);
            rig.source.beat(at, Source::running_rate(1));
            let published = rig.step(at);
            assert_eq!(rig.step(at + Duration::from_millis(16)), published);
            assert_eq!(rig.step(at + Duration::from_millis(39)), published);
        }
    }

    #[test]
    fn long_stall_is_bridged_only_up_to_the_limit() {
        let started = Instant::now();
        let (base, mut buildings) = three_floor_lot(1, 0, 0);
        buildings[0][8] = 12;
        let mut rig = Rig::new(&base, &buildings);
        rig.source.publish(100, &base, &buildings, &[]);
        rig.source.beat(started, Source::running_rate(1));
        let none = rig.step(started);
        let at_limit = rig.step(started + BRIDGE_LIMIT);
        assert_ne!(at_limit, none);
        assert_eq!(rig.step(started + BRIDGE_LIMIT * 6), at_limit);
    }

    #[test]
    fn bridge_matches_the_simulation_tick_for_tick() {
        // The real 0x4b0810 port is the oracle: every owed-tick count must give
        // the stage, progress and scale the simulation itself reaches.
        let mut controls = openmt2001::pending_world::Controls {
            network_enabled: false,
            network_override: false,
            effect_model_reference: 0,
        };
        for floors in [1u8, 3] {
            let mut building = [0; 0x394];
            building[4..8].copy_from_slice(&[1, 1, 2, 2]);
            building[8] = floors;
            let mut state = openmt2001::pending_world::State::default();
            state.construct(0, &mut building, 0, 0).unwrap();
            let base = state.clone();
            let base_buildings = vec![building];
            let mut live = vec![building];
            let mut seen = [false; 4];
            for tick in 0..=(u32::from(floors) * 25 * 2 + 150) {
                let (bridged, scales) = bridge(&base, &base_buildings, tick);
                let (record, truth) = (bridged.records[0], state.records[0]);
                assert_eq!(
                    bridged.records[0][2] != 0,
                    truth[2] != 0,
                    "floors {floors} tick {tick}: record presence"
                );
                if truth[2] != 0 {
                    seen[truth[3] as usize] = true;
                    assert_eq!(record[3..5], truth[3..5], "floors {floors} tick {tick}");
                    if let Some(&(_, scale)) = scales.first() {
                        assert_eq!(
                            scale.map(f32::to_bits),
                            [0x70, 0x74, 0x78].map(|at| word(&live[0], at)),
                            "floors {floors} tick {tick}: growth scale"
                        );
                    }
                }
                state
                    .advance(&mut live, &mut controls, |_, _, _, _| Ok(0))
                    .unwrap();
            }
            assert_eq!(
                seen,
                [true, true, false, true],
                "all construction stages covered"
            );
        }
    }

    #[test]
    fn bridge_holds_a_demolition_at_its_sinking_stage() {
        let (base, buildings) = three_floor_lot(2, 0, 74);
        let (after, scales) = bridge(&base, &buildings, 40);
        assert_eq!(after.records[0][2..5], [2, 2, 75]);
        assert!(scales.is_empty());
        // Removal countdown and release after the sinking stage belong to the
        // simulation alone.
        let (countdown, _) = bridge(&pending(2, 1, 3).0, &pending(2, 1, 3).1, 2);
        assert_eq!(countdown.records[0][3..5], [1, 1]);
        let (gone, _) = bridge(&pending(2, 1, 3).0, &pending(2, 1, 3).1, 6);
        assert!(!has_active(&gone));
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
}
