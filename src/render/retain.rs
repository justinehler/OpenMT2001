//! Keeping a prepared scene across a snapshot that changed little.
//!
//! The city is rebuilt by the simulation worker about once a second and used
//! to be prepared from scratch every time: thousands of buffers, bind groups
//! and image lookups, although nearly every draw was the same as the one the
//! GPU already held. `Renderer::prepare_retaining` keeps those GPU draws and
//! writes only what differs, and `Renderer::fingerprint` reads a prepared
//! scene back so the result can be proven equal to a fresh `prepare`.
use super::*;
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

fn slice_eq<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len() && (std::ptr::eq(a.as_ptr(), b.as_ptr()) || a == b)
}

fn opt_slice_eq<T: PartialEq>(a: Option<&[T]>, b: Option<&[T]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => slice_eq(a, b),
        _ => false,
    }
}

/// Every per-vertex input of `expand_vertices` is equal.
fn same_vertices(before: &TexturedDraw<'_>, after: &TexturedDraw<'_>) -> bool {
    slice_eq(before.vertices, after.vertices)
        && opt_slice_eq(before.specular, after.specular)
        && opt_slice_eq(before.diffuse_alpha, after.diffuse_alpha)
        && opt_slice_eq(before.light_keys, after.light_keys)
        && match (&before.secondary, &after.secondary) {
            (Some(a), Some(b)) => slice_eq(a.uv, b.uv) && a.diffuse_alpha == b.diffuse_alpha,
            _ => true,
        }
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn dimensions(texture: &wgpu::Texture) -> [u32; 3] {
    [texture.width(), texture.height(), texture.mip_level_count()]
}

impl Renderer {
    /// Prepare `draws` by keeping `previous`'s GPU draws wherever the draw at
    /// the same index still has the same material and images, writing only
    /// the vertices that changed, and rewriting every camera slot. The result
    /// is the scene `prepare` would build, without its allocations.
    ///
    /// `previous_draws` must be the draws `previous` holds, as the retained
    /// scene's owner last submitted them. `forced` lists draws whose GPU
    /// contents may differ from that (for example hover tints): they are
    /// uploaded again. Returns `None` when the two scenes cannot be matched
    /// (different length, settings changed since, a draw with a camera slot of
    /// its own): the caller then calls `prepare`.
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
        if count == 0
            || previous.draws.len() != count
            || previous_draws.len() != count
            || previous.generation != self.settings_generation
        {
            return Ok(None);
        }
        // update_cameras rewrites one shared allocation in one write.
        let slots = &previous.draws[0].camera;
        if previous.draws.iter().any(|draw| &draw.camera != slots) {
            return Ok(None);
        }
        // Draws sharing a camera slot (`prepare_city`) must agree on the bytes
        // written to that slot; otherwise fall back to a fresh prepare.
        let mut wanted: Vec<(u64, [f32; 24])> = Vec::new();
        let mut last_cam: Option<(SurfaceMode, [f32; 16], [f32; 24])> = None;
        for (old, after) in previous.draws.iter().zip(draws) {
            if old.shared_camera {
                let cam = after.view_projection.unwrap_or(camera);
                let values = match last_cam {
                    Some((mode, prev_cam, vals)) if mode == after.mode && prev_cam == cam => vals,
                    _ => {
                        let vals = camera_uniform(after.mode, cam, fog)?;
                        last_cam = Some((after.mode, cam, vals));
                        vals
                    }
                };
                if let Some((_, existing)) = wanted
                    .iter()
                    .find(|(offset, _)| *offset == old.camera_offset)
                {
                    if *existing != values {
                        return Ok(None);
                    }
                } else {
                    wanted.push((old.camera_offset, values));
                }
            }
        }
        let mut force = vec![false; count];
        for &index in forced {
            if let Some(flag) = force.get_mut(index) {
                *flag = true;
            }
        }
        let mut bind_cache = Arc::clone(&previous.bind_cache);
        let mut kept = Vec::with_capacity(count);
        let mut updates = Vec::new();
        for (index, (old, (before, after))) in previous
            .draws
            .iter()
            .zip(previous_draws.iter().zip(draws))
            .enumerate()
        {
            if !force[index] && !old.world_overlay && old.mode == after.mode {
                if old.resources.is_none() && after.vertices.is_empty() {
                    validate_expansion(after)?;
                    self.validate_draw_textures(after)?;
                    kept.push(old.clone());
                    continue;
                }
                if old.resources.is_some() && same_structure(before, after) {
                    kept.push(old.clone());
                    if old.count as usize != after.vertices.len() || !same_vertices(before, after) {
                        updates.push((index, *after));
                    }
                    continue;
                }
            }
            // Same slot of the shared camera allocation as before.
            let cache = old.shared_camera.then_some(&mut bind_cache);
            let mut rebuilt = self.upload_draw_in(
                after,
                old.camera.clone(),
                old.camera_offset,
                None,
                None,
                cache,
            )?;
            rebuilt.shared_camera = old.shared_camera;
            rebuilt.state_sorted = false;
            kept.push(rebuilt);
        }
        let mut scene = PreparedScene {
            draws: kept,
            generation: self.settings_generation,
            // The same table buffer and bindings; the caller's `sync_light_table`
            // writes it only when the scene's generation moved.
            light_table: previous.light_table.clone(),
            bind_cache,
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
