//! Shared GPU drawing. Host window creation and capture live outside.
//! Prepared lighting and material state are supplied by the scene caller.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use wgpu::util::DeviceExt;

// A bounded content cache also serves transient GUI scenes: their geometry can
// change each frame while original texture pages remain identical. Keep owned
// bytes and compare them after hashing, so recycled pointers/hash collisions
// cannot accidentally select another image.
//
// A developed city holds about 700 distinct images, counted at about 80 MB
// (the CPU copy plus an upper bound for the GPU image and its mips; the GPU
// share is the textures the city's draws hold anyway). Every city refresh
// prepares all of them again. With a 64 MB budget the least recently used
// 400 or so were evicted just before they were needed, so each refresh
// uploaded and mipped them again: a stall about once a second. The budget
// keeps more than twice that working set; entries beyond it are evicted
// oldest first as before.
const TEXTURE_CACHE_BYTES: usize = 192 * 1024 * 1024;
const TEXTURE_CACHE_ENTRIES: usize = 2048;

/// Cache key for an image's bytes. Only a lookup key (entries are confirmed by
/// comparing the bytes), so it needs to be fast and well spread, not secure:
/// the standard hasher spent about 25 ms per city refresh on it.
fn content_hash(bytes: &[u8]) -> u64 {
    const MULTIPLIER: u64 = 0x9e37_79b9_7f4a_7c15;
    fn absorb(state: &mut [u64; 2], block: &[u8; 16]) {
        let (low, high) = block.split_at(8);
        for (lane, word) in state.iter_mut().zip([low, high]) {
            let word = u64::from_le_bytes(word.try_into().expect("eight bytes"));
            *lane = (lane.rotate_left(23) ^ word).wrapping_mul(MULTIPLIER);
        }
    }
    let mut state = [bytes.len() as u64, MULTIPLIER];
    let (blocks, remainder) = bytes.as_chunks::<16>();
    for block in blocks {
        absorb(&mut state, block);
    }
    let mut tail = [0u8; 16];
    tail[..remainder.len()].copy_from_slice(remainder);
    absorb(&mut state, &tail);
    let mixed = state[0] ^ state[1].rotate_left(32);
    (mixed ^ (mixed >> 29)).wrapping_mul(MULTIPLIER) ^ (mixed >> 32)
}
struct CachedTexture {
    key: (u32, u32, bool, bool, u64),
    source_hints: [usize; 8],
    source_hint_next: u8,
    rgba: Arc<[u8]>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    resident_bytes: usize,
}

impl CachedTexture {
    fn has_hint(&self, ptr: usize) -> bool {
        self.source_hints.contains(&ptr)
    }

    fn record_hint(&mut self, ptr: usize) {
        if !self.has_hint(ptr) {
            let slot = (self.source_hint_next as usize) & 7;
            self.source_hints[slot] = ptr;
            self.source_hint_next = self.source_hint_next.wrapping_add(1);
        }
    }
}
#[derive(Default)]
struct TextureCache {
    entries: VecDeque<CachedTexture>,
    resident_bytes: usize,
}

// Original D3D8 sampling/blending uses normalized channel values without
// automatic sRGB transfer. Display gamma is a separate presentation concern.
/// Bytes per vertex in the geometry stream (position, UV, secondary UV, alpha,
/// light key) and in the colour stream (diffuse, specular).
const STATIC_STRIDE: u64 = 36;
const COLOUR_STRIDE: u64 = 24;

/// One resolved `[diffuse_rgb, specular_rgb]` pair in the GPU light-key table.
/// Matches `struct LightEntry` in `surface.wgsl` (6 x f32 = 24 bytes).
pub type LightTableEntry = [[f32; 3]; 2];
const LIGHT_ENTRY_BYTES: u64 = 24;

fn mode_supports_light_table(mode: SurfaceMode) -> bool {
    matches!(
        mode,
        SurfaceMode::StaticLit
            | SurfaceMode::StaticCutout
            | SurfaceMode::StaticOpaque
            | SurfaceMode::FacadeBlend
            | SurfaceMode::FacadeOpaque
    )
}

pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn surface_sampler_descriptor(anisotropy: u16) -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("repeat surface sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        // wgpu requires linear mag/min/mip filters for anisotropy. Opting in
        // therefore implies trilinear filtering, independently of fidelity #67.
        mipmap_filter: if anisotropy > 1 {
            wgpu::MipmapFilterMode::Linear
        } else {
            wgpu::MipmapFilterMode::Nearest
        },
        anisotropy_clamp: anisotropy,
        ..Default::default()
    }
}

/// Original linear table fog on a device advertising FOGTABLE and WFOG.
/// Distances use eye-space depth, not radial distance or depth-buffer values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeFog {
    pub color: u32,
    pub start: f32,
    pub end: f32,
}

impl EyeFog {
    /// Move both endpoints together, preserving the original horizon fade.
    pub fn with_distance_scale(self, scale: f32) -> Self {
        if scale == 1. {
            return self;
        }
        Self {
            start: self.start * scale,
            end: self.end * scale,
            ..self
        }
    }
}

/// Material state for one textured surface draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceMode {
    Diagnostic,
    /// Screen-space textured UI, diffuse alpha modulation and no depth test.
    Overlay,
    /// Native state1 screen UI: alpha modulation, depth writes and LESSEQUAL.
    UiDepth,
    /// Original untextured sky: state1, Z test enabled, Z writes disabled.
    Sky,
    /// Original star point list, alpha blended with depth disabled.
    Stars,
    /// Original 4ec120/4ec270 result particle points, expanded to camera
    /// billboards with ARGB modulation and no depth writes.
    ResultParticles,
    /// Original result mode12: textured ARGB billboards, SRCALPHA/ONE,
    /// LESSEQUAL with no depth writes; also the city pulse lights' flare.
    /// Shared dust keeps ResultParticles.
    ResultFireworks,
    /// City state4: SRCALPHA/ONE, LESSEQUAL, no depth writes or fog
    /// (004b3bd4 vehicle halos, 004b69f0 lamp halos).
    LightHalos,
    /// Original state8 ("Combined volumetric lights", built by 00458fb0):
    /// DESTCOLOR/SRCALPHA, untextured, D3DCULL_CW, no depth writes; the
    /// depth test is inherited from state1. 004b69f0 also disables fog.
    LightPoolVolume,
    /// State4 inner lamp cone: textured SRCALPHA/ONE, D3DCULL_CW, no depth
    /// writes or fog (004b69f0).
    LightPoolGlow,
    /// Original mode19 smoke: SRCALPHA/INVSRCALPHA, LESSEQUAL, no depth writes.
    ChimneySmoke,
    /// Original tree state10: two-sided GREATER64 cutout, ONE/ZERO, depth writes and LESSEQUAL.
    /// Hardware billboard fog factor is fully visible (004f4230).
    TreeFoliage,
    /// Original sun/moon textured quads, state1 with depth disabled.
    Celestial,
    /// Original state18, two cloud layers with additive blending and no culling.
    Clouds,
    /// Original state 1 with prepared diffuse and specular vertex colors.
    StaticLit,
    /// Original mode 3: culled, alpha-tested replacement with depth writes.
    StaticCutout,
    /// Opaque state-1 page pass, also the original state-2 facade fallback.
    StaticOpaque,
    /// Original mode-2 facade fallback, retaining dormant secondary data.
    FacadeOpaque,
    /// Original state 6/7: stage 1 blends texture with current RGB using
    /// stage-0 alpha (texture alpha multiplied by prepared diffuse alpha).
    FacadeBlend,
    /// Original state 9 and constant diffuse 0xfffffffe used by 004c5510.
    WaterBase,
    /// Original state 9 for the 4b3230 landlord corner medallions: blended,
    /// with no depth test or writes, drawn straight after the block plates so
    /// later city geometry covers them. The retained scene submits them after
    /// the whole city, so they keep the depth test with a bias that lifts
    /// them over the coplanar block outline, and still write no depth.
    LandlordMedallion,
    /// Original fallback state20: multiply destination by textured vertex color.
    WaterFallback,
    /// Original mode 16: two modulated textures, ZERO / SRCCOLOR.
    WaterFirst,
    /// Original mode 15: two modulated textures, ONE / ONE.
    WaterQuality,
}

// 004b3928 submits pavement names before 004b3c37's lamp pools. Their
// DESTCOLOR/SRCALPHA pass must see the already painted letters in the target.
fn pavement_draw_order<'a, T>(
    city: &'a [T],
    lettering: &'a [T],
    mode: impl Fn(&T) -> SurfaceMode,
) -> impl Iterator<Item = &'a T> + Clone {
    let at = city
        .iter()
        .position(|draw| {
            matches!(
                mode(draw),
                SurfaceMode::LightPoolVolume | SurfaceMode::LightPoolGlow
            )
        })
        .unwrap_or(city.len());
    city[..at].iter().chain(lettering).chain(&city[at..])
}

/// Draw ownership of the original late city-light passes. Indices stay stable
/// while dynamic owners append other city geometry to the retained scene.
#[derive(Default)]
pub struct CityLightPasses {
    pub points: Vec<usize>,
    pub pools: Vec<usize>,
}

fn city_draw_order<'a, T>(
    city: &'a [T],
    lettering: &'a [T],
    particles: &'a [T],
    lights: &'a CityLightPasses,
) -> impl Iterator<Item = &'a T> + Clone {
    let at = lights
        .pools
        .iter()
        .copied()
        .filter(|&index| index < city.len())
        .min()
        .unwrap_or(city.len());
    let ordinary = move |(index, _): &(usize, &T)| {
        !lights.points.contains(index) && !lights.pools.contains(index)
    };
    // Preserve the pavement pass's place among city owners while extracting
    // only explicitly owned light draws. Vehicle halos stay with their owner.
    city.iter()
        .enumerate()
        .take(at)
        .filter(ordinary)
        .map(|(_, draw)| draw)
        .chain(lettering)
        .chain(
            city.iter()
                .enumerate()
                .skip(at)
                .filter(ordinary)
                .map(|(_, draw)| draw),
        )
        .chain(lights.points.iter().filter_map(|&index| city.get(index)))
        .chain(particles)
        .chain(lights.pools.iter().filter_map(|&index| city.get(index)))
}

/// One log line per distinct repair site, so a per-frame repair cannot flood
/// the log.
fn report_surface_repair(caller: &'static std::panic::Location<'static>, index: usize, what: &str) {
    static SEEN: std::sync::Mutex<Vec<(&'static str, u32, usize)>> =
        std::sync::Mutex::new(Vec::new());
    let key = (caller.file(), caller.line(), index);
    if let Ok(mut seen) = SEEN.lock()
        && !seen.contains(&key)
        && seen.len() < 256
    {
        seen.push(key);
        eprintln!(
            "[render] retained surface {index} at {}:{}: {what}",
            caller.file(),
            caller.line()
        );
    }
}

fn retained_material_compatible(before: SurfaceMode, after: SurfaceMode) -> bool {
    before == after
        || matches!(
            (before, after),
            (SurfaceMode::FacadeBlend, SurfaceMode::FacadeOpaque)
                | (SurfaceMode::FacadeOpaque, SurfaceMode::FacadeBlend)
        )
}

fn diffuse_fragment_constants(mode: SurfaceMode) -> &'static [(&'static str, f64)] {
    // State1 UI uses -0.5, while state12 fireworks use zero (00458fb0).
    // These draws share their color/alpha shader, not their mip bias.
    match mode {
        SurfaceMode::Overlay | SurfaceMode::UiDepth => &[("diffuse_mip_bias", -0.5)],
        SurfaceMode::StaticCutout => &[(
            "cutout_alpha_ref",
            crate::gameplay_values::render::DETAIL_ALPHA_REF,
        )],
        _ => &[],
    }
}

/// Vertices contain position xyz, diffuse RGB, then UV. Optional specular RGB
/// is added after texturing. Facade blend supplies its original diffuse alpha
/// and secondary coordinates explicitly; ordinary static draws are opaque in alpha.
#[derive(Clone, Copy)]
pub struct TexturedDraw<'a> {
    /// Optional separate camera, used by the origin-centered sky draw.
    pub view_projection: Option<[f32; 16]>,
    pub vertices: &'a [[f32; 8]],
    pub specular: Option<&'a [[f32; 3]]>,
    pub diffuse_alpha: Option<&'a [u8]>,
    /// Optional 1-based per-vertex light-key table indices (`0` uses direct
    /// vertex diffuse/specular colours).
    pub light_keys: Option<&'a [u32]>,
    pub mode: SurfaceMode,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
    /// Input is a resolved original power-of-two page; generate native mip levels.
    pub mipmaps: bool,
    pub secondary: Option<SecondaryTexture<'a>>,
}

#[derive(Clone, Copy)]
pub struct SecondaryTexture<'a> {
    pub uv: &'a [[f32; 2]],
    pub diffuse_alpha: u8,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
    pub mipmaps: bool,
}

#[derive(Clone)]
struct GpuLightTable {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    entries: usize,
    generation: u64,
}

/// Counters recorded by the most recent `Renderer::submit` pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubmitStats {
    /// Non-empty draws visited before coalescing (after frustum culling).
    pub input_draws: u32,
    /// `RenderPass::draw` calls recorded.
    pub draw_calls: u32,
    /// `RenderPass::set_pipeline` calls recorded.
    pub pipeline_binds: u32,
    /// `RenderPass::set_bind_group` calls recorded (group 0 and group 1).
    pub bind_group_binds: u32,
    /// `RenderPass::set_vertex_buffer` calls recorded (slot 0 and slot 1).
    pub vertex_buffer_binds: u32,
    /// Non-empty 3D draws skipped by conservative world-space frustum culling.
    pub culled_draws: u32,
    /// Total vertices submitted across all `RenderPass::draw` calls.
    pub submitted_vertices: u32,
}

/// Bind-group-0 layout equivalence class. Modes that share an explicit layout
/// can share a bind group when their camera slot, textures, and sampler match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group0Layout {
    StaticLit,
    Facade,
    Mode(SurfaceMode),
}

fn group0_layout(mode: SurfaceMode) -> Group0Layout {
    match mode {
        SurfaceMode::StaticLit | SurfaceMode::StaticCutout | SurfaceMode::StaticOpaque => {
            Group0Layout::StaticLit
        }
        SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque => Group0Layout::Facade,
        other => Group0Layout::Mode(other),
    }
}

/// Camera uniform equivalence class when `view_projection` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CameraClass {
    WorldFogged,
    TreeFoliage,
}

fn shared_camera_class(mode: SurfaceMode) -> Option<CameraClass> {
    match mode {
        SurfaceMode::Overlay | SurfaceMode::UiDepth => None,
        SurfaceMode::TreeFoliage => Some(CameraClass::TreeFoliage),
        _ => Some(CameraClass::WorldFogged),
    }
}

/// What a shared bind group binds: group-0 layout class, camera slot offset,
/// primary texture, sampler, and optional secondary texture.
type BindKey = (
    Group0Layout,
    u64,
    wgpu::Texture,
    wgpu::Sampler,
    Option<wgpu::Texture>,
);

type Bound = (wgpu::BindGroup, u64);

#[derive(Clone, Default)]
#[allow(clippy::mutable_key_type)]
struct BindCache(HashMap<BindKey, Bound>);

/// Per-`prepare_with` memoization key for immutably borrowed texture slices:
/// `(rgba_ptr, rgba_len, width, height, mipmaps, mmpx, is_facade_window)`.
/// Valid only within one `prepare_with` call while all `&[u8]` slices remain borrowed.
type TextureSliceKey = (usize, usize, u32, u32, bool, bool, bool);
type TextureSliceMemo = HashMap<TextureSliceKey, (wgpu::Texture, wgpu::TextureView)>;

static NEXT_BIND_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn new_bind_id() -> u64 {
    NEXT_BIND_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// GPU surfaces whose textures and bindings persist between frames.
#[derive(Default)]
pub struct PreparedScene {
    draws: Vec<GpuDraw>,
    /// `Renderer::settings_generation` when the draws were made: their
    /// samplers and textures follow the settings of that moment.
    generation: u64,
    light_table: Option<GpuLightTable>,
    /// Shared bind-group cache for `prepare_city` scenes (keyed on this
    /// scene's shared camera buffer), reused across dynamic facade rebinds and
    /// newly populated empty draws. Copy-on-write via `Arc` so unchanged
    /// `prepare_retaining` snapshots avoid cloning the map.
    bind_cache: Arc<BindCache>,
    /// Cumulative number of standalone/patched draws introduced across
    /// incremental `prepare_retaining` refreshes since the last full `prepare_city`.
    patched_draws: u32,
}

impl PreparedScene {
    /// Keep a leading group of world-anchored overlays in the full viewport,
    /// followed by ordinary HUD surfaces in the centred aspect UI viewport.
    pub fn set_world_overlay_prefix(&mut self, count: usize) -> Result<(), String> {
        if count > self.draws.len() {
            return Err("world overlay prefix exceeds prepared draws".into());
        }
        for (index, draw) in self.draws.iter_mut().enumerate() {
            draw.world_overlay = index < count;
        }
        Ok(())
    }
}

struct WindowTextureGpu {
    pixels: Arc<[u8]>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

const NO_PIXEL_CENTRE: u64 = u64::MAX;

/// Where a draw's vertex streams live: slots inside the scene's shared buffers
/// (or `None` when empty with capacity 0).
struct StreamSlots {
    vertices: Option<wgpu::Buffer>,
    vertex_offset: u64,
    vertex_capacity: u64,
    colours: Option<wgpu::Buffer>,
    colour_offset: u64,
    colour_capacity: u64,
}

/// Textures, sampler, and bind group for a non-empty draw. Absent (`None`) on
/// draws prepared with zero vertices so empty draws allocate zero GPU objects.
#[derive(Clone)]
struct DrawResources {
    texture: wgpu::Texture,
    texture_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    bind_group: wgpu::BindGroup,
    bind_id: u64,
    secondary: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl GpuDraw {
    /// A whole-slot camera write puts zeros where the pixel-centre shift lives.
    fn forget_pixel_centre(&self) {
        self.pixel_centre
            .store(NO_PIXEL_CENTRE, std::sync::atomic::Ordering::Relaxed);
    }

    /// The vertex index both streams start at when laid out in lockstep.
    fn first_vertex(&self) -> Option<u32> {
        if !self.vertex_offset.is_multiple_of(STATIC_STRIDE)
            || !self.colour_offset.is_multiple_of(COLOUR_STRIDE)
        {
            return None;
        }
        let first = self.vertex_offset / STATIC_STRIDE;
        (first == self.colour_offset / COLOUR_STRIDE)
            .then(|| u32::try_from(first).ok())
            .flatten()
    }

    /// True when `next`, submitted straight after a run of `total` vertices
    /// starting at `self`, can be merged into the same `RenderPass::draw` call.
    fn continues_into(&self, total: u32, next: &GpuDraw) -> bool {
        if self.mode != next.mode
            || self.mode == SurfaceMode::Stars
            || self.world_overlay != next.world_overlay
            || total.checked_add(next.count).is_none()
        {
            return false;
        }
        let (Some(a), Some(b)) = (&self.resources, &next.resources) else {
            return false;
        };
        if a.bind_id != b.bind_id {
            return false;
        }
        let (Some(va), Some(vb)) = (&self.vertices, &next.vertices) else {
            return false;
        };
        let (Some(ca), Some(cb)) = (&self.colours, &next.colours) else {
            return false;
        };
        va == vb
            && ca == cb
            && self.vertex_offset + u64::from(total) * STATIC_STRIDE == next.vertex_offset
            && self.colour_offset + u64::from(total) * COLOUR_STRIDE == next.colour_offset
            && self
                .first_vertex()
                .is_some_and(|first| first.checked_add(total + next.count).is_some())
    }

    #[cfg(all(test, feature = "capture"))]
    fn texture(&self) -> &wgpu::Texture {
        &self
            .resources
            .as_ref()
            .expect("test draw has GPU resources")
            .texture
    }

    #[cfg(all(test, feature = "capture"))]
    fn sampler(&self) -> &wgpu::Sampler {
        &self
            .resources
            .as_ref()
            .expect("test draw has GPU resources")
            .sampler
    }

    #[cfg(all(test, feature = "capture"))]
    fn secondary_texture(&self) -> Option<&wgpu::Texture> {
        self.resources
            .as_ref()
            .and_then(|res| res.secondary.as_ref().map(|(tex, _)| tex))
    }

    #[cfg(test)]
    fn bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.resources.as_ref().map(|res| &res.bind_group)
    }
}

struct GpuDraw {
    camera: wgpu::Buffer,
    camera_offset: u64,
    /// True when multiple draws share this camera slot (`prepare_city`).
    shared_camera: bool,
    /// The UI pixel-centre shift last written into this draw's camera slot
    /// (`u64::MAX`: none). Any write of the whole slot resets it to zeros.
    pixel_centre: std::sync::atomic::AtomicU64,
    mode: SurfaceMode,
    world_overlay: bool,
    /// Geometry stream: a slot of `vertex_capacity` bytes at `vertex_offset`
    /// in a buffer that `prepare` shares between all its draws (a draw that
    /// outgrows its slot gets a buffer of its own). `None` when empty.
    vertices: Option<wgpu::Buffer>,
    vertex_offset: u64,
    vertex_capacity: u64,
    /// Colour stream: a slot of `colour_capacity` bytes at `colour_offset` in
    /// a buffer that `prepare` shares between all its draws (a draw that
    /// outgrows its slot gets a buffer of its own). `None` when empty.
    colours: Option<wgpu::Buffer>,
    colour_offset: u64,
    colour_capacity: u64,
    count: u32,
    /// Render textures, sampler, and bind group (`None` until non-empty).
    resources: Option<DrawResources>,
    /// True when this draw was placed into the scene's coplanar-safe state
    /// layout (`layout_rank`) and still resides in its original shared slot.
    layout_eligible: bool,
    /// True when this draw can currently be submitted at `layout_rank`.
    state_sorted: bool,
    /// True when every triangle in this draw is degenerate (zero area).
    degenerate: bool,
    /// Position of this draw in the scene's state-sorted layout.
    layout_rank: u32,
    /// Original vertex count and geometry signature at layout time, used to
    /// keep `state_sorted` valid across colour-only, facade-material, and
    /// 1-ULP identity-scale detail visibility updates.
    original_count: u32,
    xz_hash: u64,
    original_y_bounds: [f32; 2],
    original_y_sum: f64,
    /// Conservative world-space AABB `[min, max]` for frustum culling (`None`
    /// when empty, non-finite, or a non-cullable mode like UI/sky/stars).
    world_aabb: Option<Aabb>,
    /// Shared frustum table backing `self.camera`, indexed by `camera_offset / stride`.
    camera_frustums: Arc<CameraFrustumTable>,
}

/// Six conservative clip-space half-space planes `[a, b, c, d]` (`dot >= 0` inside)
/// extracted from a column-major view-projection matrix for WebGPU NDC
/// (`-w <= x <= w`, `-w <= y <= w`, `0 <= z <= w`).
#[derive(Clone, Copy, Debug)]
struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    fn from_view_projection(m: [f32; 16]) -> Option<Self> {
        if !m.iter().all(|v| v.is_finite()) {
            return None;
        }
        let r0 = [m[0], m[4], m[8], m[12]];
        let r1 = [m[1], m[5], m[9], m[13]];
        let r2 = [m[2], m[6], m[10], m[14]];
        let r3 = [m[3], m[7], m[11], m[15]];
        let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let planes = [
            add(r3, r0), // left:   w + x >= 0
            sub(r3, r0), // right:  w - x >= 0
            add(r3, r1), // bottom: w + y >= 0
            sub(r3, r1), // top:    w - y >= 0
            r2,          // near:   z >= 0
            sub(r3, r2), // far:    w - z >= 0
        ];
        if !planes.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        Some(Self { planes })
    }

    #[inline]
    fn intersects_aabb(&self, aabb: &Aabb) -> bool {
        let [lo, hi] = *aabb;
        for &[a, b, c, d] in &self.planes {
            let px = if a >= 0.0 { hi[0] } else { lo[0] };
            let py = if b >= 0.0 { hi[1] } else { lo[1] };
            let pz = if c >= 0.0 { hi[2] } else { lo[2] };
            let max_val = a * px + b * py + c * pz + d;
            // Generous conservative guard band so floating-point rounding or
            // viewport-edge triangles can never clip a visible pixel.
            let scale = a.abs() * px.abs() + b.abs() * py.abs() + c.abs() * pz.abs() + d.abs();
            let eps = 2e-3 * scale + 1e-3;
            if max_val < -eps {
                return false;
            }
        }
        true
    }
}

/// Shared frustum cache for all draws referencing the same camera uniform buffer.
struct CameraFrustumTable {
    stride: u64,
    slots: std::sync::Mutex<Vec<Option<Frustum>>>,
}

impl CameraFrustumTable {
    fn new(stride: u64, slots: Vec<Option<Frustum>>) -> Arc<Self> {
        Arc::new(Self {
            stride: stride.max(1),
            slots: std::sync::Mutex::new(slots),
        })
    }

    fn single(frustum: Option<Frustum>) -> Arc<Self> {
        Self::new(96, vec![frustum])
    }

    fn set_slot(&self, camera_offset: u64, frustum: Option<Frustum>) {
        let idx = (camera_offset / self.stride) as usize;
        if let Ok(mut guard) = self.slots.lock()
            && idx < guard.len()
        {
            guard[idx] = frustum;
        }
    }
}

/// Modes whose vertices are transformed solely by `scene.camera * vec4(pos, 1.0)`
/// in 3D world space without screen-space expansion or UI pixel-centre shift.
#[inline]
fn frustum_cullable(mode: SurfaceMode) -> bool {
    !matches!(
        mode,
        SurfaceMode::Overlay
            | SurfaceMode::UiDepth
            | SurfaceMode::Sky
            | SurfaceMode::Stars
            | SurfaceMode::Clouds
            | SurfaceMode::Celestial
    )
}

fn compute_world_aabb(vertices: &[[f32; 8]]) -> Option<Aabb> {
    if vertices.is_empty() {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in vertices {
        let (x, y, z) = (v[0], v[1], v[2]);
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return None;
        }
        lo[0] = lo[0].min(x);
        lo[1] = lo[1].min(y);
        lo[2] = lo[2].min(z);
        hi[0] = hi[0].max(x);
        hi[1] = hi[1].max(y);
        hi[2] = hi[2].max(z);
    }
    Some([lo, hi])
}

/// A retained copy shares every GPU resource and starts with the pixel-centre
/// shift the original last wrote into the shared camera slot.
impl Clone for GpuDraw {
    fn clone(&self) -> Self {
        Self {
            camera: self.camera.clone(),
            camera_offset: self.camera_offset,
            shared_camera: self.shared_camera,
            pixel_centre: std::sync::atomic::AtomicU64::new(
                self.pixel_centre.load(std::sync::atomic::Ordering::Relaxed),
            ),
            mode: self.mode,
            world_overlay: self.world_overlay,
            vertices: self.vertices.clone(),
            vertex_offset: self.vertex_offset,
            vertex_capacity: self.vertex_capacity,
            colours: self.colours.clone(),
            colour_offset: self.colour_offset,
            colour_capacity: self.colour_capacity,
            count: self.count,
            resources: self.resources.clone(),
            layout_eligible: self.layout_eligible,
            state_sorted: self.state_sorted,
            degenerate: self.degenerate,
            layout_rank: self.layout_rank,
            original_count: self.original_count,
            xz_hash: self.xz_hash,
            original_y_bounds: self.original_y_bounds,
            original_y_sum: self.original_y_sum,
            world_aabb: self.world_aabb,
            camera_frustums: Arc::clone(&self.camera_frustums),
        }
    }
}

/// Modes whose pipeline is opaque (`blend: None`), depth-tested (`LessEqual`),
/// and depth-writing. Two draws of these modes can only produce a different
/// pixel when reordered if their triangles share a depth tie at some pixel.
fn opaque_depth_tested(mode: SurfaceMode) -> bool {
    matches!(
        mode,
        SurfaceMode::StaticOpaque
            | SurfaceMode::StaticCutout
            | SurfaceMode::FacadeOpaque
            | SurfaceMode::FacadeBlend
    )
}

/// True when `mode` is a triangle list and every triangle has zero area
/// (at least two vertices share identical XYZ coordinates).
fn all_degenerate_triangles(mode: SurfaceMode, vertices: &[[f32; 8]]) -> bool {
    if mode == SurfaceMode::Stars || vertices.is_empty() {
        return false;
    }
    let (tris, rem) = vertices.as_chunks::<3>();
    rem.is_empty()
        && tris.iter().all(|tri| {
            tri[0][..3] == tri[1][..3] || tri[1][..3] == tri[2][..3] || tri[0][..3] == tri[2][..3]
        })
}

/// Fast hash of vertex X and Z coordinates (invariant under Y-only ULP rounding).
fn xz_position_hash(vertices: &[[f32; 8]]) -> u64 {
    const MUL: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut state = (vertices.len() as u64).wrapping_mul(MUL);
    for v in vertices {
        let xz = u64::from(v[0].to_bits()) | (u64::from(v[2].to_bits()) << 32);
        state = (state.rotate_left(19) ^ xz).wrapping_mul(MUL);
    }
    state ^ (state >> 31)
}

/// `[min_y, max_y]` and sum of Y coordinates across all vertices.
fn y_stats(vertices: &[[f32; 8]]) -> ([f32; 2], f64) {
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    let mut sum = 0.0f64;
    for v in vertices {
        low = low.min(v[1]);
        high = high.max(v[1]);
        sum += f64::from(v[1]);
    }
    if low <= high {
        ([low, high], sum)
    } else {
        ([0., 0.], 0.0)
    }
}

/// Refresh `degenerate`, `world_aabb`, and `state_sorted` after a draw's vertices change.
fn refresh_layout_state(surface: &mut GpuDraw, mode: SurfaceMode, vertices: &[[f32; 8]]) {
    let degenerate = all_degenerate_triangles(mode, vertices);
    surface.degenerate = degenerate;
    surface.world_aabb = if frustum_cullable(mode) {
        compute_world_aabb(vertices)
    } else {
        None
    };
    if !surface.layout_eligible {
        surface.state_sorted = false;
        return;
    }
    if vertices.is_empty() || degenerate {
        surface.state_sorted = true;
        return;
    }
    let count = vertices.len() as u32;
    if count != surface.original_count
        || u64::from(count) * STATIC_STRIDE > surface.vertex_capacity
        || xz_position_hash(vertices) != surface.xz_hash
    {
        surface.state_sorted = false;
        return;
    }
    let ([low, high], sum) = y_stats(vertices);
    let tol = 1e-3;
    let sum_tol = (vertices.len() as f64) * 1e-4;
    surface.state_sorted = (low - surface.original_y_bounds[0]).abs() <= tol
        && (high - surface.original_y_bounds[1]).abs() <= tol
        && (sum - surface.original_y_sum).abs() <= sum_tol;
}

/// Precomputed vertex geometry metadata collected in one pass during `prepare_with`.
#[derive(Clone, Copy, Default)]
struct DrawGeometryMeta {
    all_finite: bool,
    degenerate: bool,
    xz_hash: u64,
    y_bounds: [f32; 2],
    y_sum: f64,
    world_aabb: Option<Aabb>,
}

fn analyze_draw_geometry(
    mode: SurfaceMode,
    vertices: &[[f32; 8]],
    need_layout_sig: bool,
) -> DrawGeometryMeta {
    if vertices.is_empty() {
        return DrawGeometryMeta {
            all_finite: true,
            degenerate: false,
            xz_hash: 0,
            y_bounds: [0., 0.],
            y_sum: 0.0,
            world_aabb: None,
        };
    }
    let degenerate = all_degenerate_triangles(mode, vertices);
    let cullable = frustum_cullable(mode);
    if !need_layout_sig {
        return DrawGeometryMeta {
            all_finite: false,
            degenerate,
            xz_hash: 0,
            y_bounds: [0., 0.],
            y_sum: 0.0,
            world_aabb: if cullable {
                compute_world_aabb(vertices)
            } else {
                None
            },
        };
    }
    const MUL: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut state = (vertices.len() as u64).wrapping_mul(MUL);
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut sum = 0.0f64;
    let mut all_finite = true;
    for v in vertices {
        let (x, y, z) = (v[0], v[1], v[2]);
        all_finite &= x.is_finite() && y.is_finite() && z.is_finite();
        let xz = u64::from(x.to_bits()) | (u64::from(z.to_bits()) << 32);
        state = (state.rotate_left(19) ^ xz).wrapping_mul(MUL);
        lo[0] = lo[0].min(x);
        lo[1] = lo[1].min(y);
        lo[2] = lo[2].min(z);
        hi[0] = hi[0].max(x);
        hi[1] = hi[1].max(y);
        hi[2] = hi[2].max(z);
        sum += f64::from(y);
    }
    let y_bounds = if lo[1] <= hi[1] {
        [lo[1], hi[1]]
    } else {
        [0., 0.]
    };
    DrawGeometryMeta {
        all_finite,
        degenerate,
        xz_hash: state ^ (state >> 31),
        y_bounds,
        y_sum: sum,
        world_aabb: (cullable && all_finite).then_some([lo, hi]),
    }
}

/// Half-margin added around each triangle's 3D bounding box when checking
/// whether two opaque draws could have coplanar or touching surfaces.
const STATE_SORT_MARGIN: f32 = 0.25;
const BVH_LEAF_SIZE: usize = 4;

type Aabb = [[f32; 3]; 2];

struct LayoutKey<'a> {
    opaque: bool,
    mode: SurfaceMode,
    bind_id: u64,
    vertices: &'a [[f32; 8]],
}

#[inline]
fn boxes_overlap(a: &Aabb, b: &Aabb) -> bool {
    a[0][0] <= b[1][0]
        && b[0][0] <= a[1][0]
        && a[0][1] <= b[1][1]
        && b[0][1] <= a[1][1]
        && a[0][2] <= b[1][2]
        && b[0][2] <= a[1][2]
}

#[inline]
fn box_extent_sum(b: &Aabb) -> f32 {
    (b[1][0] - b[0][0]) + (b[1][1] - b[0][1]) + (b[1][2] - b[0][2])
}

#[derive(Clone, Copy)]
struct BvhNode {
    bbox: Aabb,
    /// When `count > 0`, leaf covering `all_tris[first..first + count]`.
    /// When `count == 0`, internal node with left child `node_idx + 1` and right child `first`.
    first: u32,
    count: u32,
}

fn build_bvh_node(tris: &mut [Aabb], first: u32, depth: u32, nodes: &mut Vec<BvhNode>) {
    let first_box = tris[0];
    let mut bmin = first_box[0];
    let mut bmax = first_box[1];
    let count = tris.len();
    if count <= BVH_LEAF_SIZE {
        for b in &tris[1..] {
            bmin[0] = bmin[0].min(b[0][0]);
            bmin[1] = bmin[1].min(b[0][1]);
            bmin[2] = bmin[2].min(b[0][2]);
            bmax[0] = bmax[0].max(b[1][0]);
            bmax[1] = bmax[1].max(b[1][1]);
            bmax[2] = bmax[2].max(b[1][2]);
        }
        nodes.push(BvhNode {
            bbox: [bmin, bmax],
            first,
            count: count as u32,
        });
        return;
    }
    let mut cmin = [bmin[0] + bmax[0], bmin[1] + bmax[1], bmin[2] + bmax[2]];
    let mut cmax = cmin;
    for b in &tris[1..] {
        bmin[0] = bmin[0].min(b[0][0]);
        bmin[1] = bmin[1].min(b[0][1]);
        bmin[2] = bmin[2].min(b[0][2]);
        bmax[0] = bmax[0].max(b[1][0]);
        bmax[1] = bmax[1].max(b[1][1]);
        bmax[2] = bmax[2].max(b[1][2]);
        let cx = b[0][0] + b[1][0];
        let cy = b[0][1] + b[1][1];
        let cz = b[0][2] + b[1][2];
        cmin[0] = cmin[0].min(cx);
        cmin[1] = cmin[1].min(cy);
        cmin[2] = cmin[2].min(cz);
        cmax[0] = cmax[0].max(cx);
        cmax[1] = cmax[1].max(cy);
        cmax[2] = cmax[2].max(cz);
    }
    let bbox = [bmin, bmax];
    let mid = if depth >= 40 {
        count / 2
    } else {
        let ext = [cmax[0] - cmin[0], cmax[1] - cmin[1], cmax[2] - cmin[2]];
        let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
            0
        } else if ext[1] >= ext[2] {
            1
        } else {
            2
        };
        if ext[axis] > 0.0 {
            let split_val = 0.5 * (cmin[axis] + cmax[axis]);
            let mut i = 0;
            let mut j = count;
            while i < j {
                if tris[i][0][axis] + tris[i][1][axis] < split_val {
                    i += 1;
                } else {
                    j -= 1;
                    tris.swap(i, j);
                }
            }
            if i == 0 || i == count { count / 2 } else { i }
        } else {
            count / 2
        }
    };
    let node_idx = nodes.len();
    nodes.push(BvhNode {
        bbox,
        first: 0,
        count: 0,
    });
    let (left, right) = tris.split_at_mut(mid);
    build_bvh_node(left, first, depth + 1, nodes);
    let right_idx = nodes.len() as u32;
    nodes[node_idx].first = right_idx;
    build_bvh_node(right, first + mid as u32, depth + 1, nodes);
}

fn bvhs_overlap(
    tris: &[Aabb],
    nodes: &[BvhNode],
    root_a: u32,
    root_b: u32,
    overflow_stack: &mut Vec<(u32, u32)>,
) -> bool {
    let na0 = &nodes[root_a as usize];
    let nb0 = &nodes[root_b as usize];
    if na0.count > 0 && nb0.count > 0 {
        let ta = &tris[na0.first as usize..(na0.first + na0.count) as usize];
        let tb = &tris[nb0.first as usize..(nb0.first + nb0.count) as usize];
        for ba in ta {
            if !boxes_overlap(ba, &nb0.bbox) {
                continue;
            }
            for bb in tb {
                if boxes_overlap(ba, bb) {
                    return true;
                }
            }
        }
        return false;
    }

    let mut local = [(0u32, 0u32); 64];
    let mut top = 1usize;
    local[0] = (root_a, root_b);
    overflow_stack.clear();

    #[inline]
    fn push_pair(
        local: &mut [(u32, u32); 64],
        top: &mut usize,
        overflow: &mut Vec<(u32, u32)>,
        pair: (u32, u32),
    ) {
        if *top < local.len() {
            local[*top] = pair;
            *top += 1;
        } else {
            overflow.push(pair);
        }
    }

    loop {
        let (ia, ib) = if let Some(pair) = overflow_stack.pop() {
            pair
        } else if top > 0 {
            top -= 1;
            local[top]
        } else {
            return false;
        };
        let na = &nodes[ia as usize];
        let nb = &nodes[ib as usize];
        match (na.count > 0, nb.count > 0) {
            (true, true) => {
                let ta = &tris[na.first as usize..(na.first + na.count) as usize];
                let tb = &tris[nb.first as usize..(nb.first + nb.count) as usize];
                for ba in ta {
                    if !boxes_overlap(ba, &nb.bbox) {
                        continue;
                    }
                    for bb in tb {
                        if boxes_overlap(ba, bb) {
                            return true;
                        }
                    }
                }
            }
            (true, false) => {
                let right = nb.first;
                if boxes_overlap(&na.bbox, &nodes[right as usize].bbox) {
                    push_pair(&mut local, &mut top, overflow_stack, (ia, right));
                }
                let left = ib + 1;
                if boxes_overlap(&na.bbox, &nodes[left as usize].bbox) {
                    push_pair(&mut local, &mut top, overflow_stack, (ia, left));
                }
            }
            (false, true) => {
                let right = na.first;
                if boxes_overlap(&nodes[right as usize].bbox, &nb.bbox) {
                    push_pair(&mut local, &mut top, overflow_stack, (right, ib));
                }
                let left = ia + 1;
                if boxes_overlap(&nodes[left as usize].bbox, &nb.bbox) {
                    push_pair(&mut local, &mut top, overflow_stack, (left, ib));
                }
            }
            (false, false) => {
                if box_extent_sum(&na.bbox) >= box_extent_sum(&nb.bbox) {
                    let right = na.first;
                    if boxes_overlap(&nodes[right as usize].bbox, &nb.bbox) {
                        push_pair(&mut local, &mut top, overflow_stack, (right, ib));
                    }
                    let left = ia + 1;
                    if boxes_overlap(&nodes[left as usize].bbox, &nb.bbox) {
                        push_pair(&mut local, &mut top, overflow_stack, (left, ib));
                    }
                } else {
                    let right = nb.first;
                    if boxes_overlap(&na.bbox, &nodes[right as usize].bbox) {
                        push_pair(&mut local, &mut top, overflow_stack, (ia, right));
                    }
                    let left = ib + 1;
                    if boxes_overlap(&na.bbox, &nodes[left as usize].bbox) {
                        push_pair(&mut local, &mut top, overflow_stack, (ia, left));
                    }
                }
            }
        }
    }
}

/// Coplanar-safe draw order for a scene's non-empty draws.
///
/// Non-opaque draws keep their exact scene positions as barriers. Between two
/// barriers, opaque depth-tested draws are grouped by `(mode, bind_id)` via
/// topological sort while preserving the original relative order between:
/// - any two draws of the same state, and
/// - any two draws of different states that have a pair of non-degenerate
///   triangles whose 3D bounding boxes overlap within `2 * margin`.
fn layout_order(keys: &[LayoutKey<'_>], margin: f32) -> Vec<usize> {
    let mut out = Vec::with_capacity(keys.len());
    let mut run = Vec::new();
    for (position, key) in keys.iter().enumerate() {
        if key.opaque {
            run.push(position);
        } else {
            out.extend(schedule_opaque_run(keys, &run, margin));
            run.clear();
            out.push(position);
        }
    }
    out.extend(schedule_opaque_run(keys, &run, margin));
    out
}

/// Find every cross-state draw pair `(a, b)` (`a < b`) in `run` that has at
/// least one pair of non-degenerate triangles whose expanded 3D AABBs overlap.
///
/// Extracts expanded triangle AABBs into one flat array while computing draw
/// bounds, runs draw-level sweep-and-prune on `min_x` to emit each overlapping
/// cross-state draw pair once, then lazily builds compact per-draw BVHs inside
/// one flat node array only for draws with at least one overlapping neighbour
/// and runs exact dual-tree overlap tests.
fn close_cross_state_pairs(
    keys: &[LayoutKey<'_>],
    run: &[usize],
    group: &[usize],
    margin: f32,
) -> Vec<(u32, u32)> {
    #[derive(Clone, Copy)]
    struct SweepBox {
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        min_z: f32,
        max_z: f32,
        idx: u32,
        group: u32,
    }

    let total_tri_cap: usize = run.iter().map(|&p| keys[p].vertices.len() / 3).sum();
    let mut all_tris: Vec<Aabb> = Vec::with_capacity(total_tri_cap);
    let mut tri_ranges: Vec<(u32, u32)> = Vec::with_capacity(run.len());
    let mut active: Vec<SweepBox> = Vec::with_capacity(run.len());

    for (i, &p) in run.iter().enumerate() {
        let verts = keys[p].vertices;
        let start = all_tris.len() as u32;
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for tri in verts.as_chunks::<3>().0 {
            if tri[0][..3] == tri[1][..3]
                || tri[1][..3] == tri[2][..3]
                || tri[0][..3] == tri[2][..3]
            {
                continue;
            }
            let tlo = [
                tri[0][0].min(tri[1][0]).min(tri[2][0]) - margin,
                tri[0][1].min(tri[1][1]).min(tri[2][1]) - margin,
                tri[0][2].min(tri[1][2]).min(tri[2][2]) - margin,
            ];
            let thi = [
                tri[0][0].max(tri[1][0]).max(tri[2][0]) + margin,
                tri[0][1].max(tri[1][1]).max(tri[2][1]) + margin,
                tri[0][2].max(tri[1][2]).max(tri[2][2]) + margin,
            ];
            lo[0] = lo[0].min(tlo[0]);
            lo[1] = lo[1].min(tlo[1]);
            lo[2] = lo[2].min(tlo[2]);
            hi[0] = hi[0].max(thi[0]);
            hi[1] = hi[1].max(thi[1]);
            hi[2] = hi[2].max(thi[2]);
            all_tris.push([tlo, thi]);
        }
        let count = all_tris.len() as u32 - start;
        tri_ranges.push((start, count));
        if count > 0 {
            active.push(SweepBox {
                min_x: lo[0],
                max_x: hi[0],
                min_y: lo[1],
                max_y: hi[1],
                min_z: lo[2],
                max_z: hi[2],
                idx: i as u32,
                group: group[i] as u32,
            });
        }
    }
    if active.len() <= 1 {
        return Vec::new();
    }
    active.sort_unstable_by(|a, b| a.min_x.total_cmp(&b.min_x));
    let mut candidates: Vec<(u32, u32)> = Vec::new();
    let mut needs_bvh = vec![false; run.len()];
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for i in 0..active.len() {
        let a = active[i];
        for &b in &active[i + 1..] {
            if b.min_x > a.max_x {
                break;
            }
            if a.group == b.group {
                continue;
            }
            if a.min_z <= b.max_z && b.min_z <= a.max_z && a.min_y <= b.max_y && b.min_y <= a.max_y
            {
                let (da, db) = if a.idx < b.idx {
                    (a.idx, b.idx)
                } else {
                    (b.idx, a.idx)
                };
                if tri_ranges[da as usize].1 == 1 && tri_ranges[db as usize].1 == 1 {
                    pairs.push((da, db));
                } else {
                    needs_bvh[da as usize] = true;
                    needs_bvh[db as usize] = true;
                    candidates.push((da, db));
                }
            }
        }
    }
    if !candidates.is_empty() {
        let mut nodes: Vec<BvhNode> = Vec::with_capacity(all_tris.len() / 2 + run.len());
        let mut roots = vec![u32::MAX; run.len()];
        for i in 0..run.len() {
            if needs_bvh[i] {
                let (start, count) = tri_ranges[i];
                roots[i] = nodes.len() as u32;
                let s = start as usize;
                let e = s + count as usize;
                build_bvh_node(&mut all_tris[s..e], start, 0, &mut nodes);
            }
        }
        let mut overflow = Vec::new();
        for &(da, db) in &candidates {
            if bvhs_overlap(
                &all_tris,
                &nodes,
                roots[da as usize],
                roots[db as usize],
                &mut overflow,
            ) {
                pairs.push((da, db));
            }
        }
    }
    pairs.sort_unstable();
    pairs
}

fn schedule_opaque_run(keys: &[LayoutKey<'_>], run: &[usize], margin: f32) -> Vec<usize> {
    let n = run.len();
    if n <= 1 {
        return run.to_vec();
    }
    let mut state_ids: HashMap<(SurfaceMode, u64), usize> = HashMap::new();
    let mut group_mode: Vec<SurfaceMode> = Vec::new();
    let mut group = Vec::with_capacity(n);
    for &pos in run {
        let key = (keys[pos].mode, keys[pos].bind_id);
        let id = *state_ids.entry(key).or_insert_with(|| {
            let id = group_mode.len();
            group_mode.push(key.0);
            id
        });
        group.push(id);
    }
    let groups = group_mode.len();
    if groups <= 1 {
        return run.to_vec();
    }
    let pairs = close_cross_state_pairs(keys, run, &group, margin);
    if pairs.is_empty() {
        // No cross-state conflicts: every group is unblocked, so emit each
        // group intact, chaining matching pipeline modes then earliest scene index.
        let mut by_group: Vec<Vec<usize>> = vec![Vec::new(); groups];
        for (i, &g) in group.iter().enumerate() {
            by_group[g].push(run[i]);
        }
        let mut emitted = vec![false; groups];
        let mut out = Vec::with_capacity(n);
        let mut last_mode: Option<SurfaceMode> = None;
        for _ in 0..groups {
            let mut best: Option<usize> = None;
            for g in 0..groups {
                if emitted[g] {
                    continue;
                }
                let matches_mode = last_mode == Some(group_mode[g]);
                let take = match best {
                    None => true,
                    Some(prev) => matches_mode && last_mode != Some(group_mode[prev]),
                };
                if take {
                    best = Some(g);
                    if matches_mode {
                        break;
                    }
                }
            }
            let g = best.expect("remaining group exists");
            emitted[g] = true;
            last_mode = Some(group_mode[g]);
            out.extend_from_slice(&by_group[g]);
        }
        return out;
    }
    let mut successors: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut waiting = vec![0u32; n];
    let mut cross_waiting = vec![0u32; n];
    let mut cross_blocked = vec![0usize; groups];
    let mut last_in_group: Vec<Option<u32>> = vec![None; groups];
    for (i, &g) in group.iter().enumerate() {
        if let Some(prev) = last_in_group[g] {
            successors[prev as usize].push(i as u32);
            waiting[i] += 1;
        }
        last_in_group[g] = Some(i as u32);
    }
    for &(first, second) in &pairs {
        let second_idx = second as usize;
        successors[first as usize].push(second);
        waiting[second_idx] += 1;
        if cross_waiting[second_idx] == 0 {
            cross_blocked[group[second_idx]] += 1;
        }
        cross_waiting[second_idx] += 1;
    }

    // Because nodes within each group form a strict linear chain in scene order,
    // at most one node per group can have `waiting == 0` at any instant.
    use std::cmp::Reverse;
    let mut ready: Vec<Option<usize>> = vec![None; groups];
    for i in 0..n {
        if waiting[i] == 0 {
            ready[group[i]] = Some(i);
        }
    }

    let mut out = Vec::with_capacity(n);
    let mut active: Option<usize> = None;
    let mut last_mode: Option<SurfaceMode> = None;
    while out.len() < n {
        let g = match active {
            Some(g) if ready[g].is_some() => g,
            _ => {
                // Pick the next ready state: prefer states with zero remaining
                // cross-state blockers (so the entire state emits in one call),
                // then matching pipeline mode, then earliest scene position.
                let mut best = None;
                for g in 0..groups {
                    if let Some(first) = ready[g] {
                        let key = (
                            cross_blocked[g] == 0,
                            last_mode == Some(group_mode[g]),
                            Reverse(first),
                        );
                        if best.is_none_or(|(_, best_key)| key > best_key) {
                            best = Some((g, key));
                        }
                    }
                }
                best.expect("conflict graph is a DAG (all edges go forward)")
                    .0
            }
        };
        active = Some(g);
        last_mode = Some(group_mode[g]);
        let node = ready[g].take().unwrap();
        out.push(run[node]);
        for &next in &successors[node] {
            let next = next as usize;
            if group[next] != g {
                cross_waiting[next] -= 1;
                if cross_waiting[next] == 0 {
                    cross_blocked[group[next]] -= 1;
                }
            }
            waiting[next] -= 1;
            if waiting[next] == 0 {
                ready[group[next]] = Some(next);
            }
        }
    }
    out
}

/// Optional CPU timings for command encoding (including finish) and queue submit.
pub type SubmissionProfile = Arc<dyn Fn(std::time::Duration, std::time::Duration) + Send + Sync>;

/// The exact bytes passed to the GPU upload. Original borrows the original
/// slice; enhanced UI validates before allocating the enlarged image.
fn texture_upload_pixels(
    width: u32,
    height: u32,
    rgba: &[u8],
    mmpx: bool,
    max_dimension: u32,
) -> Result<(u32, u32, std::borrow::Cow<'_, [u8]>), String> {
    if !mmpx {
        return Ok((width, height, std::borrow::Cow::Borrowed(rgba)));
    }
    let output_width = width.checked_mul(2).ok_or("MMPX width overflow")?;
    let output_height = height.checked_mul(2).ok_or("MMPX height overflow")?;
    if width == 0 || height == 0 || output_width > max_dimension || output_height > max_dimension {
        return Err("MMPX UI texture exceeds device texture dimensions".into());
    }
    if u64::from(width) * u64::from(height) * 4 != rgba.len() as u64 {
        return Err("MMPX UI texture RGBA length mismatch".into());
    }
    Ok((
        output_width,
        output_height,
        std::borrow::Cow::Owned(crate::mmpx::scale2x(width, height, rgba)),
    ))
}

#[cfg(test)]
mod ui_mmpx_upload_tests {
    use super::*;
    #[test]
    fn original_upload_bytes_and_dimensions_are_unchanged() {
        let rgba: Vec<_> = (0..48).collect();
        let (width, height, pixels) = texture_upload_pixels(3, 4, &rgba, false, 8192).unwrap();
        assert_eq!((width, height), (3, 4));
        assert_eq!(pixels.as_ref(), rgba);
        assert!(matches!(pixels, std::borrow::Cow::Borrowed(_)));
        assert_eq!(pixels.as_ptr(), rgba.as_ptr());
    }
    #[test]
    fn enhanced_upload_doubles_dimensions_and_preserves_palette() {
        let rgba = [12, 34, 56, 0].repeat(6);
        let (width, height, pixels) = texture_upload_pixels(3, 2, &rgba, true, 8192).unwrap();
        assert_eq!((width, height), (6, 4));
        assert_eq!(pixels.as_ref(), [12, 34, 56, 0].repeat(24));
        assert!(texture_upload_pixels(3, 2, &rgba, true, 4).is_err());
        assert!(texture_upload_pixels(3, 2, &rgba[..4], true, 8192).is_err());
    }
}

/// Test processes create many independent Vulkan instances on parallel
/// threads. With `VK_EXT_debug_utils` on (wgpu's default in debug-assertion
/// builds), every labelled object calls `vkSetDebugUtilsObjectNameEXT` through
/// the Vulkan loader, which looks the device's instance up in loader-global
/// state without synchronising against another thread's instance creation,
/// adapter enumeration or ICD unload. The race segfaults inside `libvulkan.so.1`
/// (issues #844 and #1415), and no test can hold a lock around every thread's
/// GPU calls. So on Linux, test instances do not request the extension: object
/// names and the debug messenger are the only things lost, and validation
/// still runs. Release players never enable the flag.
#[cfg(any(test, feature = "test-support"))]
pub fn without_debug_utils_for_tests(descriptor: &mut wgpu::InstanceDescriptor) {
    if cfg!(target_os = "linux") {
        descriptor.flags.remove(wgpu::InstanceFlags::DEBUG);
    }
}

struct PipelineLayouts {
    shader: wgpu::ShaderModule,
    single_tex: wgpu::PipelineLayout,
    static_lit: wgpu::PipelineLayout,
    facade: wgpu::PipelineLayout,
    water_multi: wgpu::PipelineLayout,
    scaled_star: wgpu::PipelineLayout,
}

struct SurfacePipelines {
    pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    ui_depth_pipeline: wgpu::RenderPipeline,
    single_sample_ui: Option<[wgpu::RenderPipeline; 2]>,
    static_pipeline: wgpu::RenderPipeline,
    static_cutout_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    result_particle_pipeline: wgpu::RenderPipeline,
    result_firework_pipeline: wgpu::RenderPipeline,
    halo_pipeline: wgpu::RenderPipeline,
    light_pool_volume_pipeline: wgpu::RenderPipeline,
    light_pool_glow_pipeline: wgpu::RenderPipeline,
    chimney_smoke_pipeline: wgpu::RenderPipeline,
    tree_foliage_pipeline: wgpu::RenderPipeline,
    celestial_pipeline: wgpu::RenderPipeline,
    cloud_pipeline: wgpu::RenderPipeline,
    static_opaque_pipeline: wgpu::RenderPipeline,
    facade_pipeline: wgpu::RenderPipeline,
    facade_opaque_pipeline: wgpu::RenderPipeline,
    landlord_medallion_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    water_fallback_pipeline: wgpu::RenderPipeline,
    water_first_pipeline: wgpu::RenderPipeline,
    water_quality_pipeline: wgpu::RenderPipeline,
}

pub struct Renderer {
    pub submission_profile: Option<SubmissionProfile>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
    sample_count: u32,
    pipeline_layouts: PipelineLayouts,
    pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    ui_depth_pipeline: wgpu::RenderPipeline,
    single_sample_ui: Option<[wgpu::RenderPipeline; 2]>,
    static_pipeline: wgpu::RenderPipeline,
    static_cutout_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    star_size: Option<wgpu::Buffer>,
    result_particle_pipeline: wgpu::RenderPipeline,
    result_firework_pipeline: wgpu::RenderPipeline,
    halo_pipeline: wgpu::RenderPipeline,
    light_pool_volume_pipeline: wgpu::RenderPipeline,
    light_pool_glow_pipeline: wgpu::RenderPipeline,
    chimney_smoke_pipeline: wgpu::RenderPipeline,
    tree_foliage_pipeline: wgpu::RenderPipeline,
    celestial_pipeline: wgpu::RenderPipeline,
    cloud_pipeline: wgpu::RenderPipeline,
    static_opaque_pipeline: wgpu::RenderPipeline,
    facade_pipeline: wgpu::RenderPipeline,
    facade_opaque_pipeline: wgpu::RenderPipeline,
    landlord_medallion_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    water_fallback_pipeline: wgpu::RenderPipeline,
    water_first_pipeline: wgpu::RenderPipeline,
    water_quality_pipeline: wgpu::RenderPipeline,
    light_table_layout: wgpu::BindGroupLayout,
    empty_light_table: wgpu::BindGroup,
    texture_cache: RefCell<TextureCache>,
    /// Counts the changes of settings that alter what a prepared scene
    /// contains (texture overrides, UI filter, aspect UI, anisotropy).
    settings_generation: u64,
    texture_overrides: Option<crate::texture_override::OverrideIndex>,
    window_texture: RefCell<Option<WindowTextureGpu>>,
    surface_sampler: wgpu::Sampler,
    ui_mmpx: bool,
    aspect_ui: bool,
    anisotropic_surface_sampler: Option<wgpu::Sampler>,
    /// Submit-time opaque draw state sorting (enabled by default; override with
    /// `OPENMT2001_STATE_SORT=0` or `set_state_sort`).
    state_sort: Cell<bool>,
    state_sort_margin: Cell<f32>,
    /// Submit-time conservative world-space frustum culling (enabled by default;
    /// override with `OPENMT2001_FRUSTUM_CULL=0` or `set_frustum_cull`).
    frustum_cull: Cell<bool>,
    submit_stats: Cell<SubmitStats>,
    /// Overlay passes are recorded into `batch` instead of being submitted one by one.
    batching: Cell<bool>,
    batch: RefCell<Option<PendingBatch>>,
    /// Number of GPU render passes encoded by the most recent `flush_batch`.
    last_batch_render_passes: Cell<u32>,
    #[cfg(any(test, feature = "capture"))]
    bypass_texture_cache: std::cell::Cell<bool>,
}

struct PendingDrawItem {
    draw: GpuDraw,
    total: u32,
    viewport: Option<[u32; 4]>,
    light_table: Option<wgpu::BindGroup>,
}

struct PendingPass {
    target: wgpu::TextureView,
    depth: wgpu::TextureView,
    preserve_depth: bool,
    /// True once this pass includes any draw that tests or writes depth
    /// (anything other than `SurfaceMode::Overlay`).
    uses_depth: bool,
    items: Vec<PendingDrawItem>,
}

/// Overlay (UI) passes deferred until `flush_batch`. Consecutive pure-`Overlay`
/// passes on the same target (which neither read nor write depth) coalesce into
/// one `wgpu::RenderPass`, reducing Metal/GPU render-pass load/store overhead
/// while keeping every pixel bit-identical to one submit per pass.
struct PendingBatch {
    passes: Vec<PendingPass>,
    /// Camera slots (buffer, byte offset) read by a recorded pass.
    camera_slots: HashMap<wgpu::Buffer, Vec<u64>>,
    /// Vertex buffers read by a recorded pass.
    vertex_buffers: HashSet<wgpu::Buffer>,
    encode: std::time::Duration,
}
const CAMERA_SLOT_BYTES: u64 = 96;

fn build_surface_pipelines(
    device: &wgpu::Device,
    layouts: &PipelineLayouts,
    use_scaled_stars: bool,
    sample_count: u32,
) -> SurfacePipelines {
    let make_pipeline = |mode: SurfaceMode, sample_count| {
        let scaled_stars = mode == SurfaceMode::Stars && use_scaled_stars;
        let water = matches!(
            mode,
            SurfaceMode::WaterBase
                | SurfaceMode::WaterFallback
                | SurfaceMode::WaterFirst
                | SurfaceMode::WaterQuality
        );
        use crate::water::multitexture::{Material, Pass};
        let water_material = match mode {
            SurfaceMode::WaterFirst => Some(Material::original(Pass::First)),
            SurfaceMode::WaterQuality => Some(Material::original(Pass::Quality)),
            _ => None,
        };
        let static_lit = matches!(
            mode,
            SurfaceMode::Sky
                | SurfaceMode::Celestial
                | SurfaceMode::StaticLit
                | SurfaceMode::StaticCutout
                | SurfaceMode::StaticOpaque
                | SurfaceMode::FacadeOpaque
                | SurfaceMode::FacadeBlend
                | SurfaceMode::LandlordMedallion
        );
        let blend = if let Some(material) = water_material {
            let factor = |offset| match material.field(offset).unwrap() {
                1 => wgpu::BlendFactor::Zero,
                2 => wgpu::BlendFactor::One,
                4 => wgpu::BlendFactor::Src,
                _ => unreachable!("original water blend selector"),
            };
            let component = wgpu::BlendComponent {
                src_factor: factor(0x3c),
                dst_factor: factor(0x40),
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        } else if matches!(
            mode,
            SurfaceMode::Diagnostic
                | SurfaceMode::StaticOpaque
                | SurfaceMode::FacadeOpaque
                | SurfaceMode::StaticCutout
                | SurfaceMode::FacadeBlend
        ) {
            None
        } else {
            let component = wgpu::BlendComponent {
                src_factor: if mode == SurfaceMode::LightPoolVolume {
                    wgpu::BlendFactor::Dst
                } else if matches!(mode, SurfaceMode::Clouds | SurfaceMode::TreeFoliage) {
                    wgpu::BlendFactor::One
                } else if mode != SurfaceMode::WaterFallback {
                    wgpu::BlendFactor::SrcAlpha
                } else {
                    wgpu::BlendFactor::Zero
                },
                dst_factor: if mode == SurfaceMode::LightPoolVolume {
                    wgpu::BlendFactor::SrcAlpha
                } else if mode == SurfaceMode::TreeFoliage {
                    wgpu::BlendFactor::Zero
                } else if matches!(
                    mode,
                    SurfaceMode::Clouds
                        | SurfaceMode::ResultFireworks
                        | SurfaceMode::LightHalos
                        | SurfaceMode::LightPoolGlow
                ) {
                    wgpu::BlendFactor::One
                } else if mode != SurfaceMode::WaterFallback {
                    wgpu::BlendFactor::OneMinusSrcAlpha
                } else {
                    wgpu::BlendFactor::Src
                },
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        };
        const STATIC_ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x3,
            2 => Float32x2,
            4 => Float32x2,
            5 => Float32
        ];
        const LIT_STATIC_ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x3,
            2 => Float32x2,
            4 => Float32x2,
            5 => Float32,
            6 => Uint32
        ];
        let uses_light_table = mode_supports_light_table(mode);
        let layout = if matches!(mode, SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque) {
            &layouts.facade
        } else if uses_light_table {
            &layouts.static_lit
        } else if matches!(
            mode,
            SurfaceMode::Clouds | SurfaceMode::WaterFirst | SurfaceMode::WaterQuality
        ) {
            &layouts.water_multi
        } else if scaled_stars {
            &layouts.scaled_star
        } else {
            &layouts.single_tex
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene surfaces"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &layouts.shader,
                entry_point: Some(if scaled_stars {
                    "star_vertex"
                } else if uses_light_table {
                    "lit_vertex_main"
                } else {
                    "vertex_main"
                }),
                compilation_options: wgpu::PipelineCompilationOptions {
                    // Only single-sample attachments, as in the original: the
                    // offset puts pixel-aligned edges on pixel centers, so
                    // multisampling would blend every UI and screen edge.
                    constants: if sample_count == 1
                        && matches!(mode, SurfaceMode::Overlay | SurfaceMode::UiDepth)
                    {
                        &[("d3d_pixel_centers", 1.)]
                    } else {
                        &[]
                    },
                    ..Default::default()
                },
                // Two streams: geometry (plus light key) that only moves
                // with the scene, and direct colours for unkeyed vertices.
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: STATIC_STRIDE,
                        step_mode: if scaled_stars {
                            wgpu::VertexStepMode::Instance
                        } else {
                            wgpu::VertexStepMode::Vertex
                        },
                        attributes: if uses_light_table {
                            LIT_STATIC_ATTRS
                        } else {
                            STATIC_ATTRS
                        },
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: COLOUR_STRIDE,
                        step_mode: if scaled_stars {
                            wgpu::VertexStepMode::Instance
                        } else {
                            wgpu::VertexStepMode::Vertex
                        },
                        attributes: &[
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x3,
                                offset: 0,
                                shader_location: 1,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x3,
                                offset: 12,
                                shader_location: 3,
                            },
                        ],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: if mode == SurfaceMode::Stars && !scaled_stars {
                    wgpu::PrimitiveTopology::PointList
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                // D3D CULL_CW discards clockwise screen triangles.
                cull_mode: (static_lit
                    || matches!(
                        mode,
                        SurfaceMode::LightPoolVolume | SurfaceMode::LightPoolGlow
                    ))
                .then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(!matches!(
                    mode,
                    SurfaceMode::WaterBase
                        | SurfaceMode::Sky
                        | SurfaceMode::Clouds
                        | SurfaceMode::Stars
                        | SurfaceMode::ResultParticles
                        | SurfaceMode::ResultFireworks
                        | SurfaceMode::LightHalos
                        | SurfaceMode::LightPoolVolume
                        | SurfaceMode::LightPoolGlow
                        | SurfaceMode::ChimneySmoke
                        | SurfaceMode::Celestial
                        | SurfaceMode::Overlay
                        | SurfaceMode::LandlordMedallion
                )),
                depth_compare: Some(
                    if water
                        || matches!(
                            mode,
                            SurfaceMode::Clouds
                                | SurfaceMode::Stars
                                | SurfaceMode::Celestial
                                | SurfaceMode::Overlay
                        )
                    {
                        wgpu::CompareFunction::Always
                    } else if static_lit
                        || matches!(
                            mode,
                            SurfaceMode::UiDepth
                                | SurfaceMode::TreeFoliage
                                | SurfaceMode::ResultFireworks
                                | SurfaceMode::LightHalos
                                | SurfaceMode::LightPoolVolume
                                | SurfaceMode::LightPoolGlow
                                | SurfaceMode::ChimneySmoke
                        )
                    {
                        wgpu::CompareFunction::LessEqual
                    } else {
                        wgpu::CompareFunction::Less
                    },
                ),
                stencil: Default::default(),
                bias: if mode == SurfaceMode::LandlordMedallion {
                    wgpu::DepthBiasState {
                        constant: -4,
                        slope_scale: -2.,
                        clamp: 0.,
                    }
                } else {
                    Default::default()
                },
            }),
            multisample: wgpu::MultisampleState {
                count: sample_count,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &layouts.shader,
                entry_point: Some(match mode {
                    SurfaceMode::WaterBase => "water_fragment",
                    SurfaceMode::WaterFallback => "water_fallback_fragment",
                    SurfaceMode::WaterFirst | SurfaceMode::WaterQuality => {
                        "water_multitexture_fragment"
                    }
                    SurfaceMode::Diagnostic => "fragment_main",
                    SurfaceMode::Sky
                    | SurfaceMode::Celestial
                    | SurfaceMode::StaticLit
                    | SurfaceMode::StaticOpaque
                    | SurfaceMode::FacadeOpaque
                    | SurfaceMode::LandlordMedallion => "static_fragment",
                    SurfaceMode::StaticCutout => "cutout_fragment",
                    SurfaceMode::TreeFoliage => "tree_fragment",
                    SurfaceMode::ChimneySmoke => "smoke_fragment",
                    SurfaceMode::FacadeBlend => "facade_fragment",
                    SurfaceMode::Clouds => "cloud_fragment",
                    SurfaceMode::Stars
                    | SurfaceMode::Overlay
                    | SurfaceMode::UiDepth
                    | SurfaceMode::ResultParticles
                    | SurfaceMode::ResultFireworks => "star_fragment",
                    SurfaceMode::LightPoolVolume => "light_pool_volume_fragment",
                    SurfaceMode::LightHalos | SurfaceMode::LightPoolGlow => {
                        "light_pool_glow_fragment"
                    }
                }),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: diffuse_fragment_constants(mode),
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    SurfacePipelines {
        overlay_pipeline: make_pipeline(SurfaceMode::Overlay, sample_count),
        ui_depth_pipeline: make_pipeline(SurfaceMode::UiDepth, sample_count),
        single_sample_ui: (sample_count > 1).then(|| {
            [
                make_pipeline(SurfaceMode::Overlay, 1),
                make_pipeline(SurfaceMode::UiDepth, 1),
            ]
        }),
        pipeline: make_pipeline(SurfaceMode::Diagnostic, sample_count),
        water_pipeline: make_pipeline(SurfaceMode::WaterBase, sample_count),
        water_fallback_pipeline: make_pipeline(SurfaceMode::WaterFallback, sample_count),
        water_first_pipeline: make_pipeline(SurfaceMode::WaterFirst, sample_count),
        water_quality_pipeline: make_pipeline(SurfaceMode::WaterQuality, sample_count),
        static_pipeline: make_pipeline(SurfaceMode::StaticLit, sample_count),
        static_cutout_pipeline: make_pipeline(SurfaceMode::StaticCutout, sample_count),
        sky_pipeline: make_pipeline(SurfaceMode::Sky, sample_count),
        star_pipeline: make_pipeline(SurfaceMode::Stars, sample_count),
        result_particle_pipeline: make_pipeline(SurfaceMode::ResultParticles, sample_count),
        result_firework_pipeline: make_pipeline(SurfaceMode::ResultFireworks, sample_count),
        halo_pipeline: make_pipeline(SurfaceMode::LightHalos, sample_count),
        light_pool_volume_pipeline: make_pipeline(SurfaceMode::LightPoolVolume, sample_count),
        light_pool_glow_pipeline: make_pipeline(SurfaceMode::LightPoolGlow, sample_count),
        chimney_smoke_pipeline: make_pipeline(SurfaceMode::ChimneySmoke, sample_count),
        tree_foliage_pipeline: make_pipeline(SurfaceMode::TreeFoliage, sample_count),
        celestial_pipeline: make_pipeline(SurfaceMode::Celestial, sample_count),
        cloud_pipeline: make_pipeline(SurfaceMode::Clouds, sample_count),
        static_opaque_pipeline: make_pipeline(SurfaceMode::StaticOpaque, sample_count),
        facade_pipeline: make_pipeline(SurfaceMode::FacadeBlend, sample_count),
        facade_opaque_pipeline: make_pipeline(SurfaceMode::FacadeOpaque, sample_count),
        landlord_medallion_pipeline: make_pipeline(SurfaceMode::LandlordMedallion, sample_count),
    }
}

impl Renderer {
    /// Monotonic counter incremented whenever settings that affect prepared
    /// scenes (UI filter, overrides, aspect UI, anisotropy) change.
    pub fn settings_generation(&self) -> u64 {
        self.settings_generation
    }
    /// Set before preparing scenes. Previously prepared scenes retain their GPU
    /// bindings; new uploads use this startup index. `None` skips lookup entirely.
    pub fn set_texture_overrides(&mut self, index: Option<crate::texture_override::OverrideIndex>) {
        self.texture_overrides = index;
        self.settings_generation += 1;
        *self.texture_cache.get_mut() = TextureCache::default();
    }

    /// Select the opt-in UI filter before preparing scenes. World material
    /// uploads always retain their original dimensions and bytes.
    pub fn set_ui_mmpx(&mut self, enabled: bool) {
        self.ui_mmpx = enabled;
        self.settings_generation += 1;
    }

    /// Constrain all UI overlay passes to a centred 4:3 viewport. World
    /// submissions (including depth-preserving overlays) retain the full target.
    pub fn set_aspect_ui(&mut self, enabled: bool) {
        self.aspect_ui = enabled;
        self.settings_generation += 1;
    }

    /// Whether world-anchored screen markers need a canvas matching the world.
    pub fn aspect_ui_enabled(&self) -> bool {
        self.aspect_ui
    }

    fn texture_cache_bypassed(&self) -> bool {
        #[cfg(any(test, feature = "capture"))]
        {
            self.bypass_texture_cache.get()
        }
        #[cfg(not(any(test, feature = "capture")))]
        {
            false
        }
    }

    fn upload_primary(
        &self,
        draw: &TexturedDraw<'_>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        let filter =
            self.ui_mmpx && matches!(draw.mode, SurfaceMode::Overlay | SurfaceMode::UiDepth);
        if !filter {
            return self.upload_texture(draw.width, draw.height, draw.rgba, draw.mipmaps);
        }
        self.upload_texture_filtered(draw.width, draw.height, draw.rgba, draw.mipmaps, true)
    }

    /// Compare original upload work with resident textures in capture benchmarks.
    #[cfg(feature = "capture")]
    #[cfg(any(test, feature = "test-support"))]
    pub fn bypass_texture_cache_for_capture(&self, bypass: bool) {
        self.bypass_texture_cache.set(bypass);
    }

    pub async fn new(mut descriptor: wgpu::InstanceDescriptor) -> Result<Self, String> {
        #[cfg(any(test, feature = "test-support"))]
        without_debug_utils_for_tests(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("OpenMT2001"),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self::from_device(
            device,
            queue,
            format!("{} ({:?})", info.name, info.backend),
        ))
    }

    /// Use the host surface's device rather than creating another graphics context.
    pub fn from_device(device: wgpu::Device, queue: wgpu::Queue, adapter_name: String) -> Self {
        Self::from_device_with_scaled_stars(device, queue, adapter_name, None, 1)
    }

    /// Expand stars to one logical pixel when rendering at a different resolution.
    /// None retains the original point pipeline, vertex uploads and draw calls.
    /// The caller clamps sample_count to the device's color/depth capabilities.
    /// Recreate the renderer and its prepared scenes when changing these options.
    pub fn from_device_with_scaled_stars(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_name: String,
        logical_size: Option<[u32; 2]>,
        sample_count: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("diagnostic surfaces"),
            source: wgpu::ShaderSource::Wgsl(include_str!("surface.wgsl").into()),
        });
        let single_tex_bindings =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shared single-texture surface bindings"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: std::num::NonZeroU64::new(96),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let single_tex_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shared single-texture pipeline layout"),
            bind_group_layouts: &[Some(&single_tex_bindings)],
            immediate_size: 0,
        });
        let light_table_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("light-key table bindings"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(LIGHT_ENTRY_BYTES),
                    },
                    count: None,
                }],
            });
        let empty_light_table_buffer =
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("empty light-key table"),
                contents: &[0u8; LIGHT_ENTRY_BYTES as usize],
                usage: wgpu::BufferUsages::STORAGE,
            });
        let empty_light_table = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("empty light-key table bindings"),
            layout: &light_table_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: empty_light_table_buffer.as_entire_binding(),
            }],
        });
        let static_lit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shared static lit pipeline layout"),
            bind_group_layouts: &[Some(&single_tex_bindings), Some(&light_table_layout)],
            immediate_size: 0,
        });
        // Retained facades and multi-texture water share this explicit 4-binding
        // group-0 layout so pipelines can be rebuilt across MSAA changes without
        // invalidating any existing PreparedScene bind groups.
        let dual_tex_bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shared dual-texture surface bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(96),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let facade_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shared facade pipeline layout"),
            bind_group_layouts: &[Some(&dual_tex_bindings), Some(&light_table_layout)],
            immediate_size: 0,
        });
        let water_multi_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shared multitexture water pipeline layout"),
            bind_group_layouts: &[Some(&dual_tex_bindings)],
            immediate_size: 0,
        });
        let scaled_star_bindings =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shared scaled-star surface bindings"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: std::num::NonZeroU64::new(96),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: std::num::NonZeroU64::new(8),
                        },
                        count: None,
                    },
                ],
            });
        let scaled_star_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shared scaled-star pipeline layout"),
            bind_group_layouts: &[Some(&scaled_star_bindings)],
            immediate_size: 0,
        });
        let pipeline_layouts = PipelineLayouts {
            shader,
            single_tex: single_tex_layout,
            static_lit: static_lit_layout,
            facade: facade_layout,
            water_multi: water_multi_layout,
            scaled_star: scaled_star_layout,
        };
        let pipelines = build_surface_pipelines(
            &device,
            &pipeline_layouts,
            logical_size.is_some(),
            sample_count,
        );
        let surface_sampler = device.create_sampler(&surface_sampler_descriptor(1));
        Self {
            submission_profile: None,
            texture_cache: RefCell::default(),
            settings_generation: 0,
            texture_overrides: None,
            window_texture: RefCell::default(),
            surface_sampler,
            ui_mmpx: false,
            aspect_ui: false,
            anisotropic_surface_sampler: None,
            state_sort: Cell::new(
                std::env::var_os("OPENMT2001_STATE_SORT").is_none_or(|value| value != "0"),
            ),
            state_sort_margin: Cell::new(
                std::env::var("OPENMT2001_STATE_SORT_MARGIN")
                    .ok()
                    .and_then(|value| value.parse().ok())
                    .filter(|margin: &f32| margin.is_finite() && *margin >= 0.)
                    .unwrap_or(STATE_SORT_MARGIN),
            ),
            frustum_cull: Cell::new(
                std::env::var_os("OPENMT2001_FRUSTUM_CULL").is_none_or(|value| value != "0"),
            ),
            submit_stats: Cell::default(),
            batching: Cell::new(false),
            batch: RefCell::new(None),
            last_batch_render_passes: Cell::new(0),
            #[cfg(any(test, feature = "capture"))]
            bypass_texture_cache: std::cell::Cell::new(false),
            pipeline_layouts,
            overlay_pipeline: pipelines.overlay_pipeline,
            ui_depth_pipeline: pipelines.ui_depth_pipeline,
            single_sample_ui: pipelines.single_sample_ui,
            sky_pipeline: pipelines.sky_pipeline,
            star_pipeline: pipelines.star_pipeline,
            star_size: logical_size.map(|size| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("scaled star half extents"),
                    contents: bytemuck::cast_slice(
                        &size.map(|v| (1. / f64::from(v.max(1))) as f32),
                    ),
                    usage: wgpu::BufferUsages::UNIFORM
                        | wgpu::BufferUsages::COPY_DST
                        | wgpu::BufferUsages::COPY_SRC,
                })
            }),
            result_particle_pipeline: pipelines.result_particle_pipeline,
            result_firework_pipeline: pipelines.result_firework_pipeline,
            halo_pipeline: pipelines.halo_pipeline,
            light_pool_volume_pipeline: pipelines.light_pool_volume_pipeline,
            light_pool_glow_pipeline: pipelines.light_pool_glow_pipeline,
            chimney_smoke_pipeline: pipelines.chimney_smoke_pipeline,
            tree_foliage_pipeline: pipelines.tree_foliage_pipeline,
            celestial_pipeline: pipelines.celestial_pipeline,
            cloud_pipeline: pipelines.cloud_pipeline,
            static_pipeline: pipelines.static_pipeline,
            static_cutout_pipeline: pipelines.static_cutout_pipeline,
            static_opaque_pipeline: pipelines.static_opaque_pipeline,
            facade_pipeline: pipelines.facade_pipeline,
            facade_opaque_pipeline: pipelines.facade_opaque_pipeline,
            landlord_medallion_pipeline: pipelines.landlord_medallion_pipeline,
            water_fallback_pipeline: pipelines.water_fallback_pipeline,
            water_first_pipeline: pipelines.water_first_pipeline,
            water_quality_pipeline: pipelines.water_quality_pipeline,
            water_pipeline: pipelines.water_pipeline,
            light_table_layout,
            empty_light_table,
            device,
            queue,
            pipeline: pipelines.pipeline,
            adapter_name,
            sample_count,
        }
    }

    /// Rebuild all sample-count-dependent pipelines in place so MSAA can switch
    /// live without recreating the device or invalidating prepared bind groups.
    pub fn set_sample_count(&mut self, sample_count: u32) {
        let sample_count = sample_count.max(1);
        if self.sample_count == sample_count {
            return;
        }
        self.flush_batch();
        let pipelines = build_surface_pipelines(
            &self.device,
            &self.pipeline_layouts,
            self.star_size.is_some(),
            sample_count,
        );
        self.pipeline = pipelines.pipeline;
        self.overlay_pipeline = pipelines.overlay_pipeline;
        self.ui_depth_pipeline = pipelines.ui_depth_pipeline;
        self.single_sample_ui = pipelines.single_sample_ui;
        self.static_pipeline = pipelines.static_pipeline;
        self.static_cutout_pipeline = pipelines.static_cutout_pipeline;
        self.sky_pipeline = pipelines.sky_pipeline;
        self.star_pipeline = pipelines.star_pipeline;
        self.result_particle_pipeline = pipelines.result_particle_pipeline;
        self.result_firework_pipeline = pipelines.result_firework_pipeline;
        self.halo_pipeline = pipelines.halo_pipeline;
        self.light_pool_volume_pipeline = pipelines.light_pool_volume_pipeline;
        self.light_pool_glow_pipeline = pipelines.light_pool_glow_pipeline;
        self.chimney_smoke_pipeline = pipelines.chimney_smoke_pipeline;
        self.tree_foliage_pipeline = pipelines.tree_foliage_pipeline;
        self.celestial_pipeline = pipelines.celestial_pipeline;
        self.cloud_pipeline = pipelines.cloud_pipeline;
        self.static_opaque_pipeline = pipelines.static_opaque_pipeline;
        self.facade_pipeline = pipelines.facade_pipeline;
        self.facade_opaque_pipeline = pipelines.facade_opaque_pipeline;
        self.landlord_medallion_pipeline = pipelines.landlord_medallion_pipeline;
        self.water_pipeline = pipelines.water_pipeline;
        self.water_fallback_pipeline = pipelines.water_fallback_pipeline;
        self.water_first_pipeline = pipelines.water_first_pipeline;
        self.water_quality_pipeline = pipelines.water_quality_pipeline;
        self.sample_count = sample_count;
        self.settings_generation += 1;
    }

    /// Update scaled stars in retained scenes without rebuilding their pipeline.
    /// The point-primitive path has no size uniform and remains untouched.
    pub fn set_star_logical_size(&self, logical_size: [f32; 2]) {
        if let Some(buffer) = &self.star_size {
            let half_extents = logical_size.map(|v| (1. / f64::from(v.max(1.))) as f32);
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(&half_extents));
        }
    }

    /// Configure sampling before preparing scenes. Reprepare existing scenes
    /// after changing this setting so their retained bindings use the new sampler.
    /// Values above one imply trilinear filtering. UI and unmipped images keep
    /// the original sampler, including when both images share one sampler.
    pub fn set_surface_anisotropy(&mut self, anisotropy: u8) {
        let anisotropy = u16::from(anisotropy.clamp(1, 16));
        self.settings_generation += 1;
        self.anisotropic_surface_sampler = (anisotropy > 1).then(|| {
            self.device
                .create_sampler(&surface_sampler_descriptor(anisotropy))
        });
    }

    fn sampler_for_textures(
        &self,
        mode: SurfaceMode,
        primary: &wgpu::Texture,
        secondary: Option<&wgpu::Texture>,
    ) -> &wgpu::Sampler {
        if !matches!(mode, SurfaceMode::Overlay | SurfaceMode::UiDepth)
            && primary.mip_level_count() > 1
            && secondary.is_none_or(|texture| texture.mip_level_count() > 1)
            && let Some(sampler) = &self.anisotropic_surface_sampler
        {
            sampler
        } else {
            &self.surface_sampler
        }
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    /// Enable or disable state-sorted submission of opaque draws in
    /// `prepare_city` scenes (enabled by default unless `OPENMT2001_STATE_SORT=0`).
    pub fn set_state_sort(&self, enabled: bool) {
        self.state_sort.set(enabled);
    }

    /// Enable or disable conservative world-space frustum culling in `submit`
    /// (enabled by default unless `OPENMT2001_FRUSTUM_CULL=0`).
    pub fn set_frustum_cull(&self, enabled: bool) {
        self.frustum_cull.set(enabled);
    }

    /// Counters from the most recent `submit` pass.
    pub fn last_submit_stats(&self) -> SubmitStats {
        self.submit_stats.get()
    }

    /// Vertices contain world position followed by diagnostic RGB color.
    /// A white 1x1 texture and zero UV preserve the solid-draw behavior.
    pub fn draw(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        vertices: &[[f32; 6]],
        view_projection: [f32; 16],
    ) {
        let expanded: Vec<[f32; 8]> = vertices
            .iter()
            .map(|vertex| {
                [
                    vertex[0], vertex[1], vertex[2], vertex[3], vertex[4], vertex[5], 0., 0.,
                ]
            })
            .collect();
        // These constants are valid by construction, retaining the historical
        // infallible solid API while sharing the textured implementation.
        let white = [255, 255, 255, 255];
        let draw = TexturedDraw {
            view_projection: None,
            mode: SurfaceMode::Diagnostic,
            vertices: &expanded,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            width: 1,
            height: 1,
            rgba: &white,
            mipmaps: false,
            secondary: None,
        };
        self.draw_textured(target, depth, &[draw], view_projection, None)
            .expect("solid diagnostic draw is valid");
    }

    /// Draw surfaces in caller order using their selected recovered or diagnostic material.
    pub fn draw_textured(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        draws: &[TexturedDraw<'_>],
        view_projection: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        let prepared = self.prepare(draws, view_projection, fog)?;
        self.draw_prepared(target, depth, &prepared);
        Ok(())
    }

    /// Upload textures and geometry once. Subsequent frames can update vertex
    /// values and camera buffers without recreating image resources or bindings.
    ///
    /// Non-empty draws share one geometry buffer and one colour buffer per
    /// scene (a draw that later outgrows its slot gets buffers of its own), and
    /// empty draws allocate zero vertex/colour buffers, textures, or bindings
    /// until an update supplies vertices.
    pub fn prepare(
        &self,
        draws: &[TexturedDraw<'_>],
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<PreparedScene, String> {
        self.prepare_with(draws, camera, fog, false)
    }

    /// `prepare` for a city scene whose draws follow the shared scene camera:
    /// draws in the same camera class share one camera uniform slot, draws
    /// with the same layout/camera/textures/sampler share one bind group, and
    /// opaque depth-tested draws are laid out in coplanar-safe state order so
    /// `submit` skips redundant state binds and coalesces adjacent draws.
    pub fn prepare_city(
        &self,
        draws: &[TexturedDraw<'_>],
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<PreparedScene, String> {
        self.prepare_with(draws, camera, fog, true)
    }

    #[allow(clippy::mutable_key_type)]
    fn prepare_with(
        &self,
        draws: &[TexturedDraw<'_>],
        camera: [f32; 16],
        fog: Option<EyeFog>,
        share_state: bool,
    ) -> Result<PreparedScene, String> {
        if draws.is_empty() {
            return Ok(PreparedScene::default());
        }
        let alignment = self
            .device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(1) as usize;
        let stride = 96usize.div_ceil(alignment) * alignment;

        // Map each draw to a camera slot. `prepare` keeps independent per-draw
        // slots; `prepare_city` shares slots across draws of the same fog class
        // that follow the scene camera, enabling shared bind groups.
        let mut slot_of = Vec::with_capacity(draws.len());
        let mut slot_draws: Vec<usize> = Vec::new();
        let mut slot_shared: Vec<bool> = Vec::new();
        let mut shared_slots: HashMap<CameraClass, usize> = HashMap::new();
        for (index, draw) in draws.iter().enumerate() {
            let class = if share_state && draw.view_projection.is_none() {
                shared_camera_class(draw.mode)
            } else {
                None
            };
            let slot = match class.and_then(|c| shared_slots.get(&c).copied()) {
                Some(slot) => slot,
                None => {
                    let slot = slot_draws.len();
                    slot_draws.push(index);
                    slot_shared.push(class.is_some());
                    if let Some(c) = class {
                        shared_slots.insert(c, slot);
                    }
                    slot
                }
            };
            slot_of.push(slot);
        }

        let bytes = slot_draws
            .len()
            .checked_mul(stride)
            .ok_or("camera uniform allocation overflow")?;
        if bytes as u64 > self.device.limits().max_buffer_size {
            return Err("camera uniform allocation exceeds device limits".into());
        }
        let mut uniforms = vec![0u8; bytes];
        let mut slot_frustums = Vec::with_capacity(slot_draws.len());
        for (slot, &index) in slot_draws.iter().enumerate() {
            let draw = &draws[index];
            let cam = draw.view_projection.unwrap_or(camera);
            let values = camera_uniform(draw.mode, cam, fog)?;
            uniforms[slot * stride..slot * stride + 96]
                .copy_from_slice(bytemuck::cast_slice(&values));
            slot_frustums.push(Frustum::from_view_projection(cam));
        }
        let camera_frustums = CameraFrustumTable::new(stride as u64, slot_frustums);
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("retained camera and fog slots"),
                contents: &uniforms,
                usage: wgpu::BufferUsages::UNIFORM
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
            });

        for draw in draws {
            validate_expansion(draw)?;
            if draw.vertices.is_empty() {
                self.validate_draw_textures(draw)?;
            }
        }

        // Create GPU resources only for non-empty draws. Keep a per-call memo
        // keyed by borrowed slice pointer so repeated textures within this
        // snapshot skip TextureCache scanning and byte comparisons.
        let mut bind_cache = Arc::new(BindCache::default());
        let mut tex_memo: Option<TextureSliceMemo> =
            (!self.texture_cache_bypassed()).then(HashMap::new);
        let mut resources: Vec<Option<DrawResources>> = vec![None; draws.len()];
        for (index, draw) in draws.iter().enumerate() {
            if !draw.vertices.is_empty() {
                resources[index] = Some(self.create_draw_resources_in(
                    draw,
                    &uniform,
                    (slot_of[index] * stride) as u64,
                    share_state.then_some(&mut bind_cache),
                    tex_memo.as_mut(),
                )?);
            }
        }

        // Single-pass vertex geometry analysis (finiteness, degeneracy, and
        // layout-invalidation signature) reused by both `layout_order` and
        // `GpuDraw` construction.
        let mut geom_meta: Vec<DrawGeometryMeta> = Vec::with_capacity(draws.len());
        for draw in draws {
            let need_sig = share_state
                && !draw.vertices.is_empty()
                && opaque_depth_tested(draw.mode)
                && draw.view_projection.is_none();
            geom_meta.push(analyze_draw_geometry(draw.mode, draw.vertices, need_sig));
        }

        // Compute buffer layout order: in `prepare_city`, non-empty opaque
        // depth-tested draws are grouped by state within each opaque run while
        // preserving coplanar draw order.
        let order: Vec<usize> = if share_state {
            let present: Vec<usize> = (0..draws.len())
                .filter(|&index| resources[index].is_some())
                .collect();
            let keys: Vec<LayoutKey<'_>> = present
                .iter()
                .map(|&index| LayoutKey {
                    opaque: opaque_depth_tested(draws[index].mode)
                        && draws[index].view_projection.is_none()
                        && geom_meta[index].all_finite,
                    mode: draws[index].mode,
                    bind_id: resources[index].as_ref().map_or(0, |r| r.bind_id),
                    vertices: draws[index].vertices,
                })
                .collect();
            layout_order(&keys, self.state_sort_margin.get())
                .into_iter()
                .map(|position| present[position])
                .collect()
        } else {
            (0..draws.len())
                .filter(|&index| !draws[index].vertices.is_empty())
                .collect()
        };

        let mut layout_rank = vec![0u32; draws.len()];
        let mut slots = vec![(0u64, 0u64, 0u64, 0u64); draws.len()];
        let (mut vertex_bytes, mut colour_bytes) = (0u64, 0u64);
        for (rank, &index) in order.iter().enumerate() {
            layout_rank[index] = rank as u32;
            let count = draws[index].vertices.len() as u64;
            let v_size = count * STATIC_STRIDE;
            let c_size = count * COLOUR_STRIDE;
            slots[index] = (vertex_bytes, v_size, colour_bytes, c_size);
            vertex_bytes += v_size;
            colour_bytes += c_size;
        }

        let limit = self.device.limits().max_buffer_size;
        let (shared_vertices, shared_colours) = if vertex_bytes > 0
            && vertex_bytes <= limit
            && colour_bytes > 0
            && colour_bytes <= limit
        {
            // Map both buffers together and write each draw's static and
            // colour streams back-to-back so `draw.vertices` stays hot in L1.
            let vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("retained scene vertices"),
                size: vertex_bytes,
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            });
            let cbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("retained scene colours"),
                size: colour_bytes,
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            });
            {
                let mut vrange = vbuf
                    .get_mapped_range_mut(..)
                    .map_err(|error| format!("map new vertex buffer: {error:?}"))?;
                let mut crange = cbuf
                    .get_mapped_range_mut(..)
                    .map_err(|error| format!("map new vertex buffer: {error:?}"))?;
                let mut vbytes = vrange.slice(..);
                let mut cbytes = crange.slice(..);
                for &index in &order {
                    let (v_off, v_size, c_off, c_size) = slots[index];
                    if v_size != 0 {
                        write_static(
                            &draws[index],
                            vbytes.slice(v_off as usize..(v_off + v_size) as usize),
                        );
                        write_colours(
                            &draws[index],
                            cbytes.slice(c_off as usize..(c_off + c_size) as usize),
                        );
                    }
                }
            }
            vbuf.unmap();
            cbuf.unmap();
            (Some(vbuf), Some(cbuf))
        } else {
            let sv = if vertex_bytes > 0 && vertex_bytes <= limit {
                Some(
                    self.stream_buffer("retained scene vertices", vertex_bytes, |bytes| {
                        let mut bytes = bytes;
                        for &index in &order {
                            let (offset, size, _, _) = slots[index];
                            if size != 0 {
                                write_static(
                                    &draws[index],
                                    bytes.slice(offset as usize..(offset + size) as usize),
                                );
                            }
                        }
                    })?,
                )
            } else {
                None
            };
            let sc = if colour_bytes > 0 && colour_bytes <= limit {
                Some(
                    self.stream_buffer("retained scene colours", colour_bytes, |bytes| {
                        let mut bytes = bytes;
                        for &index in &order {
                            let (_, _, offset, size) = slots[index];
                            if size != 0 {
                                write_colours(
                                    &draws[index],
                                    bytes.slice(offset as usize..(offset + size) as usize),
                                );
                            }
                        }
                    })?,
                )
            } else {
                None
            };
            (sv, sc)
        };

        let mut prepared = Vec::with_capacity(draws.len());
        for (index, draw) in draws.iter().enumerate() {
            let camera_offset = (slot_of[index] * stride) as u64;
            let shared_camera = slot_shared[slot_of[index]];
            let (v_off, v_size, c_off, c_size) = slots[index];
            let (vertices, vertex_offset, vertex_capacity, colours, colour_offset, colour_capacity) =
                if draw.vertices.is_empty() {
                    (None, 0, 0, None, 0, 0)
                } else {
                    let (vertices, vertex_offset, vertex_capacity) = match &shared_vertices {
                        Some(buf) => (Some(buf.clone()), v_off, v_size),
                        None => {
                            let buf =
                                self.stream_buffer("textured scene vertices", v_size, |bytes| {
                                    write_static(draw, bytes);
                                })?;
                            (Some(buf), 0, v_size)
                        }
                    };
                    let (colours, colour_offset, colour_capacity) = match &shared_colours {
                        Some(buf) => (Some(buf.clone()), c_off, c_size),
                        None => {
                            let buf =
                                self.stream_buffer("textured scene colours", c_size, |bytes| {
                                    write_colours(draw, bytes);
                                })?;
                            (Some(buf), 0, c_size)
                        }
                    };
                    (
                        vertices,
                        vertex_offset,
                        vertex_capacity,
                        colours,
                        colour_offset,
                        colour_capacity,
                    )
                };
            let meta = geom_meta[index];
            let state_sorted = share_state
                && !draw.vertices.is_empty()
                && opaque_depth_tested(draw.mode)
                && draw.view_projection.is_none()
                && meta.all_finite;
            let gpu = GpuDraw {
                camera: uniform.clone(),
                camera_offset,
                shared_camera,
                pixel_centre: std::sync::atomic::AtomicU64::new(NO_PIXEL_CENTRE),
                mode: draw.mode,
                world_overlay: false,
                vertices,
                vertex_offset,
                vertex_capacity,
                colours,
                colour_offset,
                colour_capacity,
                count: draw.vertices.len() as u32,
                resources: resources[index].take(),
                layout_eligible: state_sorted,
                state_sorted,
                degenerate: meta.degenerate,
                layout_rank: layout_rank[index],
                original_count: if state_sorted {
                    draw.vertices.len() as u32
                } else {
                    0
                },
                xz_hash: if state_sorted { meta.xz_hash } else { 0 },
                original_y_bounds: if state_sorted {
                    meta.y_bounds
                } else {
                    [0., 0.]
                },
                original_y_sum: if state_sorted { meta.y_sum } else { 0.0 },
                world_aabb: meta.world_aabb,
                camera_frustums: Arc::clone(&camera_frustums),
            };
            prepared.push(gpu);
        }
        Ok(PreparedScene {
            draws: prepared,
            generation: self.settings_generation,
            light_table: None,
            bind_cache,
            patched_draws: 0,
        })
    }

    /// Upload the scene's CPU-computed light-key table (entry 0 is the unused
    /// sentinel; entries `1..` hold resolved `[diffuse, specular]` colours).
    pub fn update_light_table(
        &self,
        scene: &mut PreparedScene,
        entries: &[LightTableEntry],
    ) -> Result<(), String> {
        let next = scene
            .light_table
            .as_ref()
            .map_or(1, |table| table.generation.wrapping_add(1).max(1));
        self.update_light_table_with_generation(scene, entries, next)
    }

    /// Upload the light-key table only when `generation` differs from what the
    /// prepared scene already holds. Returns `true` when bytes were uploaded.
    pub fn sync_light_table(
        &self,
        scene: &mut PreparedScene,
        entries: &[LightTableEntry],
        generation: u64,
    ) -> Result<bool, String> {
        if entries.len() <= 1 {
            scene.light_table = None;
            return Ok(false);
        }
        if scene
            .light_table
            .as_ref()
            .is_some_and(|table| table.generation == generation && table.entries == entries.len())
        {
            return Ok(false);
        }
        self.update_light_table_with_generation(scene, entries, generation)?;
        Ok(true)
    }

    fn update_light_table_with_generation(
        &self,
        scene: &mut PreparedScene,
        entries: &[LightTableEntry],
        generation: u64,
    ) -> Result<(), String> {
        if entries.len() <= 1 {
            scene.light_table = None;
            return Ok(());
        }
        let bytes = (entries.len() as u64)
            .checked_mul(LIGHT_ENTRY_BYTES)
            .ok_or("light-key table size overflow")?;
        let limits = self.device.limits();
        if bytes > limits.max_buffer_size || bytes > limits.max_storage_buffer_binding_size {
            return Err("light-key table exceeds device storage buffer limits".into());
        }
        let slice: &[u8] = bytemuck::cast_slice(entries);
        if let Some(table) = scene
            .light_table
            .as_mut()
            .filter(|table| table.entries == entries.len())
        {
            // A recorded overlay pass may still read the old table.
            self.flush_batch();
            self.queue.write_buffer(&table.buffer, 0, slice);
            table.generation = generation;
            return Ok(());
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scene light-key table"),
                contents: slice,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene light-key table bindings"),
            layout: &self.light_table_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        scene.light_table = Some(GpuLightTable {
            buffer,
            bind_group,
            entries: entries.len(),
            generation,
        });
        Ok(())
    }

    pub fn draw_prepared(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            &scene.draws,
            scene.light_table.as_ref().map(|t| &t.bind_group),
            false,
            false,
        );
    }

    /// Paint depth-tested pavement names before the city's lamp pools so
    /// their destination-color blending brightens the names with the pavement.
    /// Other world overlays retain their separate submission order.
    pub fn draw_prepared_with_pavement_labels(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        city: &PreparedScene,
        lettering: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            pavement_draw_order(&city.draws, &lettering.draws, |draw| draw.mode),
            city.light_table.as_ref().map(|t| &t.bind_group),
            false,
            false,
        );
    }

    /// Submit late city points, dust and lamps after all retained city owners.
    pub fn draw_city_with_pavement_labels(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        city: &PreparedScene,
        lettering: &PreparedScene,
        particles: Option<&PreparedScene>,
        lights: &CityLightPasses,
    ) {
        self.submit(
            target,
            depth,
            city_draw_order(
                &city.draws,
                &lettering.draws,
                particles.map_or(&[][..], |scene| scene.draws.as_slice()),
                lights,
            ),
            city.light_table.as_ref().map(|t| &t.bind_group),
            false,
            false,
        );
    }

    /// Refresh a GUI scene, retaining camera/vertex buffers and bindings for
    /// unchanged materials. Different textures or modes replace only that draw;
    /// a different draw count prepares the complete new layout.
    pub fn refresh_prepared(
        &self,
        scene: &mut PreparedScene,
        draws: &[TexturedDraw<'_>],
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        if scene.draws.len() != draws.len() {
            *scene = self.prepare(draws, camera, fog)?;
            return Ok(());
        }
        let mut updates = Vec::with_capacity(draws.len());
        for (index, draw) in draws.iter().enumerate() {
            if draw.vertices.is_empty() {
                validate_expansion(draw)?;
                self.validate_draw_textures(draw)?;
                if scene.draws[index].mode == draw.mode {
                    if scene.draws[index].count != 0 {
                        updates.push((index, *draw));
                    }
                    continue;
                }
            }
            let primary = (!draw.vertices.is_empty())
                .then(|| self.upload_primary(draw))
                .transpose()?;
            let secondary = (!draw.vertices.is_empty())
                .then(|| {
                    draw.secondary
                        .as_ref()
                        .map(|image| self.upload_secondary(draw.mode, image))
                        .transpose()
                })
                .transpose()?
                .flatten();
            let old = &scene.draws[index];
            if let (Some(primary), Some(res)) = (&primary, &old.resources)
                && old.mode == draw.mode
                && res.texture == primary.0
                && res.secondary.as_ref().map(|image| &image.0)
                    == secondary.as_ref().map(|image| &image.0)
            {
                updates.push((index, *draw));
            } else {
                let cam = draw.view_projection.unwrap_or(camera);
                let values = camera_uniform(draw.mode, cam, fog)?;
                let uniform = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("retained camera and fog"),
                        contents: bytemuck::cast_slice(&values),
                        usage: wgpu::BufferUsages::UNIFORM
                            | wgpu::BufferUsages::COPY_DST
                            | wgpu::BufferUsages::COPY_SRC,
                    });
                scene.draws[index] = self.upload_draw(draw, uniform, 0, cam)?;
            }
        }
        self.update_dynamic_vertices_batch(scene, &updates)?;
        let cameras = draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(camera))
            .collect::<Vec<_>>();
        self.update_cameras(scene, &cameras, fog)?;
        Ok(())
    }

    /// Draw world geometry after the base scene using its retained depth.
    /// Pavement lettering uses `draw_city_with_pavement_labels` instead
    /// so the lamp pools can modify its already painted destination color.
    pub fn draw_world_overlay(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            &scene.draws,
            scene.light_table.as_ref().map(|t| &t.bind_group),
            true,
            true,
        );
    }

    /// Composite retained UI over the existing color attachment. This clears
    /// scene depth; draw any depth-tested world overlays first.
    pub fn draw_overlay(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            &scene.draws,
            scene.light_table.as_ref().map(|t| &t.bind_group),
            true,
            false,
        );
    }

    /// Composite only the leading world-anchored group of a scene whose prefix
    /// was set with `set_world_overlay_prefix`. The rest is drawn later by
    /// `draw_overlay_hud`, so panels registered between the two sit between them.
    pub fn draw_overlay_world(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            scene.draws.iter().filter(|draw| draw.world_overlay),
            scene.light_table.as_ref().map(|t| &t.bind_group),
            true,
            false,
        );
    }

    /// Composite the surfaces of a scene that are not in its world-anchored
    /// prefix (see `draw_overlay_world`).
    pub fn draw_overlay_hud(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        self.submit(
            target,
            depth,
            scene.draws.iter().filter(|draw| !draw.world_overlay),
            scene.light_table.as_ref().map(|t| &t.bind_group),
            true,
            false,
        );
    }

    /// Composite a window-wide mask, independently of the centered UI viewport.
    /// Subsequent captions and controls retain their normal UI layout.
    pub fn draw_full_window_overlay(
        &mut self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &PreparedScene,
    ) {
        let aspect_ui = self.aspect_ui;
        self.aspect_ui = false;
        self.draw_overlay(target, depth, scene);
        self.aspect_ui = aspect_ui;
    }

    /// Update a retained surface while keeping its primary image and capacity.
    /// The facade pair may switch between opaque and secondary-texture pipelines.
    ///
    /// A draw that outgrows the retained vertex buffer, or changes to an
    /// incompatible material, rebuilds that one surface and carries on: one
    /// log line names the caller, surface and sizes, and the frame is drawn.
    #[track_caller]
    pub fn update_surface(
        &self,
        scene: &mut PreparedScene,
        index: usize,
        draw: &TexturedDraw<'_>,
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        let caller = std::panic::Location::caller();
        let needed = draw.vertices.len() as u64 * STATIC_STRIDE;
        let PreparedScene {
            draws, bind_cache, ..
        } = scene;
        let surface = draws.get_mut(index).ok_or("missing retained surface")?;
        if !retained_material_compatible(surface.mode, draw.mode) {
            report_surface_repair(
                caller,
                index,
                &format!(
                    "material {:?} -> {:?}, rebuilding the surface",
                    surface.mode, draw.mode
                ),
            );
            let cam = draw.view_projection.unwrap_or(camera);
            let values = camera_uniform(draw.mode, cam, fog)?;
            let uniform = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rebuilt camera and fog"),
                    contents: bytemuck::cast_slice(&values),
                    usage: wgpu::BufferUsages::UNIFORM
                        | wgpu::BufferUsages::COPY_DST
                        | wgpu::BufferUsages::COPY_SRC,
                });
            let world_overlay = surface.world_overlay;
            let mut rebuilt = self.upload_draw(draw, uniform, 0, cam)?;
            rebuilt.world_overlay = world_overlay;
            draws[index] = rebuilt;
            return Ok(());
        }
        validate_expansion(draw)?;
        let cam = draw.view_projection.unwrap_or(camera);
        let values = camera_uniform(draw.mode, cam, fog)?;
        if draw.vertices.is_empty() {
            self.validate_draw_textures(draw)?;
        } else {
            let cache = surface.shared_camera.then_some(bind_cache);
            if surface.resources.is_none() {
                surface.resources = Some(self.create_draw_resources(
                    draw,
                    &surface.camera,
                    surface.camera_offset,
                    cache,
                )?);
            } else if let Some(secondary) = self.retained_facade_image(draw)? {
                self.bind_retained_facade_in(surface, secondary, cache);
            }
            if needed > surface.vertex_capacity {
                let size = needed.max(surface.vertex_capacity.saturating_mul(2));
                report_surface_repair(
                    caller,
                    index,
                    &format!(
                        "needs {needed} vertex bytes but holds {}, growing to {size}",
                        surface.vertex_capacity
                    ),
                );
                surface.vertices = Some(self.vertex_stream("grown retained vertices", size));
                surface.vertex_offset = 0;
                surface.vertex_capacity = size;
                surface.layout_eligible = false;
                surface.state_sorted = false;
            }
            self.grow_colours(surface, draw.vertices.len() as u64 * COLOUR_STRIDE, true);
        }
        refresh_layout_state(surface, draw.mode, draw.vertices);
        surface.mode = draw.mode;
        self.write_checked(
            &surface.camera,
            surface.camera_offset,
            bytemuck::cast_slice(&values),
        );
        surface
            .camera_frustums
            .set_slot(surface.camera_offset, Frustum::from_view_projection(cam));
        surface.forget_pixel_centre();
        if !draw.vertices.is_empty() {
            self.write_vertices(surface, draw);
        }
        surface.count = draw.vertices.len() as u32;
        Ok(())
    }

    /// Update vertices for an unchanged material, growing only its vertex buffer
    /// when camera-dependent sky or live actors need more geometry. Primary
    /// textures stay resident; FacadeBlend may change its secondary image.
    pub fn update_dynamic_surface(
        &self,
        scene: &mut PreparedScene,
        index: usize,
        draw: &TexturedDraw<'_>,
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        let surface = scene
            .draws
            .get_mut(index)
            .ok_or("missing retained surface")?;
        if !retained_material_compatible(surface.mode, draw.mode) {
            return Err("dynamic surface material changed".into());
        }
        self.grow_streams(surface, draw.vertices.len() as u64, false);
        self.update_surface(scene, index, draw, camera, fog)
    }

    /// Update dynamic vertices before one batch camera upload. Primary images
    /// and camera slots stay fixed; the facade pair can switch its pipeline.
    pub fn update_dynamic_vertices(
        &self,
        scene: &mut PreparedScene,
        index: usize,
        draw: &TexturedDraw<'_>,
    ) -> Result<(), String> {
        let PreparedScene {
            draws, bind_cache, ..
        } = scene;
        let surface = draws.get_mut(index).ok_or("missing retained surface")?;
        if !retained_material_compatible(surface.mode, draw.mode) {
            return Err("dynamic surface material changed".into());
        }
        validate_expansion(draw)?;
        if draw.vertices.is_empty() {
            self.validate_draw_textures(draw)?;
        } else {
            let cache = surface.shared_camera.then_some(bind_cache);
            if surface.resources.is_none() {
                surface.resources = Some(self.create_draw_resources(
                    draw,
                    &surface.camera,
                    surface.camera_offset,
                    cache,
                )?);
            } else if let Some(secondary) = self.retained_facade_image(draw)? {
                self.bind_retained_facade_in(surface, secondary, cache);
            }
        }
        surface.mode = draw.mode;
        self.grow_streams(surface, draw.vertices.len() as u64, false);
        refresh_layout_state(surface, draw.mode, draw.vertices);
        if !draw.vertices.is_empty() {
            self.write_vertices(surface, draw);
        }
        surface.count = draw.vertices.len() as u32;
        Ok(())
    }

    /// Update only the colour stream (diffuse and specular) of a draw whose
    /// geometry, material and vertex count are as last uploaded. This is what
    /// a relight changes; anything else falls back to a full update.
    pub fn update_colours(
        &self,
        scene: &mut PreparedScene,
        index: usize,
        draw: &TexturedDraw<'_>,
    ) -> Result<(), String> {
        let surface = scene.draws.get(index).ok_or("missing retained surface")?;
        if surface.mode != draw.mode || surface.count as usize != draw.vertices.len() {
            return self.update_dynamic_vertices(scene, index, draw);
        }
        validate_expansion(draw)?;
        let Some(size) = wgpu::BufferSize::new(draw.vertices.len() as u64 * COLOUR_STRIDE) else {
            return Ok(());
        };
        let colours = surface
            .colours
            .as_ref()
            .ok_or("colour stream missing for non-empty draw")?;
        self.flush_if_pending_reads(colours, surface.colour_offset, size.get());
        let mut view = self
            .queue
            .write_buffer_with(colours, surface.colour_offset, size)
            .ok_or("colour stream smaller than the draw")?;
        write_colours(draw, view.slice(..));
        Ok(())
    }

    /// `update_colours` for many draws at once: one mapped upload buffer holds
    /// every draw's colours and one encoder copies them into place, instead of
    /// a staging allocation per draw. Draws that are not colour-only
    /// (different material or vertex count) take the full update.
    pub fn update_colours_batch(
        &self,
        scene: &mut PreparedScene,
        updates: &[(usize, TexturedDraw<'_>)],
    ) -> Result<(), String> {
        let mut eligible = Vec::with_capacity(updates.len());
        let mut bytes = 0u64;
        for (index, draw) in updates {
            let surface = scene.draws.get(*index).ok_or("missing retained surface")?;
            if surface.mode != draw.mode || surface.count as usize != draw.vertices.len() {
                self.update_dynamic_vertices(scene, *index, draw)?;
                continue;
            }
            validate_expansion(draw)?;
            let size = draw.vertices.len() as u64 * COLOUR_STRIDE;
            if size != 0 {
                eligible.push((*index, draw, bytes, size));
                bytes += size;
            }
        }
        if eligible.is_empty() {
            return Ok(());
        }
        if bytes > self.device.limits().max_buffer_size {
            for (index, draw, _, _) in eligible {
                self.update_colours(scene, index, draw)?;
            }
            return Ok(());
        }
        let upload = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("batched colour upload"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut range = upload
                .get_mapped_range_mut(..)
                .map_err(|error| format!("map colour upload: {error:?}"))?;
            for &(_, draw, offset, size) in &eligible {
                write_colours(draw, range.slice(offset as usize..(offset + size) as usize));
            }
        }
        upload.unmap();
        let encode_started = self.profile_encode_started();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("batched colour copies"),
            });
        // Draws sharing one destination buffer whose slots are back to back
        // copy as a single run.
        let mut run: Option<(usize, u64, u64, u64)> = None; // (draw, source, destination, size)
        let flush = |run: Option<(usize, u64, u64, u64)>, encoder: &mut wgpu::CommandEncoder| {
            if let Some((index, source, destination, size)) = run {
                let dst = scene.draws[index]
                    .colours
                    .as_ref()
                    .expect("non-empty draw holds colour buffer");
                encoder.copy_buffer_to_buffer(&upload, source, dst, destination, size);
            }
        };
        for &(index, _, offset, size) in &eligible {
            let destination = scene.draws[index].colour_offset;
            run = match run {
                Some((first, source, start, length))
                    if scene.draws[first].colours == scene.draws[index].colours
                        && start + length == destination
                        && source + length == offset =>
                {
                    Some((first, source, start, length + size))
                }
                other => {
                    flush(other, &mut encoder);
                    Some((index, offset, destination, size))
                }
            };
        }
        flush(run, &mut encoder);
        self.submit_encoder(encoder, encode_started);
        Ok(())
    }

    fn vertex_stream(&self, label: &'static str, size: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    /// Grow the geometry stream to hold `bytes` (doubling when asked).
    fn grow_vertices(&self, surface: &mut GpuDraw, bytes: u64, double: bool) {
        if bytes > surface.vertex_capacity {
            let size = if double {
                bytes.max(surface.vertex_capacity.saturating_mul(2))
            } else {
                bytes
            };
            surface.vertices = Some(self.vertex_stream("live population vertices", size));
            surface.vertex_offset = 0;
            surface.vertex_capacity = size;
            surface.layout_eligible = false;
            surface.state_sorted = false;
        }
    }

    /// Grow the colour stream to hold `bytes` (doubling when asked).
    fn grow_colours(&self, surface: &mut GpuDraw, bytes: u64, double: bool) {
        if bytes > surface.colour_capacity {
            let size = if double {
                bytes.max(surface.colour_capacity.saturating_mul(2))
            } else {
                bytes
            };
            surface.colours = Some(self.vertex_stream("grown retained colours", size));
            surface.colour_offset = 0;
            surface.colour_capacity = size;
        }
    }

    /// Grow both streams to hold `vertices` vertices.
    fn grow_streams(&self, surface: &mut GpuDraw, vertices: u64, double: bool) {
        self.grow_vertices(surface, vertices * STATIC_STRIDE, double);
        self.grow_colours(surface, vertices * COLOUR_STRIDE, double);
    }

    /// A new vertex-stream buffer of `size` bytes filled by `write` through
    /// its mapped memory.
    fn stream_buffer(
        &self,
        label: &'static str,
        size: u64,
        write: impl FnOnce(wgpu::WriteOnly<'_, [u8]>),
    ) -> Result<wgpu::Buffer, String> {
        if size == 0 {
            return Ok(self.vertex_stream(label, 0));
        }
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut range = buffer
                .get_mapped_range_mut(..)
                .map_err(|error| format!("map new vertex buffer: {error:?}"))?;
            write(range.slice(..));
        }
        buffer.unmap();
        Ok(buffer)
    }

    /// New geometry and colour streams holding the draw's vertices, written
    /// straight into the buffers' mapped memory.
    fn vertex_buffers(&self, draw: &TexturedDraw<'_>) -> Result<StreamSlots, String> {
        validate_expansion(draw)?;
        if draw.vertices.is_empty() {
            return Ok(StreamSlots {
                vertices: None,
                vertex_offset: 0,
                vertex_capacity: 0,
                colours: None,
                colour_offset: 0,
                colour_capacity: 0,
            });
        }
        let vertices = draw.vertices.len() as u64;
        let v_size = vertices * STATIC_STRIDE;
        let c_size = vertices * COLOUR_STRIDE;
        Ok(StreamSlots {
            vertices: Some(
                self.stream_buffer("textured scene vertices", v_size, |bytes| {
                    write_static(draw, bytes)
                })?,
            ),
            vertex_offset: 0,
            vertex_capacity: v_size,
            colours: Some(
                self.stream_buffer("textured scene colours", c_size, |bytes| {
                    write_colours(draw, bytes)
                })?,
            ),
            colour_offset: 0,
            colour_capacity: c_size,
        })
    }

    /// Write a validated non-empty draw's vertices into both streams of `surface`,
    /// straight into the queue's staging memory rather than through a
    /// temporary `Vec` that `write_buffer` would copy again.
    fn write_vertices(&self, surface: &GpuDraw, draw: &TexturedDraw<'_>) {
        let vertices = draw.vertices.len() as u64;
        if vertices == 0 {
            return;
        }
        let vbuf = surface
            .vertices
            .as_ref()
            .expect("non-empty draw holds geometry buffer");
        let cbuf = surface
            .colours
            .as_ref()
            .expect("non-empty draw holds colour buffer");
        for (buffer, offset, stride, write) in [
            (
                vbuf,
                surface.vertex_offset,
                STATIC_STRIDE,
                write_static as fn(&TexturedDraw<'_>, wgpu::WriteOnly<'_, [u8]>),
            ),
            (cbuf, surface.colour_offset, COLOUR_STRIDE, write_colours),
        ] {
            let Some(size) = wgpu::BufferSize::new(vertices * stride) else {
                continue;
            };
            self.flush_if_pending_reads(buffer, offset, size.get());
            let mut view = self
                .queue
                .write_buffer_with(buffer, offset, size)
                .expect("vertex buffers hold the draw (checked by the caller)");
            write(draw, view.slice(..));
        }
    }

    /// Copy camera-dependent geometry with one temporary upload allocation.
    /// Validate all inputs before changing retained buffers or facade bindings;
    /// camera slots stay fixed. Queue order keeps these copies before draws.
    pub fn update_dynamic_vertices_batch(
        &self,
        scene: &mut PreparedScene,
        updates: &[(usize, TexturedDraw<'_>)],
    ) -> Result<(), String> {
        self.update_dynamic_vertices_batch_with_limit(
            scene,
            updates,
            self.device.limits().max_buffer_size,
        )
    }

    fn update_dynamic_vertices_batch_with_limit(
        &self,
        scene: &mut PreparedScene,
        updates: &[(usize, TexturedDraw<'_>)],
        upload_limit: u64,
    ) -> Result<(), String> {
        let oversized = updates.iter().fold(0u64, |bytes, (_, draw)| {
            bytes.saturating_add(draw.vertices.len() as u64 * (STATIC_STRIDE + COLOUR_STRIDE))
        }) > upload_limit;
        let mut geometry = Vec::<[u32; 9]>::new();
        let mut colours = Vec::<[f32; 6]>::new();
        let mut copies = Vec::with_capacity(updates.len());
        let mut materialized: Vec<(usize, DrawResources)> = Vec::new();
        let mut materialized_indices: HashSet<usize> = HashSet::new();
        let mut facades = Vec::new();
        let mut batch_cache = Arc::new(BindCache::default());
        for (index, draw) in updates {
            let surface = scene.draws.get(*index).ok_or("missing retained surface")?;
            if !retained_material_compatible(surface.mode, draw.mode) {
                return Err("dynamic surface material changed".into());
            }
            validate_expansion(draw)?;
            let offsets = (
                geometry.len() as u64 * STATIC_STRIDE,
                colours.len() as u64 * COLOUR_STRIDE,
            );
            if draw.vertices.is_empty() {
                self.validate_draw_textures(draw)?;
            } else if surface.resources.is_none() && !materialized_indices.contains(index) {
                let cache = surface.shared_camera.then_some(&mut batch_cache);
                let res = self.create_draw_resources(
                    draw,
                    &surface.camera,
                    surface.camera_offset,
                    cache,
                )?;
                materialized.push((*index, res));
                materialized_indices.insert(*index);
            } else if let Some(secondary) = self.retained_facade_image(draw)? {
                facades.push((*index, secondary));
            }
            if !oversized {
                for (i, vertex) in draw.vertices.iter().enumerate() {
                    let expanded = expand_vertex(draw, i, vertex);
                    geometry.push(static_vertex_words(draw, i, &expanded));
                    colours.push(colour_half(&expanded));
                }
            }
            copies.push((*index, draw.vertices.len() as u32, offsets));
        }
        // Several individually valid surfaces can exceed the limit for one
        // upload allocation. Preserve the existing per-surface path in that
        // case, after all input validation and before any retained mutation.
        // Oversized input is validated one surface at a time above, without
        // allocating a concatenation of the complete scene.
        if oversized {
            drop((geometry, colours));
            for (index, draw) in updates {
                self.update_dynamic_vertices(scene, *index, draw)?;
            }
            return Ok(());
        }
        for (index, draw) in updates {
            let surface = &mut scene.draws[*index];
            surface.mode = draw.mode;
        }
        for (index, res) in materialized {
            scene.draws[index].resources = Some(res);
        }
        if !batch_cache.0.is_empty() {
            Arc::make_mut(&mut scene.bind_cache)
                .0
                .extend(batch_cache.0.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        {
            let PreparedScene {
                draws, bind_cache, ..
            } = scene;
            for (index, secondary) in facades {
                let surface = &mut draws[index];
                let cache = surface.shared_camera.then_some(&mut *bind_cache);
                self.bind_retained_facade_in(surface, secondary, cache);
            }
        }
        for (index, draw) in updates {
            let surface = &mut scene.draws[*index];
            let count = draw.vertices.len() as u32;
            self.grow_streams(surface, u64::from(count), false);
            refresh_layout_state(surface, draw.mode, draw.vertices);
            surface.count = count;
        }
        if geometry.is_empty() {
            return Ok(());
        }
        let upload = |label, contents: &[u8]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::COPY_SRC,
                })
        };
        let geometry_upload = upload(
            "batched dynamic geometry upload",
            bytemuck::cast_slice(&geometry),
        );
        let colour_upload = upload(
            "batched dynamic colour upload",
            bytemuck::cast_slice(&colours),
        );
        let encode_started = self.profile_encode_started();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("batched dynamic vertex copies"),
            });
        for &(index, count, (geometry_offset, colour_offset)) in &copies {
            let surface = &scene.draws[index];
            let vertices = u64::from(count);
            if vertices != 0 {
                let vbuf = surface
                    .vertices
                    .as_ref()
                    .expect("non-empty draw holds geometry buffer");
                let cbuf = surface
                    .colours
                    .as_ref()
                    .expect("non-empty draw holds colour buffer");
                encoder.copy_buffer_to_buffer(
                    &geometry_upload,
                    geometry_offset,
                    vbuf,
                    surface.vertex_offset,
                    vertices * STATIC_STRIDE,
                );
                encoder.copy_buffer_to_buffer(
                    &colour_upload,
                    colour_offset,
                    cbuf,
                    surface.colour_offset,
                    vertices * COLOUR_STRIDE,
                );
            }
        }
        self.submit_encoder(encoder, encode_started);
        Ok(())
    }

    /// Upload independent per-draw camera/fog slots in one queue write. A GUI
    /// material refresh can introduce standalone buffers; retain its individual
    /// update behavior rather than assuming those buffers share this allocation.
    pub fn update_cameras(
        &self,
        scene: &PreparedScene,
        cameras: &[[f32; 16]],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        if cameras.len() != scene.draws.len() {
            return Err("camera and surface counts differ".into());
        }
        let Some(first) = scene.draws.first() else {
            return Ok(());
        };
        if scene.draws.iter().any(|draw| draw.camera != first.camera) {
            for (index, &camera) in cameras.iter().enumerate() {
                self.update_camera(scene, index, camera, fog)?;
            }
            return Ok(());
        }
        struct LastCameraUniform {
            mode: SurfaceMode,
            camera: [f32; 16],
            values: [f32; 24],
            frustum: Option<Frustum>,
        }
        let mut bytes = vec![0u8; first.camera.size() as usize];
        let mut last: Option<LastCameraUniform> = None;
        let mut last_written_slot: Option<(u64, SurfaceMode, [f32; 16])> = None;
        let stride = first.camera_frustums.stride;
        let mut frustum_guard = first.camera_frustums.slots.lock().ok();
        for (draw, &camera) in scene.draws.iter().zip(cameras) {
            if last_written_slot == Some((draw.camera_offset, draw.mode, camera)) {
                continue;
            }
            let (values, frustum) = match &last {
                Some(prev) if prev.mode == draw.mode && prev.camera == camera => {
                    (prev.values, prev.frustum)
                }
                _ => {
                    let vals = camera_uniform(draw.mode, camera, fog)?;
                    let fr = Frustum::from_view_projection(camera);
                    last = Some(LastCameraUniform {
                        mode: draw.mode,
                        camera,
                        values: vals,
                        frustum: fr,
                    });
                    (vals, fr)
                }
            };
            let offset = draw.camera_offset as usize;
            bytes[offset..offset + 96].copy_from_slice(bytemuck::cast_slice(&values));
            if let Some(slots) = frustum_guard.as_deref_mut() {
                let slot_idx = (draw.camera_offset / stride) as usize;
                if slot_idx < slots.len() {
                    slots[slot_idx] = frustum;
                }
            }
            last_written_slot = Some((draw.camera_offset, draw.mode, camera));
        }
        drop(frustum_guard);
        self.write_checked(&first.camera, 0, &bytes);
        for draw in &scene.draws {
            draw.forget_pixel_centre();
        }
        Ok(())
    }

    pub fn update_camera(
        &self,
        scene: &PreparedScene,
        index: usize,
        camera: [f32; 16],
        fog: Option<EyeFog>,
    ) -> Result<(), String> {
        let surface = scene.draws.get(index).ok_or("missing retained surface")?;
        let values = camera_uniform(surface.mode, camera, fog)?;
        self.write_checked(
            &surface.camera,
            surface.camera_offset,
            bytemuck::cast_slice(&values),
        );
        surface
            .camera_frustums
            .set_slot(surface.camera_offset, Frustum::from_view_projection(camera));
        surface.forget_pixel_centre();
        Ok(())
    }

    // Only the existing facade pipeline admits a secondary selector change.
    // The cache resolves the exact retained pixels; primary image, camera slot,
    // sampler and vertex allocation are preserved across a day/night boundary.
    fn upload_secondary(
        &self,
        mode: SurfaceMode,
        image: &SecondaryTexture<'_>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        if mode == SurfaceMode::FacadeBlend
            && image.width == 64
            && image.height == 64
            && image.mipmaps
            && let Some(current) = self.window_texture.borrow().as_ref()
            && current.pixels.as_ref() == image.rgba
        {
            return Ok((current.texture.clone(), current.view.clone()));
        }
        self.upload_texture(image.width, image.height, image.rgba, image.mipmaps)
    }

    fn retained_facade_image(
        &self,
        draw: &TexturedDraw<'_>,
    ) -> Result<Option<(wgpu::Texture, wgpu::TextureView)>, String> {
        if draw.mode != SurfaceMode::FacadeBlend {
            return Ok(None);
        }
        let image = draw
            .secondary
            .as_ref()
            .ok_or("retained facade secondary missing")?;
        self.upload_secondary(draw.mode, image).map(Some)
    }

    #[allow(clippy::mutable_key_type)]
    fn bind_retained_facade_in(
        &self,
        surface: &mut GpuDraw,
        secondary: (wgpu::Texture, wgpu::TextureView),
        cache: Option<&mut Arc<BindCache>>,
    ) {
        let Some(res) = surface.resources.as_mut() else {
            return;
        };
        let sampler = self.sampler_for_textures(surface.mode, &res.texture, Some(&secondary.0));
        if res
            .secondary
            .as_ref()
            .is_some_and(|old| old.0 == secondary.0)
            && res.sampler == *sampler
        {
            return;
        }
        res.sampler = sampler.clone();
        let key: BindKey = (
            Group0Layout::Facade,
            surface.camera_offset,
            res.texture.clone(),
            res.sampler.clone(),
            Some(secondary.0.clone()),
        );
        if let Some(cache) = cache {
            if let Some((group, id)) = cache.0.get(&key) {
                res.bind_group = group.clone();
                res.bind_id = *id;
                res.secondary = Some(secondary);
                return;
            }
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("retained facade texture bindings"),
                layout: &self.facade_pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &surface.camera,
                            offset: surface.camera_offset,
                            size: std::num::NonZeroU64::new(96),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&res.texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&res.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&secondary.1),
                    },
                ],
            });
            let id = new_bind_id();
            Arc::make_mut(cache).0.insert(key, (group.clone(), id));
            res.bind_group = group;
            res.bind_id = id;
            res.secondary = Some(secondary);
            return;
        }
        res.bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("retained facade texture bindings"),
            layout: &self.facade_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &surface.camera,
                        offset: surface.camera_offset,
                        size: std::num::NonZeroU64::new(96),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&res.texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&res.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&secondary.1),
                },
            ],
        });
        res.bind_id = new_bind_id();
        res.secondary = Some(secondary);
    }

    fn validate_draw_textures(&self, draw: &TexturedDraw<'_>) -> Result<(), String> {
        self.validate_texture(draw.width, draw.height, draw.rgba)?;
        if let Some(secondary) = &draw.secondary {
            self.validate_texture(secondary.width, secondary.height, secondary.rgba)?;
        }
        Ok(())
    }

    #[allow(clippy::mutable_key_type)]
    fn create_draw_resources(
        &self,
        draw: &TexturedDraw<'_>,
        camera: &wgpu::Buffer,
        camera_offset: u64,
        cache: Option<&mut Arc<BindCache>>,
    ) -> Result<DrawResources, String> {
        self.create_draw_resources_in(draw, camera, camera_offset, cache, None)
    }

    #[allow(clippy::mutable_key_type)]
    fn create_draw_resources_in(
        &self,
        draw: &TexturedDraw<'_>,
        camera: &wgpu::Buffer,
        camera_offset: u64,
        cache: Option<&mut Arc<BindCache>>,
        mut tex_memo: Option<&mut TextureSliceMemo>,
    ) -> Result<DrawResources, String> {
        let (texture, texture_view) = if let Some(memo) = &mut tex_memo {
            let mmpx =
                self.ui_mmpx && matches!(draw.mode, SurfaceMode::Overlay | SurfaceMode::UiDepth);
            let tkey = (
                draw.rgba.as_ptr() as usize,
                draw.rgba.len(),
                draw.width,
                draw.height,
                draw.mipmaps,
                mmpx,
                false,
            );
            if let Some(hit) = memo.get(&tkey) {
                hit.clone()
            } else {
                let uploaded = self.upload_primary(draw)?;
                memo.insert(tkey, uploaded.clone());
                uploaded
            }
        } else {
            self.upload_primary(draw)?
        };
        let secondary = match &draw.secondary {
            None => None,
            Some(image) => Some(if let Some(memo) = tex_memo {
                let window_candidate = draw.mode == SurfaceMode::FacadeBlend
                    && image.width == 64
                    && image.height == 64
                    && image.mipmaps;
                let tkey = (
                    image.rgba.as_ptr() as usize,
                    image.rgba.len(),
                    image.width,
                    image.height,
                    image.mipmaps,
                    false,
                    window_candidate,
                );
                if let Some(hit) = memo.get(&tkey) {
                    hit.clone()
                } else {
                    let uploaded = self.upload_secondary(draw.mode, image)?;
                    memo.insert(tkey, uploaded.clone());
                    uploaded
                }
            } else {
                self.upload_secondary(draw.mode, image)?
            }),
        };
        let sampler = self
            .sampler_for_textures(
                draw.mode,
                &texture,
                secondary.as_ref().map(|image| &image.0),
            )
            .clone();
        let (bind_group, bind_id) = if let Some(cache) = cache {
            let key: BindKey = (
                group0_layout(draw.mode),
                camera_offset,
                texture.clone(),
                sampler.clone(),
                secondary.as_ref().map(|(tex, _)| tex.clone()),
            );
            if let Some((group, id)) = cache.0.get(&key) {
                (group.clone(), *id)
            } else {
                let group = self.build_surface_bind_group(
                    draw.mode,
                    camera,
                    camera_offset,
                    &texture_view,
                    &sampler,
                    secondary.as_ref().map(|(_, view)| view),
                );
                let id = new_bind_id();
                Arc::make_mut(cache).0.insert(key, (group.clone(), id));
                (group, id)
            }
        } else {
            let group = self.build_surface_bind_group(
                draw.mode,
                camera,
                camera_offset,
                &texture_view,
                &sampler,
                secondary.as_ref().map(|(_, view)| view),
            );
            (group, new_bind_id())
        };
        Ok(DrawResources {
            texture,
            texture_view,
            sampler,
            bind_group,
            bind_id,
            secondary,
        })
    }

    fn build_surface_bind_group(
        &self,
        mode: SurfaceMode,
        camera: &wgpu::Buffer,
        camera_offset: u64,
        texture_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        secondary_view: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: camera,
                    offset: camera_offset,
                    size: std::num::NonZeroU64::new(96),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ];
        if let Some(view) = secondary_view {
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
        if mode == SurfaceMode::Stars
            && let Some(buffer) = &self.star_size
        {
            entries.push(wgpu::BindGroupEntry {
                binding: 4,
                resource: buffer.as_entire_binding(),
            });
        }
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("surface texture bindings"),
            layout: &self.pipeline_for(mode).get_bind_group_layout(0),
            entries: &entries,
        })
    }

    fn upload_draw(
        &self,
        draw: &TexturedDraw<'_>,
        camera: wgpu::Buffer,
        camera_offset: u64,
        view_projection: [f32; 16],
    ) -> Result<GpuDraw, String> {
        self.upload_draw_in(
            draw,
            camera,
            camera_offset,
            CameraFrustumTable::single(Frustum::from_view_projection(view_projection)),
            None,
            None,
            None,
        )
    }

    /// `upload_draw`, optionally reusing pre-packed shared vertex/colour slots,
    /// pre-built draw resources, or a shared bind-group cache.
    #[allow(clippy::too_many_arguments)]
    fn upload_draw_in(
        &self,
        draw: &TexturedDraw<'_>,
        camera: wgpu::Buffer,
        camera_offset: u64,
        camera_frustums: Arc<CameraFrustumTable>,
        slots: Option<StreamSlots>,
        ready_resources: Option<DrawResources>,
        cache: Option<&mut Arc<BindCache>>,
    ) -> Result<GpuDraw, String> {
        let slots = match slots {
            Some(slots) => {
                validate_expansion(draw)?;
                slots
            }
            None => self.vertex_buffers(draw)?,
        };
        let resources = if draw.vertices.is_empty() {
            self.validate_draw_textures(draw)?;
            None
        } else {
            Some(match ready_resources {
                Some(res) => res,
                None => self.create_draw_resources(draw, &camera, camera_offset, cache)?,
            })
        };
        let world_aabb = if frustum_cullable(draw.mode) {
            compute_world_aabb(draw.vertices)
        } else {
            None
        };
        Ok(GpuDraw {
            camera,
            camera_offset,
            shared_camera: false,
            pixel_centre: std::sync::atomic::AtomicU64::new(NO_PIXEL_CENTRE),
            mode: draw.mode,
            world_overlay: false,
            vertices: slots.vertices,
            vertex_offset: slots.vertex_offset,
            vertex_capacity: slots.vertex_capacity,
            colours: slots.colours,
            colour_offset: slots.colour_offset,
            colour_capacity: slots.colour_capacity,
            count: draw.vertices.len() as u32,
            resources,
            layout_eligible: false,
            state_sorted: false,
            degenerate: all_degenerate_triangles(draw.mode, draw.vertices),
            layout_rank: 0,
            original_count: 0,
            xz_hash: 0,
            original_y_bounds: [0., 0.],
            original_y_sum: 0.0,
            world_aabb,
            camera_frustums,
        })
    }

    /// Publish 4801f0's dirty shared window image into one retained GPU image.
    /// It bypasses the immutable image cache and refreshes every mip level.
    pub fn publish_window_texture(&self, pixels: Arc<[u8]>) -> Result<(), String> {
        if pixels.len() != 64 * 64 * 4 {
            return Err("window texture must be 64x64 RGBA".into());
        }
        let replacement = self.texture_overrides.as_ref().and_then(|index| {
            index.lookup(
                64,
                64,
                &pixels,
                self.device.limits().max_texture_dimension_2d,
            )
        });
        let (width, height, rgba) = replacement
            .as_ref()
            .map_or((64, 64, pixels.as_ref()), |image| {
                (image.width, image.height, image.rgba.as_slice())
            });
        let mut current = self.window_texture.borrow_mut();
        if let Some(image) = current
            .as_mut()
            .filter(|image| image.texture.width() == width && image.texture.height() == height)
        {
            let reduced = crate::texture::page_mipmaps(width, height, rgba)?;
            for (level, bytes) in std::iter::once(rgba)
                .chain(reduced.iter().map(Vec::as_slice))
                .enumerate()
            {
                let (width, height) = (width >> level, height >> level);
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &image.texture,
                        mip_level: level as u32,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            }
            image.pixels = pixels;
        } else {
            // Facade updates rebind if the replacement's dimensions changed.
            let (texture, view) = self.upload_texture_pixels(width, height, rgba, true)?;
            *current = Some(WindowTextureGpu {
                pixels,
                texture,
                view,
            });
        }
        Ok(())
    }

    fn upload_texture(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        mipmaps: bool,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        self.upload_texture_filtered(width, height, rgba, mipmaps, false)
    }

    fn upload_texture_filtered(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        mipmaps: bool,
        mmpx: bool,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        let upload = || self.upload_texture_uncached(width, height, rgba, mipmaps, mmpx);
        #[cfg(any(test, feature = "capture"))]
        if self.bypass_texture_cache.get() {
            return upload();
        }
        let source_hint = rgba.as_ptr() as usize;
        let mut cache = self.texture_cache.borrow_mut();
        if let Some(index) = cache.entries.iter().rposition(|entry| {
            entry.has_hint(source_hint)
                && (entry.key.0, entry.key.1, entry.key.2, entry.key.3)
                    == (width, height, mipmaps, mmpx)
                && entry.rgba.as_ref() == rgba
        }) {
            let entry = cache.entries.remove(index).unwrap();
            let result = (entry.texture.clone(), entry.view.clone());
            cache.entries.push_back(entry);
            return Ok(result);
        }
        let key = (width, height, mipmaps, mmpx, content_hash(rgba));
        if let Some(index) = cache
            .entries
            .iter()
            .rposition(|entry| entry.key == key && entry.rgba.as_ref() == rgba)
        {
            let mut entry = cache.entries.remove(index).unwrap();
            entry.record_hint(source_hint);
            let result = (entry.texture.clone(), entry.view.clone());
            cache.entries.push_back(entry);
            return Ok(result);
        }
        let result = upload()?;
        // CPU copy plus an upper bound for GPU image/mips. Very large textures
        // can still render, but do not evict the entire working set to cache one.
        let gpu_bytes = (result.0.width() as usize)
            .saturating_mul(result.0.height() as usize)
            .saturating_mul(4)
            .saturating_mul(if mipmaps { 2 } else { 1 });
        let resident_bytes = rgba.len().saturating_add(gpu_bytes);
        if resident_bytes <= TEXTURE_CACHE_BYTES {
            while cache.resident_bytes + resident_bytes > TEXTURE_CACHE_BYTES
                || cache.entries.len() >= TEXTURE_CACHE_ENTRIES
            {
                let oldest = cache.entries.pop_front().unwrap();
                cache.resident_bytes -= oldest.resident_bytes;
            }
            cache.entries.push_back(CachedTexture {
                key,
                source_hints: [source_hint, 0, 0, 0, 0, 0, 0, 0],
                source_hint_next: 1,
                rgba: Arc::from(rgba),
                texture: result.0.clone(),
                view: result.1.clone(),
                resident_bytes,
            });
            cache.resident_bytes += resident_bytes;
        }
        Ok(result)
    }

    fn upload_texture_uncached(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        mipmaps: bool,
        mmpx: bool,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        // Validate the caller's original image before consulting replacements.
        self.validate_texture(width, height, rgba)?;
        let replacement = self.texture_overrides.as_ref().and_then(|index| {
            index.lookup(
                width,
                height,
                rgba,
                self.device.limits().max_texture_dimension_2d,
            )
        });
        match replacement {
            Some(image) => {
                self.upload_texture_pixels(image.width, image.height, &image.rgba, mipmaps)
            }
            None => {
                let (width, height, pixels) = texture_upload_pixels(
                    width,
                    height,
                    rgba,
                    mmpx,
                    self.device.limits().max_texture_dimension_2d,
                )?;
                self.upload_texture_pixels(width, height, &pixels, mipmaps)
            }
        }
    }

    fn validate_texture(&self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("textured draw dimensions must be nonzero".into());
        }
        if width > self.device.limits().max_texture_dimension_2d
            || height > self.device.limits().max_texture_dimension_2d
        {
            return Err("textured draw exceeds device texture dimensions".into());
        }
        let texel_count = u64::from(width)
            .checked_mul(u64::from(height))
            .ok_or("textured draw dimensions overflow")?;
        let expected = texel_count.checked_mul(4).ok_or("RGBA length overflow")?;
        let expected_len =
            usize::try_from(expected).map_err(|_| "RGBA length exceeds host size")?;
        width.checked_mul(4).ok_or("texture row length overflow")?;
        if rgba.len() != expected_len {
            return Err(format!(
                "RGBA length {} does not match {}x{} texture ({expected})",
                rgba.len(),
                width,
                height
            ));
        }
        Ok(())
    }

    fn upload_texture_pixels(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        mipmaps: bool,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        self.validate_texture(width, height, rgba)?;
        let row_bytes = width * 4;
        let reduced = if mipmaps {
            crate::texture::page_mipmaps(width, height, rgba)?
        } else {
            Vec::new()
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("surface texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1 + reduced.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        for (index, rgba) in reduced.iter().enumerate() {
            let level = index as u32 + 1;
            let (width, height) = (width >> level, height >> level);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok((texture, texture_view))
    }

    fn pipeline_for(&self, mode: SurfaceMode) -> &wgpu::RenderPipeline {
        match mode {
            SurfaceMode::Diagnostic => &self.pipeline,
            SurfaceMode::Overlay => &self.overlay_pipeline,
            SurfaceMode::UiDepth => &self.ui_depth_pipeline,
            SurfaceMode::Sky => &self.sky_pipeline,
            SurfaceMode::Stars => &self.star_pipeline,
            SurfaceMode::ResultParticles => &self.result_particle_pipeline,
            SurfaceMode::ResultFireworks => &self.result_firework_pipeline,
            SurfaceMode::LightHalos => &self.halo_pipeline,
            SurfaceMode::LightPoolVolume => &self.light_pool_volume_pipeline,
            SurfaceMode::LightPoolGlow => &self.light_pool_glow_pipeline,
            SurfaceMode::ChimneySmoke => &self.chimney_smoke_pipeline,
            SurfaceMode::TreeFoliage => &self.tree_foliage_pipeline,
            SurfaceMode::Celestial => &self.celestial_pipeline,
            SurfaceMode::Clouds => &self.cloud_pipeline,
            SurfaceMode::StaticLit => &self.static_pipeline,
            SurfaceMode::StaticCutout => &self.static_cutout_pipeline,
            SurfaceMode::StaticOpaque => &self.static_opaque_pipeline,
            SurfaceMode::FacadeOpaque => &self.facade_opaque_pipeline,
            SurfaceMode::FacadeBlend => &self.facade_pipeline,
            SurfaceMode::LandlordMedallion => &self.landlord_medallion_pipeline,
            SurfaceMode::WaterBase => &self.water_pipeline,
            SurfaceMode::WaterFallback => &self.water_fallback_pipeline,
            SurfaceMode::WaterFirst => &self.water_first_pipeline,
            SurfaceMode::WaterQuality => &self.water_quality_pipeline,
        }
    }

    fn submit<'a>(
        &self,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        draws: impl IntoIterator<Item = &'a GpuDraw> + Clone,
        light_table: Option<&wgpu::BindGroup>,
        overlay: bool,
        preserve_depth: bool,
    ) {
        // Only UI overlay passes share an encoder. Anything else must see the
        // queue in order, so it first submits whatever is pending.
        let batched = overlay && self.batching.get();
        if !batched {
            self.flush_batch();
        }
        let encode_started = self.profile_encode_started();
        // 0045552f/00455555 place glyph edges half a logical pixel before
        // their integer origins; 004f0930/004f0f60 project UI into the D3D8
        // viewport, whose pixel centers are integers. wgpu centers are at
        // n + 0.5, so translate UI by half a target pixel after projection.
        // Applying this in target pixels also covers resized/enhanced frames.
        // The opt-in aspect layout draws UI through a narrower viewport, and
        // clip space spans that viewport, not the whole target.
        let geometry = |draw: &GpuDraw| {
            ui_render_geometry(
                self.aspect_ui && !draw.world_overlay,
                overlay,
                preserve_depth,
                target.texture().width(),
                target.texture().height(),
            )
        };
        for draw in draws.clone() {
            if draw.count == 0 {
                continue;
            }
            let (_, pixel_center) = geometry(draw);
            if target.texture().sample_count() == 1
                && matches!(draw.mode, SurfaceMode::Overlay | SurfaceMode::UiDepth)
            {
                self.write_pixel_center(draw, pixel_center);
            }
        }
        let state_sort = self.state_sort.get();
        let frustum_cull = !overlay && self.frustum_cull.get();
        let mut culled_draws = 0u32;
        let mut last_frustum_table: usize = 0;
        let mut cached_frustum_stride: u64 = 1;
        let mut cached_frustums: Vec<Option<Frustum>> = Vec::new();
        let mut ordered: Vec<&'a GpuDraw> = Vec::new();
        let mut run_start: Option<usize> = None;
        for draw in draws {
            if draw.count == 0 || draw.resources.is_none() {
                continue;
            }
            if frustum_cull && let Some(aabb) = &draw.world_aabb {
                let table_ptr = Arc::as_ptr(&draw.camera_frustums) as usize;
                if table_ptr != last_frustum_table {
                    last_frustum_table = table_ptr;
                    cached_frustum_stride = draw.camera_frustums.stride;
                    cached_frustums.clear();
                    if let Ok(guard) = draw.camera_frustums.slots.lock() {
                        cached_frustums.extend_from_slice(&guard);
                    }
                }
                let slot_idx = (draw.camera_offset / cached_frustum_stride) as usize;
                if let Some(Some(frustum)) = cached_frustums.get(slot_idx)
                    && !frustum.intersects_aabb(aabb)
                {
                    culled_draws += 1;
                    continue;
                }
            }
            let sortable = state_sort && draw.state_sorted && opaque_depth_tested(draw.mode);
            if draw.degenerate && !sortable {
                continue;
            }
            if sortable {
                if let Some(start) = run_start
                    && ordered[start].camera != draw.camera
                {
                    ordered[start..].sort_by_key(|d| d.layout_rank);
                    run_start = Some(ordered.len());
                } else if run_start.is_none() {
                    run_start = Some(ordered.len());
                }
            } else if let Some(start) = run_start.take()
                && ordered.len() - start > 1
            {
                ordered[start..].sort_by_key(|d| d.layout_rank);
            }
            ordered.push(draw);
        }
        if let Some(start) = run_start
            && ordered.len() - start > 1
        {
            ordered[start..].sort_by_key(|d| d.layout_rank);
        }
        let record_started = std::time::Instant::now();
        let mut stats = SubmitStats {
            culled_draws,
            ..SubmitStats::default()
        };
        if batched {
            let full_viewport = [0, 0, target.texture().width(), target.texture().height()];
            let mut items = Vec::new();
            let mut incoming_uses_depth = false;
            let mut i = 0;
            while i < ordered.len() {
                let draw = ordered[i];
                if draw.degenerate {
                    i += 1;
                    continue;
                }
                let mut total = draw.count;
                let mut visible_total = draw.count;
                let mut next = i + 1;
                while next < ordered.len() && draw.continues_into(total, ordered[next]) {
                    total += ordered[next].count;
                    if !ordered[next].degenerate {
                        visible_total = total;
                    }
                    next += 1;
                }
                let total = visible_total;
                stats.input_draws +=
                    ordered[i..next].iter().filter(|d| !d.degenerate).count() as u32;
                stats.draw_calls += 1;
                let scaled_stars = draw.mode == SurfaceMode::Stars && self.star_size.is_some();
                stats.submitted_vertices += if scaled_stars { draw.count * 6 } else { total };
                if draw.mode != SurfaceMode::Overlay {
                    incoming_uses_depth = true;
                }
                let viewport = if !preserve_depth {
                    Some(if self.aspect_ui {
                        geometry(draw).0.unwrap_or(full_viewport)
                    } else {
                        full_viewport
                    })
                } else {
                    None
                };
                items.push(PendingDrawItem {
                    draw: draw.clone(),
                    total,
                    viewport,
                    light_table: light_table.cloned(),
                });
                i = next;
            }
            self.submit_stats.set(stats);
            if items.is_empty() {
                return;
            }
            let mut pending = self.batch.borrow_mut();
            let batch = pending.get_or_insert_with(|| self.new_batch());
            for item in &items {
                batch
                    .camera_slots
                    .entry(item.draw.camera.clone())
                    .or_default()
                    .push(item.draw.camera_offset);
                if let Some(vbuf) = &item.draw.vertices {
                    batch.vertex_buffers.insert(vbuf.clone());
                }
                if let Some(cbuf) = &item.draw.colours {
                    batch.vertex_buffers.insert(cbuf.clone());
                }
            }
            let can_merge = batch.passes.last().is_some_and(|prev| {
                prev.target == *target
                    && prev.depth == *depth
                    && prev.preserve_depth == preserve_depth
                    && (preserve_depth || !prev.uses_depth || !incoming_uses_depth)
            });
            if can_merge {
                let prev = batch.passes.last_mut().expect("checked above");
                prev.uses_depth |= incoming_uses_depth;
                prev.items.extend(items);
            } else {
                batch.passes.push(PendingPass {
                    target: target.clone(),
                    depth: depth.clone(),
                    preserve_depth,
                    uses_depth: incoming_uses_depth,
                    items,
                });
            }
            batch.encode += record_started.elapsed();
            return;
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if overlay {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.025,
                                g: 0.035,
                                b: 0.05,
                                a: 1.,
                            })
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: if preserve_depth {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(1.)
                        },
                        store: if overlay && !preserve_depth {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let light_table = light_table.unwrap_or(&self.empty_light_table);
            let target_samples = target.texture().sample_count();
            let mut current_pipeline: Option<*const wgpu::RenderPipeline> = None;
            let mut current_bind_group0: Option<u64> = None;
            let mut light_table_group0: Option<u8> = None;
            let mut current_vb0: Option<(&wgpu::Buffer, u64)> = None;
            let mut current_vb1: Option<(&wgpu::Buffer, u64)> = None;
            let mut previous_viewport = None;
            let mut i = 0;
            while i < ordered.len() {
                let draw = ordered[i];
                if draw.degenerate {
                    i += 1;
                    continue;
                }
                let mut total = draw.count;
                let mut visible_total = draw.count;
                let mut next = i + 1;
                while next < ordered.len() && draw.continues_into(total, ordered[next]) {
                    total += ordered[next].count;
                    if !ordered[next].degenerate {
                        visible_total = total;
                    }
                    next += 1;
                }
                let total = visible_total;
                stats.input_draws +=
                    ordered[i..next].iter().filter(|d| !d.degenerate).count() as u32;
                if self.aspect_ui && overlay && !preserve_depth {
                    let viewport = geometry(draw).0.unwrap_or([
                        0,
                        0,
                        target.texture().width(),
                        target.texture().height(),
                    ]);
                    if previous_viewport != Some(viewport) {
                        let [x, y, w, h] = viewport;
                        pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
                        pass.set_scissor_rect(x, y, w, h);
                        previous_viewport = Some(viewport);
                    }
                }
                let pipeline = match (&self.single_sample_ui, target_samples, draw.mode) {
                    (Some([overlay, _]), 1, SurfaceMode::Overlay) => overlay,
                    (Some([_, ui_depth]), 1, SurfaceMode::UiDepth) => ui_depth,
                    _ => self.pipeline_for(draw.mode),
                };
                let pipeline_ptr = std::ptr::from_ref(pipeline);
                if current_pipeline != Some(pipeline_ptr) {
                    pass.set_pipeline(pipeline);
                    current_pipeline = Some(pipeline_ptr);
                    stats.pipeline_binds += 1;
                }
                let res = draw
                    .resources
                    .as_ref()
                    .expect("non-empty draw holds GPU resources");
                // Keep texture, view, and sampler owned until submission; the
                // bind group references each resource for this pass.
                let _keep_alive = (
                    &res.texture,
                    &res.texture_view,
                    &res.sampler,
                    &res.secondary,
                );
                if current_bind_group0 != Some(res.bind_id) {
                    pass.set_bind_group(0, &res.bind_group, &[]);
                    current_bind_group0 = Some(res.bind_id);
                    stats.bind_group_binds += 1;
                }
                if mode_supports_light_table(draw.mode) {
                    let group0 = u8::from(matches!(
                        draw.mode,
                        SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque
                    ));
                    if light_table_group0 != Some(group0) {
                        pass.set_bind_group(1, light_table, &[]);
                        light_table_group0 = Some(group0);
                        stats.bind_group_binds += 1;
                    }
                } else {
                    light_table_group0 = None;
                }
                let vbuf = draw
                    .vertices
                    .as_ref()
                    .expect("non-empty draw holds geometry buffer");
                let cbuf = draw
                    .colours
                    .as_ref()
                    .expect("non-empty draw holds colour buffer");
                let scaled_stars = draw.mode == SurfaceMode::Stars && self.star_size.is_some();
                if let Some(first) = draw
                    .first_vertex()
                    .filter(|&first| !scaled_stars && first.checked_add(total).is_some())
                {
                    if current_vb0 != Some((vbuf, 0)) {
                        pass.set_vertex_buffer(0, vbuf.slice(..));
                        current_vb0 = Some((vbuf, 0));
                        stats.vertex_buffer_binds += 1;
                    }
                    if current_vb1 != Some((cbuf, 0)) {
                        pass.set_vertex_buffer(1, cbuf.slice(..));
                        current_vb1 = Some((cbuf, 0));
                        stats.vertex_buffer_binds += 1;
                    }
                    pass.draw(first..first + total, 0..1);
                } else {
                    if current_vb0 != Some((vbuf, draw.vertex_offset)) {
                        pass.set_vertex_buffer(0, vbuf.slice(draw.vertex_offset..));
                        current_vb0 = Some((vbuf, draw.vertex_offset));
                        stats.vertex_buffer_binds += 1;
                    }
                    if current_vb1 != Some((cbuf, draw.colour_offset)) {
                        pass.set_vertex_buffer(1, cbuf.slice(draw.colour_offset..));
                        current_vb1 = Some((cbuf, draw.colour_offset));
                        stats.vertex_buffer_binds += 1;
                    }
                    if scaled_stars {
                        pass.draw(0..6, 0..draw.count);
                    } else {
                        pass.draw(0..total, 0..1);
                    }
                }
                stats.draw_calls += 1;
                stats.submitted_vertices += if scaled_stars { draw.count * 6 } else { total };
                i = next;
            }
        }
        self.submit_stats.set(stats);
        self.submit_encoder(encoder, encode_started);
    }

    /// Record UI overlay passes into one shared encoder and submit them together
    /// at `flush_batch`. Pixels are unchanged; call `flush_batch` before anything
    /// that reads the target (presentation, readback, screenshots).
    pub fn set_batching(&self, enabled: bool) {
        if !enabled {
            self.flush_batch();
        }
        self.batching.set(enabled);
    }

    fn new_batch(&self) -> PendingBatch {
        PendingBatch {
            passes: Vec::new(),
            camera_slots: HashMap::new(),
            vertex_buffers: HashSet::new(),
            encode: std::time::Duration::ZERO,
        }
    }

    /// Submit every recorded overlay pass in one queue submission.
    pub fn flush_batch(&self) {
        let Some(batch) = self.batch.borrow_mut().take() else {
            return;
        };
        if batch.passes.is_empty() {
            return;
        }
        let finish_started = self.profile_encode_started();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("batched overlay passes"),
            });
        self.last_batch_render_passes.set(batch.passes.len() as u32);
        for pending_pass in &batch.passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &pending_pass.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &pending_pass.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: if pending_pass.preserve_depth {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(1.)
                        },
                        store: if pending_pass.preserve_depth {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let target_samples = pending_pass.target.texture().sample_count();
            let mut current_pipeline: Option<*const wgpu::RenderPipeline> = None;
            let mut current_bind_group0: Option<u64> = None;
            let mut light_table_group0: Option<u8> = None;
            let mut current_vb0: Option<(&wgpu::Buffer, u64)> = None;
            let mut current_vb1: Option<(&wgpu::Buffer, u64)> = None;
            let mut previous_viewport = None;
            for item in &pending_pass.items {
                let draw = &item.draw;
                let total = item.total;
                if let Some(viewport) = item.viewport
                    && previous_viewport != Some(viewport)
                {
                    let [x, y, w, h] = viewport;
                    pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
                    pass.set_scissor_rect(x, y, w, h);
                    previous_viewport = Some(viewport);
                }
                let pipeline = match (&self.single_sample_ui, target_samples, draw.mode) {
                    (Some([overlay, _]), 1, SurfaceMode::Overlay) => overlay,
                    (Some([_, ui_depth]), 1, SurfaceMode::UiDepth) => ui_depth,
                    _ => self.pipeline_for(draw.mode),
                };
                let pipeline_ptr = std::ptr::from_ref(pipeline);
                if current_pipeline != Some(pipeline_ptr) {
                    pass.set_pipeline(pipeline);
                    current_pipeline = Some(pipeline_ptr);
                }
                let res = draw
                    .resources
                    .as_ref()
                    .expect("non-empty draw holds GPU resources");
                if current_bind_group0 != Some(res.bind_id) {
                    pass.set_bind_group(0, &res.bind_group, &[]);
                    current_bind_group0 = Some(res.bind_id);
                }
                if mode_supports_light_table(draw.mode) {
                    let group0 = u8::from(matches!(
                        draw.mode,
                        SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque
                    ));
                    let lt = item.light_table.as_ref().unwrap_or(&self.empty_light_table);
                    if light_table_group0 != Some(group0) {
                        pass.set_bind_group(1, lt, &[]);
                        light_table_group0 = Some(group0);
                    }
                } else {
                    light_table_group0 = None;
                }
                let vbuf = draw
                    .vertices
                    .as_ref()
                    .expect("non-empty draw holds geometry buffer");
                let cbuf = draw
                    .colours
                    .as_ref()
                    .expect("non-empty draw holds colour buffer");
                let scaled_stars = draw.mode == SurfaceMode::Stars && self.star_size.is_some();
                if let Some(first) = draw
                    .first_vertex()
                    .filter(|&first| !scaled_stars && first.checked_add(total).is_some())
                {
                    if current_vb0 != Some((vbuf, 0)) {
                        pass.set_vertex_buffer(0, vbuf.slice(..));
                        current_vb0 = Some((vbuf, 0));
                    }
                    if current_vb1 != Some((cbuf, 0)) {
                        pass.set_vertex_buffer(1, cbuf.slice(..));
                        current_vb1 = Some((cbuf, 0));
                    }
                    pass.draw(first..first + total, 0..1);
                } else {
                    if current_vb0 != Some((vbuf, draw.vertex_offset)) {
                        pass.set_vertex_buffer(0, vbuf.slice(draw.vertex_offset..));
                        current_vb0 = Some((vbuf, draw.vertex_offset));
                    }
                    if current_vb1 != Some((cbuf, draw.colour_offset)) {
                        pass.set_vertex_buffer(1, cbuf.slice(draw.colour_offset..));
                        current_vb1 = Some((cbuf, draw.colour_offset));
                    }
                    if scaled_stars {
                        pass.draw(0..6, 0..draw.count);
                    } else {
                        pass.draw(0..total, 0..1);
                    }
                }
            }
        }
        let commands = encoder.finish();
        let submit_started = finish_started.map(|_| std::time::Instant::now());
        {
            let _stage = crate::stall_stage!("queue submit");
            self.queue.submit([commands])
        };
        if let (Some(profile), Some(finish), Some(submit)) =
            (&self.submission_profile, finish_started, submit_started)
        {
            profile(batch.encode + (submit - finish), submit.elapsed());
        }
    }

    /// Whether a queued write to `[offset, offset + len)` of `buffer` would change
    /// data that a recorded, still unsubmitted pass reads.
    fn pending_reads(&self, buffer: &wgpu::Buffer, offset: u64, len: u64) -> bool {
        let pending = self.batch.borrow();
        let Some(batch) = pending.as_ref() else {
            return false;
        };
        batch.vertex_buffers.contains(buffer)
            || batch.camera_slots.get(buffer).is_some_and(|slots| {
                slots
                    .iter()
                    .any(|&slot| offset < slot + CAMERA_SLOT_BYTES && slot < offset + len)
            })
    }

    /// `queue.write_buffer` / `write_buffer_with` is applied before the NEXT
    /// submit, so a write that lands while a recorded pass still needs the old
    /// contents submits that pass first.
    fn flush_if_pending_reads(&self, buffer: &wgpu::Buffer, offset: u64, len: u64) {
        if self.pending_reads(buffer, offset, len) {
            self.flush_batch();
        }
    }

    fn write_checked(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]) {
        self.flush_if_pending_reads(buffer, offset, data.len() as u64);
        self.queue.write_buffer(buffer, offset, data);
    }

    /// The shift only changes with the target (or layout), so skip the write
    /// when this slot already holds it, in this frame or an earlier one. A
    /// pass recorded in the pending batch that reads the slot is submitted
    /// before a different value lands.
    fn write_pixel_center(&self, draw: &GpuDraw, centre: [f32; 2]) {
        let bits = (u64::from(centre[0].to_bits()) << 32) | u64::from(centre[1].to_bits());
        if draw
            .pixel_centre
            .swap(bits, std::sync::atomic::Ordering::Relaxed)
            == bits
        {
            return;
        }
        self.write_checked(
            &draw.camera,
            draw.camera_offset + 88,
            bytemuck::cast_slice(&centre),
        );
    }

    /// Read a clock only when CPU submission profiling is explicitly enabled.
    pub fn profile_encode_started(&self) -> Option<std::time::Instant> {
        self.submission_profile
            .as_ref()
            .map(|_| std::time::Instant::now())
    }

    /// Keep command finish in encoding, and measure queue submission separately.
    pub fn submit_encoder(
        &self,
        encoder: wgpu::CommandEncoder,
        encode_started: Option<std::time::Instant>,
    ) {
        // Later submissions must not overtake recorded overlay passes.
        self.flush_batch();
        let commands = encoder.finish();
        let submit_started = encode_started.map(|_| std::time::Instant::now());
        {
            let _stage = crate::stall_stage!("queue submit");
            self.queue.submit([commands])
        };
        if let (Some(profile), Some(encode), Some(submit)) =
            (&self.submission_profile, encode_started, submit_started)
        {
            let elapsed = submit.elapsed();
            profile(submit - encode, elapsed);
        }
    }
}

#[cfg(test)]
#[path = "render/pavement_tests.rs"]
mod pavement_tests;

mod retain;
#[cfg(all(test, feature = "capture"))]
#[path = "render/retain_tests.rs"]
mod retain_tests;

#[cfg(test)]
#[path = "render/single_city_pass_tests.rs"]
mod single_city_pass_tests;

#[cfg(test)]
#[path = "render/facade_option_tests.rs"]
mod facade_option_tests;

#[cfg(test)]
#[path = "render/pixel_centre_tests.rs"]
mod pixel_centre_tests;

#[cfg(test)]
mod anisotropy_tests;

#[cfg(test)]
#[path = "render/direct_upload_tests.rs"]
mod direct_upload_tests;

/// No viewport/scissor override outside the opt-in UI pass; its shift retains
/// the original target-sized calculation exactly.
fn ui_render_geometry(
    aspect_ui: bool,
    overlay: bool,
    preserve_depth: bool,
    width: u32,
    height: u32,
) -> (Option<[u32; 4]>, [f32; 2]) {
    let viewport =
        (aspect_ui && overlay && !preserve_depth).then(|| aspect_ui_viewport(width, height));
    let [_, _, ui_width, ui_height] = viewport.unwrap_or([0, 0, width, height]);
    (viewport, [1. / ui_width as f32, -1. / ui_height as f32])
}

/// Centred 4:3 UI viewport `[x, y, width, height]` in whole target pixels.
/// A fractional origin or size would put every UI edge between pixels (a
/// 1707x960 fixed-scale target at 16:9 has an odd margin), so the size is
/// rounded and the origin floored; the canvas is then at most one pixel off
/// centre.
pub fn aspect_ui_viewport(width: u32, height: u32) -> [u32; 4] {
    let scale = (width as f32 / 4.).min(height as f32 / 3.);
    let w = ((scale * 4.).round() as u32).clamp(1, width.max(1));
    let h = ((scale * 3.).round() as u32).clamp(1, height.max(1));
    [
        (width - w.min(width)) / 2,
        (height - h.min(height)) / 2,
        w,
        h,
    ]
}

#[cfg(test)]
mod aspect_ui_viewport_tests {
    use super::{aspect_ui_viewport, ui_render_geometry};

    #[test]
    fn legacy_ui_geometry_matches_main_exactly() {
        // Main uses the full target's default viewport/scissor and these two
        // reciprocals for every non-aspect layout. Original is fixed 1280x960;
        // stretch/pillarbox also cover half scale and native 16:9 targets.
        for (layout, sizes) in [
            ("Original", &[[1280, 960]][..]),
            ("stretch", &[[1280, 960], [640, 480], [1920, 1080]][..]),
            ("pillarbox", &[[1280, 960], [640, 480], [1440, 1080]][..]),
        ] {
            for &[width, height] in sizes {
                let full_target = [0, 0, width, height];
                let main_shift = [1. / width as f32, -1. / height as f32];
                for overlay in [false, true] {
                    for preserve_depth in [false, true] {
                        let (viewport, shift) =
                            ui_render_geometry(false, overlay, preserve_depth, width, height);
                        assert_eq!(viewport, None, "{layout}");
                        assert_eq!(viewport.unwrap_or(full_target), full_target, "viewport");
                        assert_eq!(viewport.unwrap_or(full_target), full_target, "scissor");
                        assert_eq!(shift.map(f32::to_bits), main_shift.map(f32::to_bits));
                    }
                }
            }
        }
        // Even aspect mode must leave world and depth-preserving passes alone.
        for (overlay, preserve_depth) in [(false, false), (false, true), (true, true)] {
            let (viewport, shift) = ui_render_geometry(true, overlay, preserve_depth, 1707, 960);
            assert_eq!(viewport, None);
            assert_eq!(
                shift.map(f32::to_bits),
                [1. / 1707., -1. / 960.].map(f32::to_bits)
            );
        }
    }

    #[test]
    fn aspect_ui_viewport_is_centred_four_by_three_on_whole_pixels() {
        assert_eq!(aspect_ui_viewport(1280, 960), [0, 0, 1280, 960]);
        assert_eq!(aspect_ui_viewport(1920, 1080), [240, 0, 1440, 1080]);
        // Fixed scale at 16:9: the 427-pixel margin splits 213/214.
        assert_eq!(aspect_ui_viewport(1707, 960), [213, 0, 1280, 960]);
        assert_eq!(aspect_ui_viewport(800, 800), [0, 100, 800, 600]);
        assert_eq!(aspect_ui_viewport(1, 1), [0, 0, 1, 1]);
    }
}

#[cfg(all(test, feature = "capture"))]
mod ui_pixel_center_tests;

#[cfg(test)]
mod batching_tests;

#[cfg(test)]
#[path = "render/draw_batching_tests.rs"]
mod draw_batching_tests;

fn camera_uniform(
    mode: SurfaceMode,
    camera: [f32; 16],
    fog: Option<EyeFog>,
) -> Result<[f32; 24], String> {
    if !camera.into_iter().all(f32::is_finite) {
        return Err("non-finite draw camera".into());
    }
    let mut values = [0.; 24];
    values[..16].copy_from_slice(&camera);
    // 004f4230 supplies FF in the hardware billboard's specular fog byte.
    // Retain that fully visible vertex-fog result for tree crowns. Applying
    // city eye-depth fog here washes the already-lit foliage into the lawns.
    // See COMPATIBILITY.md for the original's alternative table-fog path.
    if let Some(fog) = fog.filter(|_| mode != SurfaceMode::TreeFoliage) {
        if !fog.start.is_finite() || !fog.end.is_finite() || fog.end <= fog.start {
            return Err("fog requires finite, increasing distances".into());
        }
        values[16..20].copy_from_slice(&[
            ((fog.color >> 16) & 255) as f32 / 255.,
            ((fog.color >> 8) & 255) as f32 / 255.,
            (fog.color & 255) as f32 / 255.,
            1.,
        ]);
        values[20] = fog.start;
        values[21] = fog.end;
    }
    Ok(values)
}

#[test]
fn fog_uniform_switch_preserves_enabled_bytes_and_disables_blending() {
    let camera = [1.; 16];
    let fog = EyeFog {
        color: 0xff4080c0,
        start: 100.,
        end: 3000.,
    };
    let mut expected = [0.; 24];
    expected[..16].copy_from_slice(&camera);
    expected[16..22].copy_from_slice(&[64. / 255., 128. / 255., 192. / 255., 1., 100., 3000.]);
    assert_eq!(
        camera_uniform(SurfaceMode::StaticLit, camera, Some(fog))
            .unwrap()
            .map(f32::to_bits),
        expected.map(f32::to_bits)
    );
    let off = camera_uniform(SurfaceMode::StaticLit, camera, None).unwrap();
    assert_eq!(off[..16], camera);
    assert_eq!(off[16..], [0.; 8]);
}

#[cfg(test)]
mod foliage_fog_tests {
    use super::*;

    #[test]
    fn production_camera_uniform_preserves_tree_crowns_in_a_fogged_city() {
        let camera =
            crate::camera::projection(53., 40., 3000., 1024, 768, [0., 1., 0., 1.]).unwrap();
        let fog = Some(EyeFog {
            color: 0xff204080,
            start: 100.,
            end: 900.,
        });
        // These are the same material-specific uniforms used for initial
        // preparation, surface refreshes and retained camera/daylight updates.
        let leaves = camera_uniform(SurfaceMode::TreeFoliage, camera, fog).unwrap();
        assert_eq!(&leaves[..16], &camera);
        assert_eq!(&leaves[16..], &[0.; 8]);
        for mode in [SurfaceMode::StaticLit, SurfaceMode::StaticOpaque] {
            let city = camera_uniform(mode, camera, fog).unwrap();
            assert_eq!(&city[..16], &camera);
            assert_eq!(city[19], 1.);
            assert_eq!(&city[20..22], &[100., 900.]);
            assert_eq!(&city[16..19], &[32. / 255., 64. / 255., 128. / 255.]);
        }
        assert_eq!(
            leaves,
            camera_uniform(SurfaceMode::TreeFoliage, camera, None).unwrap(),
        );
    }
}

/// The consistency checks made before any vertex bytes are built.
fn validate_expansion(draw: &TexturedDraw<'_>) -> Result<(), String> {
    if draw
        .specular
        .is_some_and(|s| s.len() != draw.vertices.len())
    {
        return Err("specular and vertex counts differ".into());
    }
    if matches!(
        draw.mode,
        SurfaceMode::FacadeBlend
            | SurfaceMode::FacadeOpaque
            | SurfaceMode::Clouds
            | SurfaceMode::WaterFirst
            | SurfaceMode::WaterQuality
    ) != draw.secondary.is_some()
    {
        return Err("two-layer material requires its secondary texture".into());
    }
    if draw
        .secondary
        .as_ref()
        .is_some_and(|s| s.uv.len() != draw.vertices.len())
    {
        return Err("secondary UV and vertex counts differ".into());
    }
    if draw
        .diffuse_alpha
        .is_some_and(|a| a.len() != draw.vertices.len())
    {
        return Err("diffuse alpha and vertex counts differ".into());
    }
    if draw
        .light_keys
        .is_some_and(|keys| keys.len() != draw.vertices.len())
    {
        return Err("light key and vertex counts differ".into());
    }
    Ok(())
}

/// One expanded vertex: the eight scene floats, then specular, secondary UV
/// and the diffuse alpha, in the layout the vertex shader reads.
fn expand_vertex(draw: &TexturedDraw<'_>, i: usize, v: &[f32; 8]) -> [f32; 14] {
    let mut out = [0.; 14];
    out[..8].copy_from_slice(v);
    // Absence of a per-vertex override means opaque diffuse color.
    // Zero silently hides alpha-blended original material pages.
    out[13] = 1.;
    if let Some(specular) = draw.specular {
        out[8..11].copy_from_slice(&specular[i]);
    }
    if let Some(secondary) = &draw.secondary {
        out[11..13].copy_from_slice(&secondary.uv[i]);
        if draw.mode != SurfaceMode::FacadeOpaque {
            out[13] = f32::from(secondary.diffuse_alpha) / 255.;
        }
    }
    if let Some(alpha) = draw.diffuse_alpha {
        out[13] = f32::from(alpha[i]) / 255.;
    }
    out
}

/// The geometry half of an expanded vertex: position, UV, secondary UV, alpha,
/// and 1-based light-key table index (`0` uses direct vertex colours).
fn static_vertex_words(draw: &TexturedDraw<'_>, i: usize, e: &[f32; 14]) -> [u32; 9] {
    let key = draw.light_keys.map_or(0, |keys| keys[i]);
    [
        e[0].to_bits(),
        e[1].to_bits(),
        e[2].to_bits(),
        e[6].to_bits(),
        e[7].to_bits(),
        e[11].to_bits(),
        e[12].to_bits(),
        e[13].to_bits(),
        key,
    ]
}

/// The colour half of an expanded vertex: diffuse, then specular.
fn colour_half(e: &[f32; 14]) -> [f32; 6] {
    [e[3], e[4], e[5], e[8], e[9], e[10]]
}

/// Write the draw's geometry stream (36 bytes a vertex) into mapped memory.
fn write_static(draw: &TexturedDraw<'_>, bytes: wgpu::WriteOnly<'_, [u8]>) {
    let (vertices, _) = bytes.into_chunks::<36>();
    let const_alpha_bits = match &draw.secondary {
        Some(sec) if draw.mode != SurfaceMode::FacadeOpaque => {
            (f32::from(sec.diffuse_alpha) / 255.).to_bits()
        }
        _ => 1.0f32.to_bits(),
    };
    match (&draw.secondary, draw.diffuse_alpha, draw.light_keys) {
        (None, None, Some(keys)) => {
            vertices.write_iter(draw.vertices.iter().zip(keys).map(|(v, &key)| {
                bytemuck::cast::<[u32; 9], [u8; 36]>([
                    v[0].to_bits(),
                    v[1].to_bits(),
                    v[2].to_bits(),
                    v[6].to_bits(),
                    v[7].to_bits(),
                    0,
                    0,
                    const_alpha_bits,
                    key,
                ])
            }));
        }
        (None, None, None) => {
            vertices.write_iter(draw.vertices.iter().map(|v| {
                bytemuck::cast::<[u32; 9], [u8; 36]>([
                    v[0].to_bits(),
                    v[1].to_bits(),
                    v[2].to_bits(),
                    v[6].to_bits(),
                    v[7].to_bits(),
                    0,
                    0,
                    const_alpha_bits,
                    0,
                ])
            }));
        }
        (Some(sec), None, Some(keys)) => {
            vertices.write_iter(draw.vertices.iter().zip(sec.uv).zip(keys).map(
                |((v, suv), &key)| {
                    bytemuck::cast::<[u32; 9], [u8; 36]>([
                        v[0].to_bits(),
                        v[1].to_bits(),
                        v[2].to_bits(),
                        v[6].to_bits(),
                        v[7].to_bits(),
                        suv[0].to_bits(),
                        suv[1].to_bits(),
                        const_alpha_bits,
                        key,
                    ])
                },
            ));
        }
        (Some(sec), None, None) => {
            vertices.write_iter(draw.vertices.iter().zip(sec.uv).map(|(v, suv)| {
                bytemuck::cast::<[u32; 9], [u8; 36]>([
                    v[0].to_bits(),
                    v[1].to_bits(),
                    v[2].to_bits(),
                    v[6].to_bits(),
                    v[7].to_bits(),
                    suv[0].to_bits(),
                    suv[1].to_bits(),
                    const_alpha_bits,
                    0,
                ])
            }));
        }
        _ => {
            let sec_uv = draw.secondary.as_ref().map(|s| s.uv);
            let alphas = draw.diffuse_alpha;
            let keys = draw.light_keys;
            vertices.write_iter(draw.vertices.iter().enumerate().map(|(i, v)| {
                let (su, sv) = sec_uv.map_or((0, 0), |uv| (uv[i][0].to_bits(), uv[i][1].to_bits()));
                let alpha = alphas.map_or(const_alpha_bits, |a| (f32::from(a[i]) / 255.).to_bits());
                let key = keys.map_or(0, |k| k[i]);
                bytemuck::cast::<[u32; 9], [u8; 36]>([
                    v[0].to_bits(),
                    v[1].to_bits(),
                    v[2].to_bits(),
                    v[6].to_bits(),
                    v[7].to_bits(),
                    su,
                    sv,
                    alpha,
                    key,
                ])
            }));
        }
    }
}

/// Write the draw's colour stream (24 bytes a vertex) into mapped memory.
fn write_colours(draw: &TexturedDraw<'_>, bytes: wgpu::WriteOnly<'_, [u8]>) {
    let (vertices, _) = bytes.into_chunks::<24>();
    if let Some(specular) = draw.specular {
        vertices.write_iter(draw.vertices.iter().zip(specular).map(|(v, s)| {
            bytemuck::cast::<[f32; 6], [u8; 24]>([v[3], v[4], v[5], s[0], s[1], s[2]])
        }));
    } else {
        vertices.write_iter(
            draw.vertices
                .iter()
                .map(|v| bytemuck::cast::<[f32; 6], [u8; 24]>([v[3], v[4], v[5], 0.0, 0.0, 0.0])),
        );
    }
}

/// The whole expanded vertex list of a draw, for tests of the byte layout.
#[cfg(test)]
fn expand_vertices(draw: &TexturedDraw<'_>) -> Result<Vec<[f32; 14]>, String> {
    validate_expansion(draw)?;
    Ok(draw
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| expand_vertex(draw, i, v))
        .collect())
}

#[cfg(all(test, feature = "capture"))]
mod texture_override_tests {
    use super::*;
    use crate::texture_override::{OverrideIndex, key, test_support::TempDirectory};

    pub(super) fn capture(renderer: &Renderer, scene: &PreparedScene) -> Vec<u8> {
        let size = wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        };
        let texture = |format, usage| {
            renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = texture(
            COLOR_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let depth = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        renderer.draw_prepared(
            &color.create_view(&Default::default()),
            &depth.create_view(&Default::default()),
            scene,
        );
        let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256 * 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: Some(8),
                },
            },
            size,
        );
        renderer.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                sender.send(result).unwrap()
            });
        renderer
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        receiver.recv().unwrap().unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        (0..8)
            .flat_map(|row| bytes[row * 256..row * 256 + 8 * 4].iter().copied())
            .collect()
    }

    #[test]
    fn texture_overrides_change_capture_and_original_is_identical() {
        let directory = TempDirectory::new();
        let original = [255, 0, 0, 255].repeat(4);
        let key = key(2, 2, &original);
        directory.png(
            &key,
            4,
            4,
            png::ColorType::Rgba,
            &[0, 255, 0, 255].repeat(16),
        );
        let file = directory.0.join(format!("{key}.png"));
        let png_before = std::fs::read(&file).unwrap();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let mut renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let vertices = [
            [-1., -1., 0.5, 1., 1., 1., 0., 0.],
            [3., -1., 0.5, 1., 1., 1., 2., 0.],
            [-1., 3., 0.5, 1., 1., 1., 0., 2.],
        ];
        let draw = TexturedDraw {
            view_projection: None,
            vertices: &vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode: SurfaceMode::Diagnostic,
            width: 2,
            height: 2,
            rgba: &original,
            mipmaps: true,
            secondary: None,
        };
        let scene = renderer.prepare(&[draw], identity, None).unwrap();
        // Diagnostic shading tints the texel, so check the dominant channel
        // and that the whole target is one colour rather than exact values.
        let uniform = |pixels: &[u8]| -> [u8; 4] {
            let first: [u8; 4] = pixels[..4].try_into().unwrap();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| *pixel == first)
            );
            first
        };
        let baseline = capture(&renderer, &scene);
        let red = uniform(&baseline);
        assert!(red[0] > red[1] && red[0] > red[2], "{red:?}");
        renderer.set_texture_overrides(OverrideIndex::for_setting(true, &directory.0));
        let enhanced = renderer.prepare(&[draw], identity, None).unwrap();
        assert_eq!(
            (
                enhanced.draws[0].texture().width(),
                enhanced.draws[0].texture().height()
            ),
            (4, 4)
        );
        assert_eq!(enhanced.draws[0].texture().mip_level_count(), 3);
        let green = uniform(&capture(&renderer, &enhanced));
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
        assert_eq!(
            renderer.texture_cache.borrow().entries[0].rgba.as_ref(),
            original
        );
        renderer.set_texture_overrides(OverrideIndex::for_setting(false, &directory.0));
        let restored = renderer.prepare(&[draw], identity, None).unwrap();
        assert_eq!(capture(&renderer, &restored), baseline);
        assert_eq!(
            (
                restored.draws[0].texture().width(),
                restored.draws[0].texture().height()
            ),
            (2, 2)
        );
        assert_eq!(png_before, std::fs::read(file).unwrap());
        assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 1);

        // The tool keys the original decoded image, even with UI MMPX on.
        // Overrides take precedence, without a second 2x magnification.
        renderer.set_texture_overrides(Some(OverrideIndex::new(&directory.0)));
        renderer.set_ui_mmpx(true);
        let filtered = renderer
            .prepare(
                &[TexturedDraw {
                    mode: SurfaceMode::Overlay,
                    ..draw
                }],
                identity,
                None,
            )
            .unwrap();
        let green = uniform(&capture(&renderer, &filtered));
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
        assert_eq!(
            (
                filtered.draws[0].texture().width(),
                filtered.draws[0].texture().height()
            ),
            (4, 4)
        );
        renderer.set_ui_mmpx(false);

        // 3x also reaches the uncached GPU path and regenerates non-power-of-two mips.
        directory.png(
            &key,
            6,
            6,
            png::ColorType::Rgba,
            &[0, 0, 255, 255].repeat(36),
        );
        renderer.set_texture_overrides(Some(OverrideIndex::new(&directory.0)));
        let (texture, _) = renderer
            .upload_texture_uncached(2, 2, &original, true, false)
            .unwrap();
        assert_eq!(
            (texture.width(), texture.height(), texture.mip_level_count()),
            (6, 6, 3)
        );

        // Procedural window publications also replace only their GPU image,
        // and return to native dimensions when the next pixels have no override.
        let windows: Arc<[u8]> = vec![255; 64 * 64 * 4].into();
        directory.png(
            &crate::texture_override::key(64, 64, &windows),
            128,
            128,
            png::ColorType::Rgba,
            &vec![73; 128 * 128 * 4],
        );
        renderer.set_texture_overrides(Some(OverrideIndex::new(&directory.0)));
        renderer.publish_window_texture(windows.clone()).unwrap();
        let enhanced_windows = renderer.window_texture.borrow();
        let image = enhanced_windows.as_ref().unwrap();
        assert_eq!((image.texture.width(), image.texture.height()), (128, 128));
        assert_eq!(image.pixels, windows);
        drop(enhanced_windows);
        renderer
            .publish_window_texture(vec![0; 64 * 64 * 4].into())
            .unwrap();
        let native_windows = renderer.window_texture.borrow();
        let image = native_windows.as_ref().unwrap();
        assert_eq!((image.texture.width(), image.texture.height()), (64, 64));
    }

    #[test]
    fn live_sample_count_switch_rebuilds_pipelines_and_reuses_prepared_scenes() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let mut renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let vertices = [
            [-1., -1., 0.5, 1., 1., 1., 0., 0.],
            [3., -1., 0.5, 1., 1., 1., 2., 0.],
            [-1., 3., 0.5, 1., 1., 1., 0., 2.],
        ];
        let red = [255, 0, 0, 255].repeat(4);
        let draw = TexturedDraw {
            view_projection: None,
            vertices: &vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode: SurfaceMode::Diagnostic,
            width: 2,
            height: 2,
            rgba: &red,
            mipmaps: true,
            secondary: None,
        };
        let scene = renderer.prepare(&[draw], identity, None).unwrap();
        let before = capture(&renderer, &scene);
        let gen0 = renderer.settings_generation();

        renderer.set_sample_count(4);
        assert_eq!(renderer.sample_count(), 4);
        assert!(renderer.settings_generation() > gen0);

        renderer.set_sample_count(1);
        assert_eq!(renderer.sample_count(), 1);
        // Existing PreparedScene bind groups remain compatible across live MSAA switches.
        assert_eq!(capture(&renderer, &scene), before);
    }
}

#[cfg(all(test, feature = "capture"))]
mod depth_tests {
    use super::*;

    #[test]
    #[ignore = "requires GPU"]
    fn window_texture_publication_reuses_image_and_facade_binding() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let lit: Arc<[u8]> = vec![255; 64 * 64 * 4].into();
        renderer.publish_window_texture(lit.clone()).unwrap();
        let texture = renderer
            .window_texture
            .borrow()
            .as_ref()
            .unwrap()
            .texture
            .clone();
        assert_eq!(texture.mip_level_count(), 7);
        let vertices = [[0., 0., 0., 1., 1., 1., 0., 0.]; 3];
        let uv = [[0., 0.]; 3];
        let draw = |pixels| TexturedDraw {
            view_projection: None,
            vertices: &vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode: SurfaceMode::FacadeBlend,
            width: 1,
            height: 1,
            rgba: &[255; 4],
            mipmaps: false,
            secondary: Some(SecondaryTexture {
                uv: &uv,
                diffuse_alpha: 255,
                width: 64,
                height: 64,
                rgba: pixels,
                mipmaps: true,
            }),
        };
        let camera = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let mut scene = renderer.prepare(&[draw(&lit)], camera, None).unwrap();
        assert_eq!(scene.draws[0].secondary_texture(), Some(&texture));
        let vertices = scene.draws[0].vertices.clone();
        let unlit: Arc<[u8]> = vec![0; 64 * 64 * 4].into();
        renderer.publish_window_texture(unlit.clone()).unwrap();
        renderer
            .update_dynamic_vertices(&mut scene, 0, &draw(&unlit))
            .unwrap();
        assert_eq!(scene.draws[0].secondary_texture(), Some(&texture));
        assert_eq!(scene.draws[0].vertices, vertices);
        assert_eq!(
            renderer.window_texture.borrow().as_ref().unwrap().pixels,
            unlit
        );
        // A detached scene prepared later also selects the mutable image.
        let replacement = renderer.prepare(&[draw(&unlit)], camera, None).unwrap();
        assert_eq!(replacement.draws[0].secondary_texture(), Some(&texture));
        renderer.queue.submit([]);
        renderer
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }

    #[test]
    fn halos_ignore_fog_while_scenery_and_depth_remain_enabled() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let triangle = |z: f32, [r, g, b]: [f32; 3]| {
            [
                [-1., -1., z, r, g, b, 0., 0.],
                [3., -1., z, r, g, b, 0., 0.],
                [-1., 3., z, r, g, b, 0., 0.],
            ]
        };
        let red = triangle(0.5, [1., 0., 0.]);
        let green_near = triangle(0.2, [0., 1., 0.]);
        let green_equal = triangle(0.5, [0., 1., 0.]);
        let green_far = triangle(0.8, [0., 1., 0.]);
        let halo = TexturedDraw {
            view_projection: None,
            vertices: &red,
            specular: None,
            diffuse_alpha: Some(&[128; 3]),
            light_keys: None,
            mode: SurfaceMode::LightHalos,
            width: 1,
            height: 1,
            rgba: &[255; 4],
            mipmaps: false,
            secondary: None,
        };
        let scenery = TexturedDraw {
            vertices: &green_far,
            diffuse_alpha: None,
            mode: SurfaceMode::StaticOpaque,
            ..halo
        };
        let blocker = TexturedDraw {
            vertices: &green_near,
            ..scenery
        };
        let coplanar = TexturedDraw {
            vertices: &green_equal,
            ..scenery
        };
        // Identity projection gives eye depth 1: halfway through this fog.
        let fog = Some(EyeFog {
            color: 0xff0000ff,
            start: 0.,
            end: 2.,
        });
        let pixels = |draws: &[TexturedDraw<'_>], fog| {
            texture_override_tests::capture(
                &renderer,
                &renderer.prepare(draws, identity, fog).unwrap(),
            )
        };
        let unfogged = pixels(&[halo], None);
        assert_eq!(pixels(&[halo], fog), unfogged);
        let center = (4 * 8 + 4) * 4;
        assert!(unfogged[center] > 100, "the halo must actually draw");
        let opaque_halo = TexturedDraw {
            diffuse_alpha: Some(&[255; 3]),
            ..halo
        };
        assert!(pixels(&[opaque_halo], fog)[center] > unfogged[center]);
        assert_ne!(pixels(&[scenery], fog), pixels(&[scenery], None));
        assert_eq!(pixels(&[blocker, halo], fog), pixels(&[blocker], fog));
        assert_ne!(pixels(&[coplanar, halo], fog), pixels(&[coplanar], fog));
        // A later opaque surface behind a halo still draws: halos do not write depth.
        assert_eq!(pixels(&[halo, scenery], fog), pixels(&[scenery], fog));
    }

    #[test]
    #[ignore = "requires GPU"]
    fn tree_cutout_replacement_depth_culling_and_fog_bypass() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        // Draw full-screen triangles in the supplied order, then read a pixel.
        let pixel = |layers: &[(f32, [f32; 3], u8, u8, bool)], fog| {
            let vertices: Vec<_> = layers
                .iter()
                .map(|&(z, rgb, _, _, reverse)| {
                    let mut v = [
                        [-1., -1., z, rgb[0], rgb[1], rgb[2], 0., 0.],
                        [3., -1., z, rgb[0], rgb[1], rgb[2], 0., 0.],
                        [-1., 3., z, rgb[0], rgb[1], rgb[2], 0., 0.],
                    ];
                    if reverse {
                        v.swap(1, 2);
                    }
                    v
                })
                .collect();
            let textures: Vec<_> = layers.iter().map(|l| [255, 255, 255, l.2]).collect();
            let alpha: Vec<_> = layers.iter().map(|l| [l.3; 3]).collect();
            let draws: Vec<_> = vertices
                .iter()
                .enumerate()
                .map(|(i, v)| TexturedDraw {
                    view_projection: None,
                    vertices: v,
                    specular: None,
                    diffuse_alpha: Some(&alpha[i]),
                    light_keys: None,
                    mode: SurfaceMode::TreeFoliage,
                    width: 1,
                    height: 1,
                    rgba: &textures[i],
                    mipmaps: false,
                    secondary: None,
                })
                .collect();
            let prepared = renderer.prepare(&draws, identity, fog).unwrap();
            let size = wgpu::Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            };
            let texture = |format, usage| {
                renderer.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
            let color = texture(
                COLOR_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            );
            let depth = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
            renderer.draw_prepared(
                &color.create_view(&Default::default()),
                &depth.create_view(&Default::default()),
                &prepared,
            );
            let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 256 * 8,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = renderer.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &color,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: Some(8),
                    },
                },
                size,
            );
            renderer.queue.submit([encoder.finish()]);
            let (sender, receiver) = std::sync::mpsc::channel();
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    sender.send(result).unwrap()
                });
            renderer
                .device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            receiver.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range().unwrap();
            let at = 4 * 256 + 4 * 4;
            [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
        };
        let red = (0.8, [1., 0., 0.], 255, 255, false);
        let green = (0.2, [0., 1., 0.], 65, 255, false);
        let blue = (0.5, [0., 0., 1.], 255, 255, false);
        assert_eq!(
            pixel(&[red, (green.0, green.1, 64, 255, false)], None),
            [255, 0, 0, 255]
        );
        assert_eq!(pixel(&[red, green], None), [0, 255, 0, 65]);
        assert_eq!(pixel(&[red, green, blue], None), [0, 255, 0, 65]);
        assert_eq!(
            pixel(&[red, (green.0, green.1, 64, 255, false), blue], None),
            [0, 0, 255, 255]
        );
        assert_eq!(
            pixel(&[red, green, (0.2, blue.1, 255, 255, false)], None),
            [0, 0, 255, 255]
        );
        assert_eq!(
            pixel(&[red, (green.0, green.1, 65, 255, true)], None),
            [0, 255, 0, 65]
        );
        assert_eq!(
            pixel(&[red, (green.0, green.1, 128, 127, false)], None),
            [255, 0, 0, 255]
        );
        let fogged = pixel(
            &[green],
            Some(EyeFog {
                color: 0xff0000ff,
                start: 0.,
                end: 2.,
            }),
        );
        assert_eq!(fogged, [0, 255, 0, 65]);
    }

    #[test]
    #[ignore = "requires GPU"]
    fn batched_dynamic_vertex_validation_and_growth() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let triangle = [
            [-1., -1., 0.5, 1., 0., 0., 0., 0.],
            [1., -1., 0.5, 1., 0., 0., 1., 0.],
            [0., 1., 0.5, 1., 0., 0., 0.5, 1.],
        ];
        fn make(vertices: &[[f32; 8]]) -> TexturedDraw<'_> {
            TexturedDraw {
                view_projection: None,
                vertices,
                specular: None,
                diffuse_alpha: None,
                light_keys: None,
                mode: SurfaceMode::Diagnostic,
                width: 1,
                height: 1,
                rgba: &[255u8; 4],
                mipmaps: false,
                secondary: None,
            }
        }
        let draws = [make(triangle.as_slice()), make(triangle.as_slice())];
        let mut scene = renderer.prepare(&draws, identity, None).unwrap();
        let cameras = scene
            .draws
            .iter()
            .map(|draw| draw.camera.clone())
            .collect::<Vec<_>>();
        let larger = triangle.repeat(3);
        renderer
            .update_dynamic_vertices_batch(&mut scene, &[(0, make(&larger)), (1, make(&[]))])
            .unwrap();
        assert_eq!(scene.draws[0].count, 9);
        assert_eq!(scene.draws[1].count, 0);
        assert!(scene.draws[0].vertex_capacity >= 9 * STATIC_STRIDE);
        assert!(scene.draws[0].colour_capacity >= 9 * COLOUR_STRIDE);
        for (draw, camera) in scene.draws.iter().zip(&cameras) {
            assert_eq!(&draw.camera, camera);
            assert_eq!(draw.mode, SurfaceMode::Diagnostic);
        }
        let retained = scene.draws[0].vertices.clone();
        assert!(
            renderer
                .update_dynamic_vertices_batch(
                    &mut scene,
                    &[(0, make(triangle.as_slice())), (99, make(&[]))]
                )
                .is_err()
        );
        assert_eq!(scene.draws[0].count, 9);
        assert_eq!(scene.draws[0].vertices, retained);
        let mut invalid = make(triangle.as_slice());
        invalid.specular = Some(&[]);
        assert!(
            renderer
                .update_dynamic_vertices_batch(&mut scene, &[(0, make(&[])), (1, invalid)])
                .is_err()
        );
        assert_eq!(scene.draws[0].count, 9);
        assert_eq!(scene.draws[1].count, 0);
        let mut invalid_mode = make(&[]);
        invalid_mode.mode = SurfaceMode::StaticLit;
        assert!(
            renderer
                .update_dynamic_vertices_batch(&mut scene, &[(0, invalid_mode)])
                .is_err()
        );
        renderer
            .update_dynamic_vertices_batch(&mut scene, &[])
            .unwrap();
        assert_eq!(scene.draws[0].count, 9);
        // Match sequential writes when a caller repeats an index: the final
        // prefix and count win, while the already-grown allocation is retained.
        renderer
            .update_dynamic_vertices_batch(
                &mut scene,
                &[(0, make(&larger)), (0, make(triangle.as_slice()))],
            )
            .unwrap();
        assert_eq!(scene.draws[0].count, 3);
        assert_eq!(scene.draws[0].vertices, retained);
        // Force the upload-size fallback without a large GPU allocation.
        renderer
            .update_dynamic_vertices_batch_with_limit(
                &mut scene,
                &[(0, make(&larger)), (1, make(&[]))],
                0,
            )
            .unwrap();
        assert_eq!(scene.draws[0].count, 9);
        assert_eq!(scene.draws[1].count, 0);
        assert!(
            renderer
                .update_dynamic_vertices_batch_with_limit(
                    &mut scene,
                    &[(0, make(&[])), (99, make(&[]))],
                    0
                )
                .is_err()
        );
        assert_eq!(scene.draws[0].count, 9);
        renderer
            .update_dynamic_vertices_batch_with_limit(
                &mut scene,
                &[(0, make(triangle.as_slice()))],
                0,
            )
            .unwrap();
        assert_eq!(scene.draws[0].count, 3);
        assert_eq!(scene.draws[0].vertices, retained);
        renderer.queue.submit([]);
        renderer
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }

    #[test]
    fn ui_mmpx_only_filters_ui_and_caches_enlarged_images() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let mut renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let image = [12, 34, 56, 255].repeat(16);
        let draw = |mode| TexturedDraw {
            view_projection: None,
            vertices: &[],
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode,
            width: 4,
            height: 4,
            rgba: &image,
            mipmaps: false,
            secondary: None,
        };
        let original = renderer
            .upload_primary(&draw(SurfaceMode::Overlay))
            .unwrap()
            .0;
        assert_eq!((original.width(), original.height()), (4, 4));
        renderer.set_ui_mmpx(true);
        let enhanced = renderer
            .upload_primary(&draw(SurfaceMode::Overlay))
            .unwrap()
            .0;
        assert_eq!((enhanced.width(), enhanced.height()), (8, 8));
        assert_ne!(original, enhanced);
        for mode in [SurfaceMode::Overlay, SurfaceMode::UiDepth] {
            assert_eq!(renderer.upload_primary(&draw(mode)).unwrap().0, enhanced);
        }
        for mode in [
            SurfaceMode::StaticLit,
            SurfaceMode::TreeFoliage,
            SurfaceMode::WaterBase,
            SurfaceMode::LandlordMedallion,
            SurfaceMode::ResultFireworks,
            SurfaceMode::Diagnostic,
        ] {
            assert_eq!(renderer.upload_primary(&draw(mode)).unwrap().0, original);
        }
        assert_eq!(renderer.texture_cache.borrow().entries.len(), 2);
    }

    #[test]
    fn content_hash_follows_every_byte_and_the_length() {
        let image: Vec<u8> = (0..1000u32).map(|i| (i * 7 + i / 13) as u8).collect();
        assert_eq!(content_hash(&image), content_hash(&image.clone()));
        let base = content_hash(&image);
        // Any single changed byte (blocks and the short tail alike) changes the key.
        for position in (0..image.len()).step_by(3).chain([997, 998, 999]) {
            let mut changed = image.clone();
            changed[position] ^= 1;
            assert_ne!(content_hash(&changed), base, "byte {position}");
        }
        // Zero padding of the tail is not the same image as a shorter one.
        for length in 0..40 {
            assert_ne!(
                content_hash(&image[..length]),
                content_hash(&[&image[..length], &[0]].concat()),
                "length {length}"
            );
        }
    }

    #[test]
    fn texture_cache_keeps_a_developed_city_s_working_set_between_refreshes() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        // 520 distinct mipmapped 128 x 128 images count as about 72 MB: more
        // than the old 64 MB budget, about what a developed city prepares.
        let images: Vec<Vec<u8>> = (0..520u32)
            .map(|i| {
                let mut image = vec![0; 128 * 128 * 4];
                for (n, byte) in image.iter_mut().enumerate() {
                    *byte = (n as u32).wrapping_mul(31).wrapping_add(i * 7) as u8;
                }
                // Distinct images: the pattern above repeats every 256 values of `i`.
                image[..4].copy_from_slice(&i.to_le_bytes());
                image
            })
            .collect();
        let first: Vec<_> = images
            .iter()
            .map(|image| renderer.upload_texture(128, 128, image, true).unwrap().0)
            .collect();
        let counted = renderer.texture_cache.borrow().resident_bytes;
        assert!(counted > 64 * 1024 * 1024, "counted {counted}");
        // Another refresh prepares the same images from fresh copies: all hit.
        for (image, before) in images.iter().zip(&first) {
            let copy = image.clone();
            let (again, _) = renderer.upload_texture(128, 128, &copy, true).unwrap();
            assert!(again == *before, "image was uploaded again");
        }
        assert_eq!(renderer.texture_cache.borrow().entries.len(), 520);
    }

    #[test]
    fn texture_cache_reuses_exact_images_and_separates_layouts() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let mut image = vec![255; 4 * 4 * 4];
        renderer.upload_texture(4, 4, &image, false).unwrap();
        renderer
            .upload_texture(4, 4, &image.clone(), false)
            .unwrap();
        renderer.upload_texture(4, 4, &image, false).unwrap();
        assert_eq!(renderer.texture_cache.borrow().entries.len(), 1);
        image[0] = 0;
        renderer.upload_texture(4, 4, &image, false).unwrap();
        renderer.upload_texture(4, 4, &image, true).unwrap();
        renderer.upload_texture(8, 2, &image, false).unwrap();
        let cache = renderer.texture_cache.borrow();
        assert_eq!(cache.entries.len(), 4);
        assert_eq!(cache.entries[0].rgba[0], 255);
        assert_eq!(cache.entries[2].texture.mip_level_count(), 3);
        assert_eq!(cache.entries[3].texture.width(), 8);
        assert!(cache.resident_bytes <= TEXTURE_CACHE_BYTES);
        drop(cache);
        assert!(renderer.upload_texture(3, 4, &image, false).is_err());
        assert_eq!(renderer.texture_cache.borrow().entries.len(), 4);
    }

    #[test]
    #[ignore = "requires supplied original city assets and offscreen GPU; release performance measurement"]
    fn original_city_texture_upload_performance() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let save = read("OPENMT2001_SAVE_ONE");
        let assemble = |phase, cached_entry| {
            let request = crate::render_scene::Request {
                build_file: &build,
                source: crate::render_scene::Source::Save(&save),
                original: Some(crate::render_scene::OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(phase),
                camera: None,
                width: 1280,
                height: 960,
                animated: true,
            };
            if cached_entry {
                crate::render_scene::assemble_with_style_cached(request, None).unwrap()
            } else {
                crate::render_scene::assemble(request).unwrap()
            }
        };
        let scene = assemble(9, true);
        for phase in [10, 21] {
            let started = std::time::Instant::now();
            let plain = assemble(phase, false);
            let uncached = started.elapsed();
            let started = std::time::Instant::now();
            let cached = assemble(phase, true);
            let elapsed = started.elapsed();
            assert_eq!(plain.draws.len(), cached.draws.len());
            for (a, b) in plain.draws.iter().zip(&cached.draws) {
                assert_eq!(a.mode, b.mode);
                assert_eq!(a.vertices, b.vertices);
                assert_eq!(a.specular, b.specular);
                assert_eq!(a.diffuse_alpha, b.diffuse_alpha);
                assert_eq!(a.rgba, b.rgba);
                assert_eq!(
                    (a.width, a.height, a.mipmaps),
                    (b.width, b.height, b.mipmaps)
                );
                if let (Some(a), Some(b)) = (&a.secondary, &b.secondary) {
                    assert_eq!(a.uv, b.uv);
                    assert_eq!(a.rgba, b.rgba);
                } else {
                    assert_eq!(a.secondary.is_some(), b.secondary.is_some());
                }
            }
            eprintln!(
                "Original city hour {phase} assembly: uncached {uncached:?}, cached entry {elapsed:?}; all draw vertices/colors/specular/textures equal"
            );
        }
        let started = std::time::Instant::now();
        for _ in 0..10 {
            std::hint::black_box(scene.clone());
        }
        eprintln!(
            "Original city full scene clone: {:?} per clone (10 repetitions)",
            started.elapsed() / 10
        );
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let draws = scene
            .draws
            .iter()
            .map(crate::render_scene::OwnedDraw::borrowed)
            .collect::<Vec<_>>();
        let started = std::time::Instant::now();
        // Preserve original per-draw uploads for the baseline. Camera/vertex
        // buffers and bind groups take the identical path in both measurements.
        renderer.bypass_texture_cache.set(true);
        for _ in 0..3 {
            renderer.prepare(&draws, scene.camera, scene.fog).unwrap();
        }
        let uncached = started.elapsed();
        renderer.bypass_texture_cache.set(false);
        renderer.prepare(&draws, scene.camera, scene.fog).unwrap();
        let started = std::time::Instant::now();
        for _ in 0..3 {
            renderer.prepare(&draws, scene.camera, scene.fog).unwrap();
        }
        let cached = started.elapsed();
        eprintln!(
            "Original city prepare: {} draws, 3 repetitions: cold per-draw {uncached:?}, resident {cached:?}, {} retained texture pages / {} bytes",
            draws.len(),
            renderer.texture_cache.borrow().entries.len(),
            renderer.texture_cache.borrow().resident_bytes
        );
    }

    #[test]
    fn world_overlay_retains_scene_occlusion() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let white = [255, 255, 255, 255];
        let triangle = |z: f32, color: [f32; 3]| {
            [
                [-1., -1., z, color[0], color[1], color[2], 0., 0.],
                [3., -1., z, color[0], color[1], color[2], 0., 0.],
                [-1., 3., z, color[0], color[1], color[2], 0., 0.],
            ]
        };
        let red = triangle(0.2, [1., 0., 0.]);
        let blue_far = triangle(0.8, [0., 0., 1.]);
        let blue_near = triangle(0.1, [0., 0., 1.]);
        let prepared = |vertices: &[[f32; 8]]| {
            renderer
                .prepare(
                    &[TexturedDraw {
                        view_projection: None,
                        vertices,
                        specular: None,
                        diffuse_alpha: None,
                        light_keys: None,
                        mode: SurfaceMode::Diagnostic,
                        width: 1,
                        height: 1,
                        rgba: &white,
                        mipmaps: false,
                        secondary: None,
                    }],
                    identity,
                    None,
                )
                .unwrap()
        };
        let base = prepared(&red);
        let far = prepared(&blue_far);
        let near = prepared(&blue_near);
        let pixel = |overlay: &PreparedScene, preserve: bool| {
            let size = wgpu::Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            };
            let texture = |format, usage| {
                renderer.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
            let color = texture(
                COLOR_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            );
            let depth = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
            let color_view = color.create_view(&Default::default());
            let depth_view = depth.create_view(&Default::default());
            renderer.draw_prepared(&color_view, &depth_view, &base);
            if preserve {
                renderer.draw_world_overlay(&color_view, &depth_view, overlay);
            } else {
                renderer.draw_overlay(&color_view, &depth_view, overlay);
            }
            let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 256 * 8,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = renderer.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &color,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: Some(8),
                    },
                },
                size,
            );
            renderer.queue.submit([encoder.finish()]);
            let (sender, receiver) = std::sync::mpsc::channel();
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    sender.send(result).unwrap()
                });
            renderer
                .device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            receiver.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range().unwrap();
            let at = 4 * 256 + 4 * 4;
            [bytes[at], bytes[at + 1], bytes[at + 2]]
        };
        let hidden = pixel(&far, true);
        assert!(
            hidden[0] > hidden[2],
            "far world label covered red ground: {hidden:?}"
        );
        let visible = pixel(&near, true);
        assert!(
            visible[2] > visible[0],
            "near world label visible: {visible:?}"
        );
        let ui = pixel(&far, false);
        assert!(
            ui[2] > ui[0],
            "ordinary UI overlay still clears depth: {ui:?}"
        );
    }
}

#[cfg(all(test, feature = "capture"))]
mod retained_facade_upload_regressions {
    use super::*;

    #[test]
    #[ignore = "requires supplied original BuildingTextures and a GPU adapter"]
    fn native_facade_selector_images_reach_each_retained_gpu_update_path() {
        let directory = std::fs::read(crate::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(crate::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let entry = index
            .find("gamedata2/BuildingTextures/textures.gtd")
            .unwrap();
        let set = crate::texture::TextureSet::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        // Original4b7dd4 and4b7e17 choose handles26 and0. Their input
        // representations are pinned separately by the cached-row-zero test.
        let day = &set.textures[0];
        let night = &set.textures[26];
        // #712: both facade selectors retain archived texels.
        let night_pixels = night.texels;
        let vertices = [[0., 0., 0., 0.4, 0.5, 0.6, 0., 0.]; 3];
        let specular = [[0.1, 0.2, 0.3]; 3];
        let uv = [[0., 0.]; 3];
        let identity = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let draw_for = |daytime| TexturedDraw {
            view_projection: None,
            vertices: &vertices,
            specular: Some(&specular),
            diffuse_alpha: None,
            light_keys: None,
            mode: SurfaceMode::FacadeBlend,
            width: 1,
            height: 1,
            rgba: &[255; 4],
            mipmaps: false,
            secondary: Some(SecondaryTexture {
                uv: &uv,
                diffuse_alpha: 127,
                width: if daytime { day.width } else { night.width },
                height: if daytime { day.height } else { night.height },
                rgba: if daytime { day.texels } else { night_pixels },
                mipmaps: true,
            }),
        };
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        for path in 0..4 {
            let mut scene = renderer
                .prepare(&[draw_for(false)], identity, None)
                .unwrap();
            let original_camera = scene.draws[0].camera.clone();
            let original_vertices = scene.draws[0].vertices.clone();
            let original_primary = scene.draws[0].texture().clone();
            for daytime in [true, false, true] {
                let draw = draw_for(daytime);
                match path {
                    0 => renderer
                        .update_dynamic_vertices(&mut scene, 0, &draw)
                        .unwrap(),
                    1 => renderer
                        .update_dynamic_surface(&mut scene, 0, &draw, identity, None)
                        .unwrap(),
                    2 => renderer
                        .update_dynamic_vertices_batch(&mut scene, &[(0, draw)])
                        .unwrap(),
                    _ => renderer
                        .update_dynamic_vertices_batch_with_limit(&mut scene, &[(0, draw)], 0)
                        .unwrap(),
                }
                let image = draw.secondary.as_ref().unwrap();
                let expected = renderer
                    .upload_texture(image.width, image.height, image.rgba, true)
                    .unwrap();
                assert_eq!(scene.draws[0].secondary_texture(), Some(&expected.0));
                assert_eq!(scene.draws[0].camera, original_camera);
                assert_eq!(scene.draws[0].vertices, original_vertices);
                assert_eq!(*scene.draws[0].texture(), original_primary);
                assert_eq!(scene.draws[0].mode, SurfaceMode::FacadeBlend);
            }
        }
    }
}
