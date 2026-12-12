//! Keeping a prepared scene across a snapshot that changed little.
//!
//! The city is rebuilt by the simulation worker about once a second and used
//! to be prepared from scratch every time: thousands of buffers, bind groups
//! and image lookups, although nearly every draw was the same as the one the
//! GPU already held. `Renderer::prepare_retaining` keeps those GPU draws and
//! writes only what differs, and `Renderer::fingerprint` reads a prepared
//! scene back so the result can be proven equal to a fresh `prepare`.
use super::*;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

/// What the GPU holds for one draw, reduced to comparable values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawFingerprint {
    pub mode: SurfaceMode,
    pub count: u32,
    pub world_overlay: bool,
    /// Hash of the submitted geometry stream's bytes.
    pub vertices: u64,
    /// Hash of the submitted colour stream's bytes.
    pub colours: u64,
    /// Hash of the 96-byte camera and fog slot.
    pub camera: u64,
    pub texture: [u32; 3],
    pub secondary: Option<[u32; 3]>,
}

fn same_pixels(a: (u32, u32, bool, &[u8]), b: (u32, u32, bool, &[u8])) -> bool {
    (a.0, a.1, a.2) == (b.0, b.1, b.2)
        && a.3.len() == b.3.len()
        && (std::ptr::eq(a.3.as_ptr(), b.3.as_ptr()) || a.3 == b.3)
}

/// The draws use the same material, images and flags, so one GPU draw can
/// serve both. Vertex data may still differ.
fn same_structure(before: &TexturedDraw<'_>, after: &TexturedDraw<'_>) -> bool {
    before.mode == after.mode
        && same_pixels(
            (before.width, before.height, before.mipmaps, before.rgba),
            (after.width, after.height, after.mipmaps, after.rgba),
        )
        && match (&before.secondary, &after.secondary) {
            (None, None) => true,
            (Some(a), Some(b)) => same_pixels(
                (a.width, a.height, a.mipmaps, a.rgba),
                (b.width, b.height, b.mipmaps, b.rgba),
            ),
            _ => false,
        }
}

/// Bitwise slice equality via `memcmp` (with pointer-identity fast path).
/// Strictly more conservative than IEEE float `==` and ~20x faster on large
/// vertex arrays because LLVM cannot lower float slice `==` to `memcmp`.
fn bytes_eq<T: bytemuck::NoUninit>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len()
        && (std::ptr::eq(a.as_ptr(), b.as_ptr())
            || bytemuck::cast_slice::<T, u8>(a) == bytemuck::cast_slice::<T, u8>(b))
}

fn opt_bytes_eq<T: bytemuck::NoUninit>(a: Option<&[T]>, b: Option<&[T]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => bytes_eq(a, b),
        _ => false,
    }
}

/// Every per-vertex input of `expand_vertices` is bit-identical.
fn same_vertices(before: &TexturedDraw<'_>, after: &TexturedDraw<'_>) -> bool {
    bytes_eq(before.vertices, after.vertices)
        && opt_bytes_eq(before.specular, after.specular)
        && opt_bytes_eq(before.diffuse_alpha, after.diffuse_alpha)
        && opt_bytes_eq(before.light_keys, after.light_keys)
        && match (&before.secondary, &after.secondary) {
            (Some(a), Some(b)) => bytes_eq(a.uv, b.uv) && a.diffuse_alpha == b.diffuse_alpha,
            _ => true,
        }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct DrawMatchKey {
    mode: SurfaceMode,
    width: u32,
    height: u32,
    mipmaps: bool,
    rgba_len: usize,
    rgba_sample: u64,
    sec_dims: Option<(u32, u32, bool, usize)>,
    vertex_count: usize,
    first_vertex: [u32; 8],
    last_vertex: [u32; 8],
}

fn draw_match_key(draw: &TexturedDraw<'_>) -> DrawMatchKey {
    let rgba_sample = if draw.rgba.len() >= 8 {
        let head = u64::from_le_bytes(draw.rgba[..8].try_into().unwrap());
        let tail = u64::from_le_bytes(draw.rgba[draw.rgba.len() - 8..].try_into().unwrap());
        head ^ tail.rotate_left(17)
    } else {
        let mut buf = [0u8; 8];
        buf[..draw.rgba.len()].copy_from_slice(draw.rgba);
        u64::from_le_bytes(buf)
    };
    let first_vertex = draw
        .vertices
        .first()
        .map_or([0; 8], |v| v.map(f32::to_bits));
    let last_vertex = draw.vertices.last().map_or([0; 8], |v| v.map(f32::to_bits));
    DrawMatchKey {
        mode: draw.mode,
        width: draw.width,
        height: draw.height,
        mipmaps: draw.mipmaps,
        rgba_len: draw.rgba.len(),
        rgba_sample,
        sec_dims: draw
            .secondary
            .as_ref()
            .map(|s| (s.width, s.height, s.mipmaps, s.rgba.len())),
        vertex_count: draw.vertices.len(),
        first_vertex,
        last_vertex,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MatchedDraw {
    /// Matched `old_i` and already verified `!force[old_i]`, `same_structure`,
    /// and `same_vertices` (zero need to re-compare bytes).
    Exact(usize),
    /// Matched `old_i` by index or structure; caller still checks whether
    /// vertices/material match.
    Candidate(usize),
    /// Newly inserted draw with no counterpart in `previous`.
    Inserted,
}

impl MatchedDraw {
    fn old_index(self) -> Option<usize> {
        match self {
            Self::Exact(i) | Self::Candidate(i) => Some(i),
            Self::Inserted => None,
        }
    }
}

/// Match `previous_draws` (`0..m`) to `draws` (`0..n`) monotonically so every
/// kept draw preserves its exact relative scene order (`old_i` strictly
/// increasing) and unchanged shared-buffer draws stay `state_sorted`.
fn match_draws_monotonically(
    previous_draws: &[TexturedDraw<'_>],
    draws: &[TexturedDraw<'_>],
    force: &[bool],
) -> Vec<MatchedDraw> {
    let m = previous_draws.len();
    let n = draws.len();
    if m == n {
        return (0..n).map(MatchedDraw::Candidate).collect();
    }
    let mut mapping = vec![MatchedDraw::Inserted; n];
    // 1. Exact prefix.
    let mut p = 0;
    while p < m
        && p < n
        && !force[p]
        && same_structure(&previous_draws[p], &draws[p])
        && same_vertices(&previous_draws[p], &draws[p])
    {
        mapping[p] = MatchedDraw::Exact(p);
        p += 1;
    }
    // 2. Exact suffix.
    let mut s = 0;
    while p + s < m
        && p + s < n
        && !force[m - 1 - s]
        && same_structure(&previous_draws[m - 1 - s], &draws[n - 1 - s])
        && same_vertices(&previous_draws[m - 1 - s], &draws[n - 1 - s])
    {
        mapping[n - 1 - s] = MatchedDraw::Exact(m - 1 - s);
        s += 1;
    }
    let old_end = m - s;
    let new_end = n - s;
    if p >= new_end || p >= old_end {
        return mapping;
    }
    // 3. Middle range: hash-indexed monotonic matching with bounded gap.
    let mut by_key: HashMap<DrawMatchKey, VecDeque<usize>> = HashMap::with_capacity(old_end - p);
    for (offset, draw) in previous_draws[p..old_end].iter().enumerate() {
        let old_i = p + offset;
        by_key
            .entry(draw_match_key(draw))
            .or_default()
            .push_back(old_i);
    }
    let delta = m.abs_diff(n);
    let max_gap = delta + 64;
    let empty_max_gap = delta + 16;
    let mut cursor = p;
    for new_i in p..new_end {
        let after = &draws[new_i];
        let key = draw_match_key(after);
        let gap_limit = if after.vertices.is_empty() {
            empty_max_gap
        } else {
            max_gap
        };
        let mut matched_exact = None;
        if let Some(queue) = by_key.get_mut(&key) {
            while let Some(&front) = queue.front() {
                if front < cursor {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            if let Some(&cand) = queue.front()
                && cand - cursor <= gap_limit
                && !force[cand]
                && same_structure(&previous_draws[cand], after)
                && same_vertices(&previous_draws[cand], after)
            {
                queue.pop_front();
                matched_exact = Some(cand);
            }
        }
        if let Some(cand) = matched_exact {
            mapping[new_i] = MatchedDraw::Exact(cand);
            cursor = cand + 1;
            continue;
        }
        // In-place structural match (vertices changed) unless `previous_draws[cursor]`
        // matches an upcoming new draw verbatim (an insertion right before it).
        if cursor < old_end && same_structure(&previous_draws[cursor], after) {
            let lookahead_end = (new_i + 9).min(new_end);
            let shifted_ahead = (new_i + 1..lookahead_end).any(|j| {
                same_structure(&previous_draws[cursor], &draws[j])
                    && same_vertices(&previous_draws[cursor], &draws[j])
            });
            if !shifted_ahead {
                mapping[new_i] = MatchedDraw::Candidate(cursor);
                cursor += 1;
            }
        }
    }
    mapping
}

#[derive(Clone, Copy)]
enum DrawAction {
    KeepEmpty(usize),
    KeepUnchanged(usize),
    UpdateVertices(usize),
    Rebuild,
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn dimensions(texture: &wgpu::Texture) -> [u32; 3] {
    [texture.width(), texture.height(), texture.mip_level_count()]
}

/// Cap on incremental standalone/rebuilt draws per refresh and cumulatively
/// before falling back to a compacting `prepare_city` on large city scenes.
const MAX_PATCHED_PER_REFRESH: u32 = 128;
const MAX_CUMULATIVE_PATCHED: u32 = 256;

impl Renderer {
    /// Prepare `draws` by keeping `previous`'s GPU draws wherever the draw
    /// still has the same material and images, writing only the vertices that
    /// changed, and rewriting every camera slot. For shared-camera city scenes
    /// (`prepare_city`), small draw insertions/removals are matched
    /// monotonically so unchanged draws stay in their shared vertex/colour
    /// buffers without re-running `prepare_city` or re-uploading the city.
    ///
    /// `previous_draws` must be the draws `previous` holds, as the retained
    /// scene's owner last submitted them. `forced` lists draws (indexed in
    /// `previous_draws`) whose GPU contents may differ from that (for example
    /// hover tints): they are uploaded again. Returns `None` when the two
    /// scenes cannot be matched: the caller then calls `prepare` / `prepare_city`.
    ///
    /// `previous` shares its buffers with the result, and the vertex writes of
    /// the result land in them: after `Some`, `previous` is stale and must be
    /// replaced or rebuilt.
    pub fn prepare_retaining(
        &self,
        draws: &[TexturedDraw<'_>],
        camera: [f32; 16],
        fog: Option<EyeFog>,
        previous: &PreparedScene,
        previous_draws: &[TexturedDraw<'_>],
        forced: &[usize],
    ) -> Result<Option<PreparedScene>, String> {
        let count = draws.len();
        let prev_count = previous.draws.len();
        if count == 0
            || prev_count == 0
            || previous_draws.len() != prev_count
            || previous.generation != self.settings_generation
        {
            return Ok(None);
        }
        // update_cameras rewrites one shared allocation in one write.
        let slots = &previous.draws[0].camera;
        if previous.draws.iter().any(|draw| &draw.camera != slots) {
            return Ok(None);
        }
        let camera_frustums = Arc::clone(&previous.draws[0].camera_frustums);
        let mut shared_class_slots: HashMap<CameraClass, u64> = HashMap::new();
        for (old, before) in previous.draws.iter().zip(previous_draws) {
            if old.shared_camera
                && before.view_projection.is_none()
                && let Some(class) = shared_camera_class(old.mode)
            {
                shared_class_slots.entry(class).or_insert(old.camera_offset);
            }
        }
        let length_changed = prev_count != count;
        if length_changed && shared_class_slots.is_empty() {
            // Non-shared-camera (`prepare`) scenes have per-draw camera slots
            // and require identical length.
            return Ok(None);
        }

        let mut force = vec![false; prev_count];
        for &index in forced {
            if let Some(flag) = force.get_mut(index) {
                *flag = true;
            }
        }

        let mapping = match_draws_monotonically(previous_draws, draws, &force);

        // Assign camera slot `(camera_offset, shared_camera)` for every draw
        // and verify shared slots agree on their uniform bytes.
        let mut target_slots: Vec<(u64, bool)> = Vec::with_capacity(count);
        let mut wanted: Vec<(u64, [f32; 24])> = Vec::new();
        let mut last_cam: Option<(SurfaceMode, [f32; 16], [f32; 24])> = None;
        for (new_i, after) in draws.iter().enumerate() {
            let (camera_offset, is_shared) = match mapping[new_i].old_index() {
                Some(old_i) if !length_changed => {
                    let old = &previous.draws[old_i];
                    (old.camera_offset, old.shared_camera)
                }
                Some(old_i) => {
                    let old = &previous.draws[old_i];
                    if !old.shared_camera {
                        (old.camera_offset, false)
                    } else if after.view_projection.is_none()
                        && let Some(class) = shared_camera_class(after.mode)
                        && let Some(&offset) = shared_class_slots.get(&class)
                    {
                        (offset, true)
                    } else {
                        return Ok(None);
                    }
                }
                None => {
                    if after.view_projection.is_none()
                        && let Some(class) = shared_camera_class(after.mode)
                        && let Some(&offset) = shared_class_slots.get(&class)
                    {
                        (offset, true)
                    } else {
                        return Ok(None);
                    }
                }
            };
            target_slots.push((camera_offset, is_shared));
            if is_shared || length_changed {
                let cam = after.view_projection.unwrap_or(camera);
                let values = match last_cam {
                    Some((mode, prev_cam, vals)) if mode == after.mode && prev_cam == cam => vals,
                    _ => {
                        let vals = camera_uniform(after.mode, cam, fog)?;
                        last_cam = Some((after.mode, cam, vals));
                        vals
                    }
                };
                if let Some((_, existing)) =
                    wanted.iter().find(|(offset, _)| *offset == camera_offset)
                {
                    if *existing != values {
                        return Ok(None);
                    }
                } else {
                    wanted.push((camera_offset, values));
                }
            }
        }

        // Classify every draw ONCE (avoiding duplicate vertex byte comparisons)
        // and guard against excessive fragmentation on large city scenes.
        let mut actions = Vec::with_capacity(count);
        let mut newly_rebuilt = 0u32;
        let mut kept_unchanged = 0usize;
        for (new_i, after) in draws.iter().enumerate() {
            let (target_offset, _) = target_slots[new_i];
            let action = match mapping[new_i] {
                MatchedDraw::Exact(old_i) => {
                    let old = &previous.draws[old_i];
                    if !old.world_overlay && old.camera_offset == target_offset {
                        if old.resources.is_none() && after.vertices.is_empty() {
                            kept_unchanged += 1;
                            DrawAction::KeepEmpty(old_i)
                        } else if old.resources.is_some()
                            && old.count as usize == after.vertices.len()
                        {
                            kept_unchanged += 1;
                            DrawAction::KeepUnchanged(old_i)
                        } else if old.resources.is_some() {
                            if after.vertices.len() as u64 * STATIC_STRIDE > old.vertex_capacity {
                                newly_rebuilt += 1;
                            }
                            DrawAction::UpdateVertices(old_i)
                        } else {
                            newly_rebuilt += 1;
                            DrawAction::Rebuild
                        }
                    } else {
                        newly_rebuilt += 1;
                        DrawAction::Rebuild
                    }
                }
                MatchedDraw::Candidate(old_i) => {
                    let old = &previous.draws[old_i];
                    let before = &previous_draws[old_i];
                    if !force[old_i]
                        && !old.world_overlay
                        && old.mode == after.mode
                        && old.camera_offset == target_offset
                    {
                        if old.resources.is_none() && after.vertices.is_empty() {
                            kept_unchanged += 1;
                            DrawAction::KeepEmpty(old_i)
                        } else if old.resources.is_some() && same_structure(before, after) {
                            if old.count as usize == after.vertices.len()
                                && same_vertices(before, after)
                            {
                                kept_unchanged += 1;
                                DrawAction::KeepUnchanged(old_i)
                            } else {
                                if after.vertices.len() as u64 * STATIC_STRIDE > old.vertex_capacity
                                {
                                    newly_rebuilt += 1;
                                }
                                DrawAction::UpdateVertices(old_i)
                            }
                        } else {
                            newly_rebuilt += 1;
                            DrawAction::Rebuild
                        }
                    } else {
                        newly_rebuilt += 1;
                        DrawAction::Rebuild
                    }
                }
                MatchedDraw::Inserted => {
                    newly_rebuilt += 1;
                    DrawAction::Rebuild
                }
            };
            actions.push(action);
        }
        if count >= 128
            && (newly_rebuilt > MAX_PATCHED_PER_REFRESH
                || previous.patched_draws.saturating_add(newly_rebuilt) > MAX_CUMULATIVE_PATCHED
                || (length_changed && kept_unchanged * 4 < count * 3))
        {
            return Ok(None);
        }

        let mut bind_cache = Arc::clone(&previous.bind_cache);
        let mut kept = Vec::with_capacity(count);
        let mut updates = Vec::new();
        for (new_i, (after, action)) in draws.iter().zip(actions).enumerate() {
            let (camera_offset, is_shared) = target_slots[new_i];
            match action {
                DrawAction::KeepEmpty(old_i) => {
                    validate_expansion(after)?;
                    self.validate_draw_textures(after)?;
                    kept.push(previous.draws[old_i].clone());
                }
                DrawAction::KeepUnchanged(old_i) => {
                    kept.push(previous.draws[old_i].clone());
                }
                DrawAction::UpdateVertices(old_i) => {
                    kept.push(previous.draws[old_i].clone());
                    updates.push((new_i, *after));
                }
                DrawAction::Rebuild => {
                    let cache = is_shared.then_some(&mut bind_cache);
                    let mut rebuilt = self.upload_draw_in(
                        after,
                        slots.clone(),
                        camera_offset,
                        Arc::clone(&camera_frustums),
                        None,
                        None,
                        cache,
                    )?;
                    rebuilt.shared_camera = is_shared;
                    rebuilt.state_sorted = false;
                    kept.push(rebuilt);
                }
            }
        }
        let mut scene = PreparedScene {
            draws: kept,
            generation: self.settings_generation,
            // The same table buffer and bindings; the caller's `sync_light_table`
            // writes it only when the scene's generation moved.
            light_table: previous.light_table.clone(),
            bind_cache,
            patched_draws: previous.patched_draws.saturating_add(newly_rebuilt),
        };
        self.update_dynamic_vertices_batch(&mut scene, &updates)?;
        let cameras = draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(camera))
            .collect::<Vec<_>>();
        self.update_cameras(&scene, &cameras, fog)?;
        Ok(Some(scene))
    }

    /// Read a prepared scene back from the GPU: per draw its mode, vertex
    /// count, a hash of the submitted vertex bytes and of the camera slot, and
    /// the sizes of its images. Slow; for tests and for checking a retained
    /// scene against a fresh one.
    pub fn fingerprint(&self, scene: &PreparedScene) -> Result<Vec<DrawFingerprint>, String> {
        let mut sources: Vec<&wgpu::Buffer> = Vec::new();
        for draw in &scene.draws {
            for buffer in [
                draw.vertices.as_ref(),
                draw.colours.as_ref(),
                Some(&draw.camera),
            ]
            .into_iter()
            .flatten()
            {
                if !sources.contains(&buffer) {
                    sources.push(buffer);
                }
            }
        }
        let mut copies = Vec::new();
        let mut total = 0u64;
        for buffer in &sources {
            copies.push(total);
            total += buffer.size();
        }
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene readback"),
            size: total.max(4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for (buffer, &at) in sources.iter().zip(&copies) {
            encoder.copy_buffer_to_buffer(buffer, 0, &staging, at, buffer.size());
        }
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| error.to_string())?;
        receiver
            .recv()
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let bytes = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| error.to_string())?;
        let at = |buffer: &wgpu::Buffer| {
            let index = sources.iter().position(|source| *source == buffer).unwrap();
            copies[index] as usize
        };
        Ok(scene
            .draws
            .iter()
            .map(|draw| {
                let (vertices, colours, texture, secondary) = if draw.count == 0 {
                    (hash_bytes(&[]), hash_bytes(&[]), [0; 3], None)
                } else {
                    let vstart = at(draw.vertices.as_ref().expect("non-empty draw vertices"))
                        + draw.vertex_offset as usize;
                    let vbytes =
                        &bytes[vstart..vstart + draw.count as usize * STATIC_STRIDE as usize];
                    let cstart = at(draw.colours.as_ref().expect("non-empty draw colours"))
                        + draw.colour_offset as usize;
                    let cbytes =
                        &bytes[cstart..cstart + draw.count as usize * COLOUR_STRIDE as usize];
                    let res = draw.resources.as_ref().expect("non-empty draw resources");
                    (
                        hash_bytes(vbytes),
                        hash_bytes(cbytes),
                        dimensions(&res.texture),
                        res.secondary.as_ref().map(|(tex, _)| dimensions(tex)),
                    )
                };
                let slot = at(&draw.camera) + draw.camera_offset as usize;
                DrawFingerprint {
                    mode: draw.mode,
                    count: draw.count,
                    world_overlay: draw.world_overlay,
                    vertices,
                    colours,
                    camera: hash_bytes(&bytes[slot..slot + 96]),
                    texture,
                    secondary,
                }
            })
            .collect())
    }
}
