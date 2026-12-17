use crate::frame_profile::{Phase, Profile};
use crate::render_settings::{FpsCap, FrameLayout, PresentFilter, RenderSettings};
use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use wgpu::util::DeviceExt;
use winit::window::Window;

/// Choose a supported `wgpu::PresentMode` for the requested `FpsCap`.
/// `Vsync` retains `Fifo` (guaranteed supported by wgpu). Software-paced caps
/// (`Cap60`, `Cap120`) prefer tear-free `Mailbox` or `Immediate` so monotonic
/// frame-interval pacing controls cadence; `Unlimited` prefers `Immediate` /
/// `AutoNoVsync` / `Mailbox` with graceful `Fifo` fallback.
pub(crate) fn select_present_mode(
    fps_cap: FpsCap,
    supported: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    use wgpu::PresentMode;
    match fps_cap {
        FpsCap::Vsync => {
            if supported.contains(&PresentMode::Fifo) {
                PresentMode::Fifo
            } else if supported.contains(&PresentMode::AutoVsync) {
                PresentMode::AutoVsync
            } else {
                supported.first().copied().unwrap_or(PresentMode::Fifo)
            }
        }
        FpsCap::Cap60 | FpsCap::Cap120 => {
            for preferred in [
                PresentMode::Mailbox,
                PresentMode::Immediate,
                PresentMode::AutoNoVsync,
                PresentMode::Fifo,
            ] {
                if supported.contains(&preferred) {
                    return preferred;
                }
            }
            PresentMode::Fifo
        }
        FpsCap::Unlimited => {
            for preferred in [
                PresentMode::Immediate,
                PresentMode::AutoNoVsync,
                PresentMode::Mailbox,
                PresentMode::Fifo,
            ] {
                if supported.contains(&preferred) {
                    return preferred;
                }
            }
            PresentMode::Fifo
        }
    }
}

/// Keep the requested opt-in count only when color, depth and resolve support it.
/// Unsupported or invalid requests retain the Original single-sample path.
pub(crate) fn clamp_sample_count(
    requested: u8,
    color: wgpu::TextureFormatFeatureFlags,
    depth: wgpu::TextureFormatFeatureFlags,
) -> u32 {
    let count = u32::from(requested);
    if matches!(requested, 2 | 4 | 8)
        && color.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
        && color.sample_count_supported(count)
        && depth.sample_count_supported(count)
    {
        count
    } else {
        1
    }
}

/// One surface acquisition result, with the frame type left open so the
/// decision below can be exercised without a GPU.
pub(crate) enum Acquired<T> {
    Success(T),
    Suboptimal(T),
    Timeout,
    Occluded,
    Outdated,
    Lost,
    Validation,
}
impl From<wgpu::CurrentSurfaceTexture> for Acquired<wgpu::SurfaceTexture> {
    fn from(result: wgpu::CurrentSurfaceTexture) -> Self {
        use wgpu::CurrentSurfaceTexture as Result;
        match result {
            Result::Success(frame) => Self::Success(frame),
            Result::Suboptimal(frame) => Self::Suboptimal(frame),
            Result::Timeout => Self::Timeout,
            Result::Occluded => Self::Occluded,
            Result::Outdated => Self::Outdated,
            Result::Lost => Self::Lost,
            Result::Validation => Self::Validation,
        }
    }
}

/// What the presenter does with an acquisition result.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AcquireAction<T> {
    /// Draw into the frame and present it.
    Present(T),
    /// Draw nothing this time; the next redraw tries again. `occluded` marks a
    /// window nobody can see, which must not be redrawn as fast as possible.
    SkipFrame { occluded: bool },
    /// The surface no longer matches the window: configure it for the window's
    /// current size, then try again on the next redraw.
    Reconfigure,
    /// The surface itself is gone: create a new one from the window.
    RecreateSurface,
    /// Nothing the presenter can repair.
    Fatal(&'static str),
}

/// Maps an acquisition result to the presenter's response. A frame that is
/// merely `Suboptimal` is still drawn, as before.
pub(crate) fn acquire_action<T>(acquired: Acquired<T>) -> AcquireAction<T> {
    match acquired {
        Acquired::Success(frame) | Acquired::Suboptimal(frame) => AcquireAction::Present(frame),
        Acquired::Timeout => AcquireAction::SkipFrame { occluded: false },
        Acquired::Occluded => AcquireAction::SkipFrame { occluded: true },
        Acquired::Outdated => AcquireAction::Reconfigure,
        Acquired::Lost => AcquireAction::RecreateSurface,
        Acquired::Validation => AcquireAction::Fatal("the graphics driver rejected the surface"),
    }
}

/// The window size to configure the surface for: the window's current size,
/// or `None` while the window has no area (minimized), when configuring would
/// be invalid and the next resize does it.
pub(crate) fn surface_size(window: [u32; 2]) -> Option<[u32; 2]> {
    (window[0] != 0 && window[1] != 0).then_some(window)
}

/// Initial surface dimensions clamped to `[1, limit]`, plus whether the
/// window exceeded the graphics device's texture limit and had to be clamped.
pub(crate) fn initial_surface_size(window: [u32; 2], limit: u32) -> ([u32; 2], bool) {
    let limit = limit.max(1);
    let clamped = [window[0].clamp(1, limit), window[1].clamp(1, limit)];
    (clamped, window[0] > limit || window[1] > limit)
}

/// Set by the device-lost callback, which wgpu may call from any thread.
#[derive(Default)]
pub(crate) struct DeviceLoss(Mutex<Option<String>>);
impl DeviceLoss {
    pub(crate) fn record(&self, reason: String) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(reason);
    }
    pub(crate) fn reason(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The player-facing message when the graphics device is gone. Every GPU
/// resource of the running game lives on that device and cannot be moved to a
/// new one, so the game has to close.
pub(crate) fn device_lost_message(reason: &str) -> String {
    format!(
        "The graphics device stopped working ({reason}), so OpenMT2001 has to close. \
         The game is autosaved regularly; the most recent autosave, if one was made, is \
         autosave.sav in your profile's saves folder. Restart your computer or update your \
         graphics driver if this keeps happening."
    )
}

#[derive(Default)]
struct CompletionProfile {
    submitted: AtomicU64,
    completed: AtomicU64,
    elapsed_us: AtomicU64,
    slowest_us: AtomicU64,
}
#[derive(Default)]
struct PresentProfile {
    presented: u32,
    skipped: u32,
    acquire: Duration,
    slowest_acquire: Duration,
    last_present: Option<Instant>,
    longest_gap: Duration,
    completion: Arc<CompletionProfile>,
    menu_updates: u32,
    menu_prepare: Duration,
    menu_submit: Duration,
}

pub struct Presenter {
    pub window: Arc<Window>,
    pub cursor_pointer: std::cell::Cell<Option<[f64; 2]>>,
    /// Kept so a lost surface can be created again from the window.
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    surface: RefCell<wgpu::Surface<'static>>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    sample_count: u32,
    config: RefCell<wgpu::SurfaceConfiguration>,
    device_loss: Arc<DeviceLoss>,
    /// The last present was skipped because nothing can be seen.
    idle: Cell<bool>,
    /// The window size last refused for exceeding the device's texture limit.
    oversize: Cell<Option<[u32; 2]>>,
    blit: Blit,
    cached: Option<(wgpu::Texture, wgpu::BindGroup, usize)>,
    profile: Option<RefCell<PresentProfile>>,
    pub frame_profile: Option<Profile>,
}
impl Presenter {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_settings(window, &RenderSettings::original()).await
    }
    pub async fn with_settings(
        window: Arc<Window>,
        settings: &RenderSettings,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
            descriptor.backends = wgpu::Backends::DX12;
        }
        #[cfg(any(test, feature = "test-support"))]
        openmt2001::render::without_debug_utils_for_tests(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        // A window can be wider than wgpu's default 8192-pixel texture limit
        // (several monitors side by side); configuring a surface beyond the
        // device's limit is a validation error that stops the process. Ask for
        // what the adapter itself supports.
        let required_limits = wgpu::Limits {
            max_texture_dimension_2d: adapter.limits().max_texture_dimension_2d,
            ..wgpu::Limits::default()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("OpenMT2001 native"),
                required_limits,
                // Always query adapter-specific format features when supported
                // so the player can toggle 2x/4x/8x MSAA live without recreating
                // the device. Has no effect on 1x rendering.
                required_features: adapter.features()
                    & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
                ..Default::default()
            })
            .await?;
        let device_loss = Arc::new(DeviceLoss::default());
        {
            let loss = device_loss.clone();
            device.set_device_lost_callback(move |reason, message| {
                eprintln!("Graphics: device lost ({reason:?}): {message}");
                loss.record(format!("{reason:?}: {message}"));
            });
            // wgpu's own default stops the process on any error. Keep that,
            // except for the errors a lost device raises on every later call:
            // the presenter reports those as one clear exit instead.
            let loss = device_loss.clone();
            device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
                if loss.reason().is_some() {
                    eprintln!("Graphics: ignored after device loss: {error}");
                } else {
                    eprintln!("Graphics: wgpu error is fatal: {error}");
                    panic!("wgpu error: {error}\n");
                }
            }));
        }
        use openmt2001::render::{COLOR_FORMAT, DEPTH_FORMAT};
        let flags = |format: wgpu::TextureFormat| {
            let supported = adapter.get_texture_format_features(format).flags;
            if device
                .features()
                .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            {
                supported
            } else {
                supported & format.guaranteed_format_features(device.features()).flags
            }
        };
        let sample_count =
            clamp_sample_count(settings.msaa, flags(COLOR_FORMAT), flags(DEPTH_FORMAT));
        if sample_count != u32::from(settings.msaa) {
            eprintln!(
                "Graphics: MSAA {}x unsupported for color/depth resolve; using 1x",
                settings.msaa
            );
        }
        let size = window.inner_size();
        let limit = device.limits().max_texture_dimension_2d;
        let ([width, height], clamped) = initial_surface_size([size.width, size.height], limit);
        if clamped {
            eprintln!(
                "Graphics: initial window {}x{} exceeds the graphics device's limit of {limit} pixels; clamping surface to {width}x{height}",
                size.width, size.height
            );
        }
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("No surface configuration")?;
        // Original image values are already display encoded; avoid a second sRGB transfer.
        let capabilities = surface.get_capabilities(&adapter);
        config.format = capabilities
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(config.format);
        // Default Vsync uses Fifo explicitly so redraws stay display-paced.
        // Opt-in Cap60 / Cap120 / Unlimited select an unblocked mode when supported.
        config.present_mode = select_present_mode(settings.fps_cap, &capabilities.present_modes);
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);
        let mut blit = Blit::with_filter(&device, config.format, settings.present_filter);
        blit.frame_layout = settings.frame_layout;
        eprintln!(
            "Graphics: {} ({:?}); presentation {:?}, requested frame latency {}",
            adapter.get_info().name,
            adapter.get_info().backend,
            config.present_mode,
            config.desired_maximum_frame_latency,
        );
        Ok(Self {
            window,
            cursor_pointer: std::cell::Cell::new(None),
            instance,
            adapter,
            surface: RefCell::new(surface),
            device,
            queue,
            sample_count,
            config: RefCell::new(config),
            device_loss,
            idle: Cell::new(false),
            oversize: Cell::new(clamped.then_some([size.width, size.height])),
            blit,
            cached: None,
            frame_profile: Profile::from_env(),
            profile: std::env::var_os("OPENMT2001_PROFILE_PACE")
                .map(|_| RefCell::new(PresentProfile::default())),
        })
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    /// Update the active MSAA sample count live, clamping to what the adapter
    /// supports for both color and depth resolve. Returns the effective count.
    pub fn set_msaa(&mut self, requested: u8) -> u32 {
        use openmt2001::render::{COLOR_FORMAT, DEPTH_FORMAT};
        let flags = |format: wgpu::TextureFormat| {
            let supported = self.adapter.get_texture_format_features(format).flags;
            if self
                .device
                .features()
                .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            {
                supported
            } else {
                supported
                    & format
                        .guaranteed_format_features(self.device.features())
                        .flags
            }
        };
        let sample_count = clamp_sample_count(requested, flags(COLOR_FORMAT), flags(DEPTH_FORMAT));
        if sample_count != u32::from(requested) {
            eprintln!("Graphics: MSAA {requested}x unsupported for color/depth resolve; using 1x");
        }
        self.sample_count = sample_count;
        sample_count
    }

    /// Update the presentation scaling filter live without restarting.
    pub fn set_present_filter(&mut self, filter: PresentFilter) {
        if self.blit.filter == filter {
            return;
        }
        let layout = self.blit.frame_layout;
        let format = self.config.borrow().format;
        let mut blit = Blit::with_filter(&self.device, format, filter);
        blit.frame_layout = layout;
        self.blit = blit;
        self.cached = None;
    }

    /// Update the presentation frame layout live without restarting.
    pub fn set_frame_layout(&mut self, layout: FrameLayout) {
        if self.blit.frame_layout == layout {
            return;
        }
        self.blit.frame_layout = layout;
        self.blit.sharp_binding.borrow_mut().take();
    }

    /// Reconfigure the surface present mode live when the player changes `fps_cap`.
    pub fn set_fps_cap(&self, fps_cap: FpsCap) {
        let capabilities = self.surface.borrow().get_capabilities(&self.adapter);
        let next_mode = select_present_mode(fps_cap, &capabilities.present_modes);
        let mut config = self.config.borrow_mut();
        if config.present_mode != next_mode {
            config.present_mode = next_mode;
            if config.width > 0 && config.height > 0 {
                self.surface.borrow().configure(&self.device, &config);
            }
            eprintln!(
                "Graphics: presentation mode updated to {:?} (fps_cap={fps_cap})",
                next_mode
            );
        }
    }

    /// Queue completion is distinct from physical display scanout. Keep this
    /// diagnostic beside CPU timing so skipped presents and backlog are visible.
    pub fn report_presentation(&self) {
        let Some(profile) = &self.profile else {
            return;
        };
        let mut p = profile.borrow_mut();
        let completed = p.completion.completed.swap(0, Ordering::Relaxed);
        let submitted = p.completion.submitted.load(Ordering::Relaxed);
        let elapsed = p.completion.elapsed_us.swap(0, Ordering::Relaxed);
        let slowest = p.completion.slowest_us.swap(0, Ordering::Relaxed);
        eprintln!(
            "PRESENT queued={} skipped={} acquire_mean={:.2}ms acquire_max={:.2}ms gap_max={:.2}ms GPU_completed={} GPU_callback_mean={:.2}ms GPU_callback_max={:.2}ms pending={}",
            p.presented,
            p.skipped,
            p.acquire.as_secs_f64() * 1000. / f64::from(p.presented + p.skipped).max(1.),
            p.slowest_acquire.as_secs_f64() * 1000.,
            p.longest_gap.as_secs_f64() * 1000.,
            completed,
            elapsed as f64 / completed.max(1) as f64 / 1000.,
            slowest as f64 / 1000.,
            submitted,
        );
        if p.menu_updates != 0 {
            eprintln!(
                "MENU CPU prepare_mean={:.2}ms submit_mean={:.2}ms",
                p.menu_prepare.as_secs_f64() * 1000. / f64::from(p.menu_updates),
                p.menu_submit.as_secs_f64() * 1000. / f64::from(p.menu_updates)
            );
        }
        p.presented = 0;
        p.skipped = 0;
        p.acquire = Duration::ZERO;
        p.slowest_acquire = Duration::ZERO;
        p.longest_gap = Duration::ZERO;
        p.menu_updates = 0;
        p.menu_prepare = Duration::ZERO;
        p.menu_submit = Duration::ZERO;
    }
    pub fn profile_started(&self) -> Option<Instant> {
        self.profile.as_ref().map(|_| Instant::now())
    }
    pub fn profile_menu_prepare(&self, started: Option<Instant>) -> Option<Instant> {
        if let (Some(profile), Some(started)) = (&self.profile, started) {
            let mut p = profile.borrow_mut();
            p.menu_prepare += started.elapsed();
            p.menu_updates += 1;
        }
        self.profile_started()
    }
    pub fn profile_menu_submit(&self, started: Option<Instant>) {
        if let (Some(profile), Some(started)) = (&self.profile, started) {
            profile.borrow_mut().menu_submit += started.elapsed();
        }
    }
    pub fn reset_presentation_profile(&self) {
        if let Some(profile) = &self.profile {
            *profile.borrow_mut() = PresentProfile::default();
        }
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        let Some([width, height]) = surface_size([width, height]) else {
            return;
        };
        self.configure_surface(width, height);
    }
    /// Configures the surface for `width` x `height`; false when the size is
    /// beyond the device's limit and the previous configuration stays.
    fn configure_surface(&self, width: u32, height: u32) -> bool {
        if !self.fits_device(width, height) {
            return false;
        }
        let mut config = self.config.borrow_mut();
        config.width = width;
        config.height = height;
        self.surface.borrow().configure(&self.device, &config);
        true
    }
    /// A surface larger than the device's texture limit cannot be configured
    /// (wgpu stops the process). Keep the last working configuration and say so
    /// once per size.
    fn fits_device(&self, width: u32, height: u32) -> bool {
        let limit = self.device.limits().max_texture_dimension_2d;
        if width <= limit && height <= limit {
            self.oversize.set(None);
            return true;
        }
        if self.oversize.replace(Some([width, height])) != Some([width, height]) {
            eprintln!(
                "Graphics: window {width}x{height} exceeds the graphics device's limit of {limit} pixels; keeping the previous surface size"
            );
        }
        false
    }
    /// True while the last present was skipped because the window cannot be
    /// seen (minimized or occluded). The caller must not redraw at full speed.
    pub fn idle(&self) -> bool {
        self.idle.get()
    }
    pub fn draw(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let srgb = self.config.borrow().format.is_srgb();
        if self
            .cached
            .as_ref()
            .is_none_or(|(texture, _, _)| texture.width() != width || texture.height() != height)
        {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Original splash pixels"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if srgb {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let sampler = self
                .device
                .create_sampler(&sampler_descriptor(self.blit.filter));
            let binding = self.blit.binding(&self.device, &view, &sampler);
            self.cached = Some((texture, binding, 0));
        }
        let (texture, binding, last_pixels) = self.cached.as_mut().unwrap();
        if *last_pixels != rgba.as_ptr() as usize {
            self.queue.write_texture(
                texture.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                texture.size(),
            );
            *last_pixels = rgba.as_ptr() as usize;
        }
        let binding = binding.clone();
        // Fullscreen 2D images have no world behind them.
        let layout = self.blit.frame_layout;
        if layout.preserves_ui_aspect_over_world() {
            self.blit.frame_layout = FrameLayout::Pillarbox;
            self.blit.sharp_binding.borrow_mut().take();
        }
        let result = self.present_binding(&binding);
        self.blit.frame_layout = layout;
        if layout.preserves_ui_aspect_over_world() {
            self.blit.sharp_binding.borrow_mut().take();
        }
        result
    }

    pub fn scene_view_format(&self) -> wgpu::TextureFormat {
        if self.config.borrow().format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        }
    }

    pub fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let sampler = self
            .device
            .create_sampler(&sampler_descriptor(self.blit.filter));
        self.blit.binding(&self.device, view, &sampler)
    }

    /// Repaint `binding` exactly as the window shows it, at the surface's
    /// pixel size with the same letterboxing, and read it back as top-down
    /// RGBA rows.
    pub fn capture(&self, binding: &wgpu::BindGroup) -> Result<Capture, String> {
        let config = self.config.borrow();
        self.blit.capture(
            &self.device,
            &self.queue,
            binding,
            config.width,
            config.height,
        )
    }

    /// Turns an acquisition result into a frame to draw, or `None` when this
    /// frame is skipped. A lost surface is created again from the window and
    /// acquired once more; every recovery logs one line.
    fn take_frame(
        &self,
        mut acquired: Acquired<wgpu::SurfaceTexture>,
    ) -> Result<Option<wgpu::SurfaceTexture>, Box<dyn std::error::Error>> {
        let mut recreated = false;
        loop {
            match acquire_action(acquired) {
                AcquireAction::Present(frame) => {
                    self.idle.set(false);
                    return Ok(Some(frame));
                }
                AcquireAction::SkipFrame { occluded } => {
                    self.idle.set(occluded);
                    return Ok(None);
                }
                AcquireAction::Reconfigure => {
                    let window = self.window.inner_size();
                    if let Some([width, height]) = surface_size([window.width, window.height])
                        && self.configure_surface(width, height)
                    {
                        eprintln!(
                            "Graphics: surface outdated; reconfigured for the window's {width}x{height}"
                        );
                    }
                    return Ok(None);
                }
                AcquireAction::RecreateSurface => {
                    if let Some(reason) = self.device_loss.reason() {
                        return Err(device_lost_message(&reason).into());
                    }
                    if recreated {
                        return Err("The window's drawing surface was lost again right after \
                                    OpenMT2001 created it anew, so the game has to close."
                            .into());
                    }
                    self.recreate_surface()?;
                    recreated = true;
                    acquired = Acquired::from(self.surface.borrow().get_current_texture());
                }
                AcquireAction::Fatal(reason) => {
                    return Err(format!(
                        "OpenMT2001 cannot draw to its window: {reason}, so the game has to close."
                    )
                    .into());
                }
            }
        }
    }
    /// Creates the window's surface again, keeping the instance, adapter,
    /// device and every resource built on them, and configures it as before
    /// for the window's current size.
    fn recreate_surface(&self) -> Result<(), String> {
        let window = self.window.inner_size();
        let surface = self
            .instance
            .create_surface(self.window.clone())
            .map_err(|error| format!("The window's drawing surface was lost and could not be created again ({error}), so the game has to close."))?;
        let capabilities = surface.get_capabilities(&self.adapter);
        let mut config = self.config.borrow_mut();
        if !capabilities.formats.contains(&config.format)
            || !capabilities.present_modes.contains(&config.present_mode)
            || !capabilities.alpha_modes.contains(&config.alpha_mode)
        {
            return Err(
                "The window's drawing surface was lost and the new one no longer \
                        supports the display format the game was drawing in, so the game has \
                        to close."
                    .into(),
            );
        }
        if let Some([width, height]) = surface_size([window.width, window.height])
            && self.fits_device(width, height)
        {
            config.width = width;
            config.height = height;
        }
        // Dropping the lost surface first frees the window for the new one.
        *self.surface.borrow_mut() = surface;
        self.surface.borrow().configure(&self.device, &config);
        eprintln!(
            "Graphics: surface lost; created it again for the window's {}x{}",
            config.width, config.height
        );
        Ok(())
    }

    pub fn present_binding(
        &self,
        binding: &wgpu::BindGroup,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(reason) = self.device_loss.reason() {
            return Err(device_lost_message(&reason).into());
        }
        let window = self.window.inner_size();
        if surface_size([window.width, window.height]).is_none() {
            self.idle.set(true);
            return Ok(());
        }
        let acquire_started = self.profile.as_ref().map(|_| Instant::now());
        let acquired = {
            let _stage = openmt2001::stall_stage!("surface acquire");
            Acquired::from(self.surface.borrow().get_current_texture())
        };
        if let (Some(profile), Some(started)) = (&self.frame_profile, acquire_started) {
            profile.record(Phase::Acquire, started.elapsed());
        }
        if let (Some(profile), Some(started)) = (&self.profile, acquire_started) {
            let mut p = profile.borrow_mut();
            let elapsed = started.elapsed();
            p.acquire += elapsed;
            p.slowest_acquire = p.slowest_acquire.max(elapsed);
            if !matches!(&acquired, Acquired::Success(_) | Acquired::Suboptimal(_)) {
                p.skipped += 1;
            }
        }
        let Some(frame) = self.take_frame(acquired)? else {
            return Ok(());
        };
        let [width, height] = {
            let config = self.config.borrow();
            [config.width, config.height]
        };
        let encode_started = self.profile_started();
        let target = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.blit.encode(
            &self.device,
            &mut encoder,
            &self.blit.surface,
            &target,
            binding,
            [width, height],
        );
        let commands = encoder.finish();
        let submit_started = self.profile_started();
        {
            let _stage = openmt2001::stall_stage!("queue submit");
            self.queue.submit([commands])
        };
        let present_started = self.profile_started();
        self.window.pre_present_notify();
        {
            let _stage = openmt2001::stall_stage!("queue present");
            self.queue.present(frame)
        };
        if let (Some(profile), Some(encode), Some(submit), Some(present)) = (
            &self.frame_profile,
            encode_started,
            submit_started,
            present_started,
        ) {
            let now = Instant::now();
            profile.record(Phase::Encode, submit - encode);
            profile.record(Phase::Submit, present - submit);
            profile.record(Phase::Present, now - present);
            profile.presented(now);
        }
        if let Some(profile) = &self.profile {
            let mut p = profile.borrow_mut();
            let now = Instant::now();
            if let Some(last) = p.last_present {
                p.longest_gap = p.longest_gap.max(now - last);
            }
            p.last_present = Some(now);
            p.presented += 1;
            let completion = p.completion.clone();
            completion.submitted.fetch_add(1, Ordering::Relaxed);
            self.queue.on_submitted_work_done(move || {
                let elapsed = now.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
                completion.elapsed_us.fetch_add(elapsed, Ordering::Relaxed);
                completion.slowest_us.fetch_max(elapsed, Ordering::Relaxed);
                completion.completed.fetch_add(1, Ordering::Relaxed);
                completion.submitted.fetch_sub(1, Ordering::Relaxed);
            });
        }
        Ok(())
    }
}

/// Presented frame bounds as `[x, y, width, height]`. Pillarbox keeps the
/// largest centred 4:3 rectangle; integer uses the largest whole-pixel multiple
/// of 640x480 (falling back to pillarbox when the window is smaller); the
/// original stretches over the whole window.
pub fn frame_rect(window: [u32; 2], layout: FrameLayout) -> [f32; 4] {
    let [width, height] = window.map(|v| v as f32);
    if matches!(
        layout,
        FrameLayout::Stretch | FrameLayout::Aspect | FrameLayout::Widescreen
    ) {
        return [0., 0., width, height];
    }
    if layout == FrameLayout::Integer {
        let factor = (window[0] / 640).min(window[1] / 480);
        if factor >= 1 {
            let rect_w = factor * 640;
            let rect_h = factor * 480;
            return [
                ((window[0] - rect_w) / 2) as f32,
                ((window[1] - rect_h) / 2) as f32,
                rect_w as f32,
                rect_h as f32,
            ];
        }
    }
    let scale = (width / 4.).min(height / 3.);
    [
        (width - scale * 4.) / 2.,
        (height - scale * 3.) / 2.,
        scale * 4.,
        scale * 3.,
    ]
}

/// UI always occupies one 4:3 canvas in aspect and widescreen layouts.
/// Widescreen locks that canvas to the renderer's whole-pixel `aspect_ui_viewport`
/// so Retina/HiDPI 16:10 displays (e.g. 3024x1964, 2560x1600, 1728x1117) keep
/// HUD pointer mapping, cursor scaling, and glyph texel boundaries aligned.
pub fn ui_rect(window: [u32; 2], layout: FrameLayout) -> [f32; 4] {
    match layout {
        FrameLayout::Widescreen => {
            if window[0] == 0 || window[1] == 0 {
                return [0., 0., 0., 0.];
            }
            openmt2001::render::aspect_ui_viewport(window[0], window[1]).map(|v| v as f32)
        }
        FrameLayout::Aspect => frame_rect(window, FrameLayout::Pillarbox),
        other => frame_rect(window, other),
    }
}

/// A presented frame read back from the GPU.
pub struct Capture {
    pub width: u32,
    pub height: u32,
    /// Tightly packed top-down RGBA rows.
    pub rgba: Vec<u8>,
}

/// The full-screen pass that scales a frame onto the window, plus an
/// identical pass into an offscreen RGBA target for screenshots. Both
/// pipelines share one bind group layout, so a frame binding works with
/// either.
pub struct Blit {
    frame_layout: FrameLayout,
    filter: PresentFilter,
    sharp_layout: Option<wgpu::BindGroupLayout>,
    sharp_binding: RefCell<Option<([u32; 2], wgpu::BindGroup)>>,
    layout: wgpu::BindGroupLayout,
    surface: wgpu::RenderPipeline,
    capture: wgpu::RenderPipeline,
    capture_format: wgpu::TextureFormat,
}
impl Blit {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        Self::with_filter(
            device,
            surface_format,
            RenderSettings::original().present_filter,
        )
    }

    pub fn with_filter(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        filter: PresentFilter,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Boot presentation"),
            source: wgpu::ShaderSource::Wgsl(include_str!("present.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Boot presentation"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // Original keeps its existing layout and fragment entry point.
        let sharp_layout = (filter == PresentFilter::SharpBilinear).then(|| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Sharp bilinear target size"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                }],
            })
        });
        let mut layouts = vec![Some(&layout)];
        if let Some(sharp_layout) = &sharp_layout {
            layouts.push(Some(sharp_layout));
        }
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Boot presentation"),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let pipeline = |format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Boot presentation"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if filter == PresentFilter::SharpBilinear {
                        "fragment_sharp_bilinear"
                    } else {
                        "fragment"
                    }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // Match the surface's transfer: an sRGB surface encodes on write, so
        // the screenshot target must too for its bytes to match the screen.
        let capture_format = if surface_format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        Self {
            surface: pipeline(surface_format),
            capture: pipeline(capture_format),
            capture_format,
            layout,
            filter,
            frame_layout: FrameLayout::Stretch,
            sharp_layout,
            sharp_binding: RefCell::new(None),
        }
    }

    pub fn binding(
        &self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Scene presentation"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Clear `target` to black and draw the frame letterboxed into it.
    fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        target: &wgpu::TextureView,
        binding: &wgpu::BindGroup,
        [width, height]: [u32; 2],
    ) {
        let [x, y, w, h] = frame_rect([width, height], self.frame_layout);
        // Immutable bindings keep captures and resize encodes independent of
        // queue-write ordering. Reuse the current size's buffer on every frame.
        let mut cached = self.sharp_binding.borrow_mut();
        if let Some(layout) = &self.sharp_layout
            && cached
                .as_ref()
                .is_none_or(|(size, _)| *size != [width, height])
        {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Sharp bilinear target size"),
                contents: bytemuck::cast_slice(&[w, h, 0., 0.]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Sharp bilinear target size"),
                layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            *cached = Some(([width, height], binding));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_viewport(x, y, w, h, 0., 1.);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, binding, &[]);
        if let Some((_, binding)) = cached.as_ref() {
            pass.set_bind_group(1, binding, &[]);
        }
        pass.draw(0..3, 0..1);
    }

    /// Draw `binding` as the window would at `width` x `height` into an
    /// offscreen target and read it back.
    pub fn capture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        binding: &wgpu::BindGroup,
        width: u32,
        height: u32,
    ) -> Result<Capture, String> {
        if width == 0 || height == 0 {
            return Err(format!("display is {width}x{height}"));
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let limit = device.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            return Err(format!(
                "display {width}x{height} exceeds the {limit} texture limit"
            ));
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Screenshot"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.capture_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = width * 4;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Screenshot readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = texture.create_view(&Default::default());
        self.encode(
            device,
            &mut encoder,
            &self.capture,
            &view,
            binding,
            [width, height],
        );
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        receiver
            .recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity(row as usize * height as usize);
        for line in mapped.chunks(padded as usize) {
            rgba.extend_from_slice(&line[..row as usize]);
        }
        Ok(Capture {
            width,
            height,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{FrameLayout, clamp_sample_count, frame_rect};

    #[test]
    fn frame_layout_aspect_presents_the_world_full_window_but_centres_ui_and_images() {
        assert_eq!(
            frame_rect([1920, 1080], FrameLayout::Aspect),
            [0., 0., 1920., 1080.]
        );
        assert_eq!(
            super::ui_rect([1920, 1080], FrameLayout::Aspect),
            [240., 0., 1440., 1080.]
        );
    }

    #[test]
    fn frame_layout_widescreen_fills_window_and_locks_ui_to_whole_pixel_four_by_three() {
        for (window, expected_ui) in [
            // 4:3
            ([1024, 768], [0., 0., 1024., 768.]),
            // 16:10 standard and Retina MacBook Pro sizes
            ([1440, 900], [120., 0., 1200., 900.]),
            ([1728, 1117], [119., 0., 1489., 1117.]),
            ([2560, 1600], [213., 0., 2133., 1600.]),
            ([3024, 1964], [202., 0., 2619., 1964.]),
            // 16:9
            ([1920, 1080], [240., 0., 1440., 1080.]),
            ([2560, 1440], [320., 0., 1920., 1440.]),
            // 21:9 ultrawide
            ([3440, 1440], [760., 0., 1920., 1440.]),
            // Degenerate zero-area window
            ([0, 0], [0., 0., 0., 0.]),
        ] {
            assert_eq!(
                frame_rect(window, FrameLayout::Widescreen),
                [0., 0., window[0] as f32, window[1] as f32],
                "{window:?}"
            );
            let ui = super::ui_rect(window, FrameLayout::Widescreen);
            assert_eq!(ui, expected_ui, "{window:?}");
            assert!(
                ui.iter().all(|v| v.fract() == 0.),
                "widescreen UI viewport must sit on whole pixels: {window:?} -> {ui:?}"
            );
        }
    }

    #[test]
    fn frame_layout_integer_centres_whole_pixel_multiples_and_falls_back_below_640x480() {
        for (window, expected) in [
            ([640, 480], [0., 0., 640., 480.]),
            ([1024, 768], [192., 144., 640., 480.]),
            ([1280, 960], [0., 0., 1280., 960.]),
            ([1920, 1080], [320., 60., 1280., 960.]),
            ([1921, 1081], [320., 60., 1280., 960.]),
            ([2560, 1440], [320., 0., 1920., 1440.]),
            ([3440, 1440], [760., 0., 1920., 1440.]),
            ([3840, 2160], [640., 120., 2560., 1920.]),
            // Smaller than 640x480 falls back to pillarbox instead of clipping.
            ([320, 240], [0., 0., 320., 240.]),
            ([500, 300], [50., 0., 400., 300.]),
            ([0, 0], [0., 0., 0., 0.]),
        ] {
            assert_eq!(
                frame_rect(window, FrameLayout::Integer),
                expected,
                "{window:?}"
            );
            assert_eq!(
                super::ui_rect(window, FrameLayout::Integer),
                expected,
                "{window:?}"
            );
        }
    }
    #[test]
    fn msaa_requires_requested_color_depth_and_resolve_support() {
        use wgpu::TextureFormatFeatureFlags as Flags;
        let all = Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_X4 | Flags::MULTISAMPLE_X8;
        let color = all | Flags::MULTISAMPLE_RESOLVE;
        for requested in [1, 2, 4, 8] {
            assert_eq!(
                clamp_sample_count(requested, color, all),
                u32::from(requested)
            );
        }
        for (requested, color, depth, expected) in [
            (8, color, Flags::MULTISAMPLE_X4, 1),
            (
                4,
                Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_RESOLVE,
                all,
                1,
            ),
            (
                2,
                Flags::MULTISAMPLE_X4 | Flags::MULTISAMPLE_RESOLVE,
                all,
                1,
            ),
            (8, color, Flags::empty(), 1),
            (8, all, all, 1),
            (0, color, all, 1),
            (3, color, all, 1),
            (16, color, all, 1),
        ] {
            assert_eq!(clamp_sample_count(requested, color, depth), expected);
        }
    }

    #[test]
    fn frame_layout_rects_fill_or_centre_the_window() {
        for (window, expected) in [
            ([640, 480], [0., 0., 640., 480.]),
            ([1024, 768], [0., 0., 1024., 768.]),
            ([1920, 1080], [240., 0., 1440., 1080.]),
            ([3440, 1440], [760., 0., 1920., 1440.]),
            ([3840, 2160], [480., 0., 2880., 2160.]),
            ([800, 800], [0., 100., 800., 600.]),
        ] {
            assert_eq!(
                frame_rect(window, FrameLayout::Stretch),
                [0., 0., window[0] as f32, window[1] as f32]
            );
            assert_eq!(
                frame_rect(window, FrameLayout::Pillarbox),
                expected,
                "{window:?}"
            );
        }
    }
}

/// Original (and sharp bilinear's final interpolation) use today's exact sampler.
fn sampler_descriptor(filter: PresentFilter) -> wgpu::SamplerDescriptor<'static> {
    let filtering = match filter {
        PresentFilter::Nearest => wgpu::FilterMode::Nearest,
        PresentFilter::Linear | PresentFilter::SharpBilinear => wgpu::FilterMode::Linear,
    };
    wgpu::SamplerDescriptor {
        mag_filter: filtering,
        min_filter: filtering,
        ..Default::default()
    }
}

#[cfg(test)]
mod render_settings_tests {
    use super::*;

    #[test]
    fn original_sampler_matches_literal() {
        let original = crate::render_settings::RenderSettings::original();
        assert_eq!(
            sampler_descriptor(original.present_filter),
            wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }
        );
        assert_eq!(
            sampler_descriptor(PresentFilter::SharpBilinear),
            sampler_descriptor(PresentFilter::Linear)
        );
        assert_eq!(
            sampler_descriptor(PresentFilter::Nearest),
            wgpu::SamplerDescriptor::default()
        );
    }
}

#[cfg(test)]
mod render_settings_gpu_tests {
    use super::*;

    #[test]
    fn frame_layout_filters_render_integer_fractional_and_resized_targets() {
        let _gpu = crate::gpu_test::guard();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        openmt2001::render::without_debug_utils_for_tests(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Synthetic filter stripes"),
            size: wgpu::Extent3d {
                width: 4,
                height: 3,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let pixels: Vec<u8> = (0u32..12)
            .flat_map(|i| {
                let value = if i.is_multiple_of(2) { 0 } else { 255 };
                [value, value, value, 127]
            })
            .collect();
        queue.write_texture(
            texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(16),
                rows_per_image: Some(3),
            },
            texture.size(),
        );
        let view = texture.create_view(&Default::default());
        let render = |blit: &Blit, width, height| {
            let sampler = device.create_sampler(&sampler_descriptor(blit.filter));
            let binding = blit.binding(&device, &view, &sampler);
            blit.capture(&device, &queue, &binding, width, height)
                .unwrap()
                .rgba
        };
        let original = Blit::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        // Loading the shared configuration must preserve every Original pixel,
        // both on first run and after an explicit reset with legacy settings.
        let scratch = openmt2001::fixtures::ScratchDirectory::new("original-config-pixels");
        let config = scratch.0.join("config.json");
        for saved in [false, true] {
            if saved {
                std::fs::write(scratch.0.join("engine.ini"), "preset=enhanced").unwrap();
                crate::render_settings::storage::save(&config, &RenderSettings::original())
                    .unwrap();
            }
            let settings = crate::render_settings::storage::load(&scratch.0, &config).unwrap();
            assert_eq!(settings, RenderSettings::original());
            let mut configured = Blit::with_filter(
                &device,
                wgpu::TextureFormat::Rgba8Unorm,
                settings.present_filter,
            );
            configured.frame_layout = settings.frame_layout;
            for [width, height] in [[12, 9], [640, 480], [1280, 720]] {
                assert_eq!(
                    render(&configured, width, height),
                    render(&original, width, height)
                );
            }
        }
        // The former presentation path is exactly this centred 4:3 viewport
        // with the unchanged Original sampler/shader. Compare every RGBA byte.
        let mut previous = Blit::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        previous.frame_layout = FrameLayout::Pillarbox;
        for [width, height] in [[12, 9], [640, 480], [1024, 768]] {
            assert_eq!(
                render(&original, width, height),
                render(&previous, width, height)
            );
        }
        // Independent reference: render the old 4:3 frame, then place its
        // bytes in black bars. These rectangles have integral pixel edges.
        for filter in [
            PresentFilter::Linear,
            PresentFilter::Nearest,
            PresentFilter::SharpBilinear,
        ] {
            let reference = Blit::with_filter(&device, wgpu::TextureFormat::Rgba8Unorm, filter);
            let mut current = Blit::with_filter(&device, wgpu::TextureFormat::Rgba8Unorm, filter);
            for (layout, window, content, origin) in [
                (
                    FrameLayout::Stretch,
                    [1920u32, 1080u32],
                    [1920u32, 1080u32],
                    [0u32, 0u32],
                ),
                (FrameLayout::Pillarbox, [1920, 1080], [1440, 1080], [240, 0]),
                (FrameLayout::Pillarbox, [800, 800], [800, 600], [0, 100]),
                (FrameLayout::Integer, [1920, 1080], [1280, 960], [320, 60]),
            ] {
                current.frame_layout = layout;
                let inner = render(&reference, content[0], content[1]);
                let mut expected = [0, 0, 0, 255].repeat((window[0] * window[1]) as usize);
                for y in 0..content[1] {
                    let start = (((y + origin[1]) * window[0] + origin[0]) * 4) as usize;
                    let source = (y * content[0] * 4) as usize;
                    expected[start..start + content[0] as usize * 4]
                        .copy_from_slice(&inner[source..source + content[0] as usize * 4]);
                }
                let actual = render(&current, window[0], window[1]);
                // Sharp bilinear's one-pixel blend band is computed from
                // interpolated UVs, which D3D12/WARP rounds up to one 8-bit
                // step differently when the viewport has an offset. Every
                // other filter, and every bar byte, stays exact.
                let tolerance = u8::from(filter == PresentFilter::SharpBilinear);
                assert_eq!(actual.len(), expected.len(), "{layout:?} {filter:?}");
                assert!(
                    actual
                        .iter()
                        .zip(&expected)
                        .all(|(a, e)| a.abs_diff(*e) <= tolerance),
                    "{layout:?} {filter:?}"
                );
            }
        }
        let linear = Blit::with_filter(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            PresentFilter::Linear,
        );
        let nearest = Blit::with_filter(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            PresentFilter::Nearest,
        );
        let sharp = Blit::with_filter(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            PresentFilter::SharpBilinear,
        );
        // Reusing these pipelines with changing target sizes exercises the same
        // uniform path used after a resize and by window-sized screenshots.
        for (width, height) in [(12, 9), (20, 6)] {
            let expected = render(&nearest, width, height);
            assert_eq!(render(&sharp, width, height), expected);
            assert_eq!(
                render(&original, width, height),
                render(&linear, width, height)
            );
            assert_ne!(render(&linear, width, height), expected);
            let [x, _, w, _] = frame_rect([width, height], FrameLayout::Stretch);
            for y in 0..height {
                for column in 0..width {
                    let at = ((y * width + column) * 4) as usize;
                    let inside = (column as f32) >= x && (column as f32) < x + w;
                    let value =
                        if inside && !(((column as f32 - x) / (w / 4.)) as u32).is_multiple_of(2) {
                            255
                        } else {
                            0
                        };
                    assert_eq!(&expected[at..at + 4], &[value, value, value, 255]);
                }
            }
        }
        let cached = sharp.sharp_binding.borrow().as_ref().unwrap().1.clone();
        render(&sharp, 20, 6);
        assert_eq!(sharp.sharp_binding.borrow().as_ref().unwrap().1, cached);
        let sharp_pixels = render(&sharp, 10, 8);
        assert_ne!(sharp.sharp_binding.borrow().as_ref().unwrap().1, cached);
        let linear_pixels = render(&linear, 10, 8);
        assert_ne!(sharp_pixels, linear_pixels);
        let transitions = |pixels: &[u8]| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 0 && p[0] < 255)
                .count()
        };
        assert!(transitions(&sharp_pixels) < transitions(&linear_pixels));
    }
}

#[cfg(test)]
mod surface_recovery_tests {
    use super::*;

    fn action(acquired: Acquired<u32>) -> AcquireAction<u32> {
        acquire_action(acquired)
    }

    #[test]
    fn usable_frames_are_presented_even_when_suboptimal() {
        assert_eq!(action(Acquired::Success(7)), AcquireAction::Present(7));
        assert_eq!(action(Acquired::Suboptimal(8)), AcquireAction::Present(8));
    }

    #[test]
    fn timeout_and_occlusion_skip_the_frame_and_only_occlusion_marks_idle() {
        assert_eq!(
            action(Acquired::Timeout),
            AcquireAction::SkipFrame { occluded: false }
        );
        assert_eq!(
            action(Acquired::Occluded),
            AcquireAction::SkipFrame { occluded: true }
        );
    }

    #[test]
    fn outdated_reconfigures_and_lost_recreates_the_surface() {
        assert_eq!(action(Acquired::Outdated), AcquireAction::Reconfigure);
        assert_eq!(action(Acquired::Lost), AcquireAction::RecreateSurface);
    }

    #[test]
    fn validation_errors_are_fatal_with_a_reason() {
        assert!(matches!(
            action(Acquired::Validation),
            AcquireAction::Fatal(reason) if !reason.is_empty()
        ));
    }

    #[test]
    fn every_wgpu_result_maps_to_its_own_case_without_a_gpu() {
        use wgpu::CurrentSurfaceTexture as Result;
        assert!(matches!(
            Acquired::<wgpu::SurfaceTexture>::from(Result::Timeout),
            Acquired::Timeout
        ));
        assert!(matches!(
            Acquired::<wgpu::SurfaceTexture>::from(Result::Occluded),
            Acquired::Occluded
        ));
        assert!(matches!(
            Acquired::<wgpu::SurfaceTexture>::from(Result::Outdated),
            Acquired::Outdated
        ));
        assert!(matches!(
            Acquired::<wgpu::SurfaceTexture>::from(Result::Lost),
            Acquired::Lost
        ));
        assert!(matches!(
            Acquired::<wgpu::SurfaceTexture>::from(Result::Validation),
            Acquired::Validation
        ));
    }

    #[test]
    fn a_surface_is_only_configured_for_a_window_with_area() {
        assert_eq!(surface_size([800, 600]), Some([800, 600]));
        assert_eq!(surface_size([0, 600]), None);
        assert_eq!(surface_size([800, 0]), None);
        assert_eq!(surface_size([0, 0]), None);
        assert_eq!(surface_size([1, 1]), Some([1, 1]));
    }

    #[test]
    fn initial_surface_size_clamps_zero_and_oversize_windows_to_device_limit() {
        assert_eq!(initial_surface_size([800, 600], 8192), ([800, 600], false));
        assert_eq!(initial_surface_size([0, 0], 8192), ([1, 1], false));
        assert_eq!(initial_surface_size([0, 600], 8192), ([1, 600], false));
        assert_eq!(
            initial_surface_size([12000, 600], 8192),
            ([8192, 600], true)
        );
        assert_eq!(
            initial_surface_size([600, 20000], 8192),
            ([600, 8192], true)
        );
        assert_eq!(
            initial_surface_size([20000, 20000], 8192),
            ([8192, 8192], true)
        );
        assert_eq!(initial_surface_size([4, 4], 0), ([1, 1], true));
    }

    #[test]
    fn device_loss_keeps_the_first_reason_and_the_message_names_it() {
        let loss = DeviceLoss::default();
        assert_eq!(loss.reason(), None);
        loss.record("Unknown: driver reset".into());
        loss.record("Destroyed: later".into());
        assert_eq!(loss.reason().as_deref(), Some("Unknown: driver reset"));
        let message = device_lost_message(&loss.reason().unwrap());
        assert!(message.contains("driver reset"));
        assert!(message.contains("autosave.sav"));
    }

    #[test]
    fn select_present_mode_maps_fps_caps_and_falls_back_cleanly() {
        use wgpu::PresentMode;
        let all = [
            PresentMode::Fifo,
            PresentMode::Mailbox,
            PresentMode::Immediate,
        ];
        assert_eq!(select_present_mode(FpsCap::Vsync, &all), PresentMode::Fifo);
        assert_eq!(
            select_present_mode(FpsCap::Cap60, &all),
            PresentMode::Mailbox
        );
        assert_eq!(
            select_present_mode(FpsCap::Cap120, &all),
            PresentMode::Mailbox
        );
        assert_eq!(
            select_present_mode(FpsCap::Unlimited, &all),
            PresentMode::Immediate
        );

        // When only Fifo is exposed by the surface, every cap falls back safely to Fifo.
        let fifo_only = [PresentMode::Fifo];
        for cap in [
            FpsCap::Vsync,
            FpsCap::Cap60,
            FpsCap::Cap120,
            FpsCap::Unlimited,
        ] {
            assert_eq!(select_present_mode(cap, &fifo_only), PresentMode::Fifo);
        }

        // Unlimited prefers AutoNoVsync when Immediate is absent.
        let auto_no_vsync = [PresentMode::Fifo, PresentMode::AutoNoVsync];
        assert_eq!(
            select_present_mode(FpsCap::Unlimited, &auto_no_vsync),
            PresentMode::AutoNoVsync
        );
    }
}
