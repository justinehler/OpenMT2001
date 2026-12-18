use crate::chat_panel::{InspectionKey, inspection_key_route};
use crate::present::Presenter;
use openmt_frontend::window_placement::{
    DEFAULT_WINDOW, WantedSize, WindowedBounds, capture_windowed_bounds, fit_window,
    shrunk_to_monitor,
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::stall::SenderExt;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};
type Error = Box<dyn std::error::Error>;
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
#[path = "app/boot_input.rs"]
mod boot_input;
#[cfg(test)]
#[path = "app/ffmpeg_decode_tests.rs"]
mod ffmpeg_decode_tests;
#[path = "app/physical_input.rs"]
pub(crate) mod physical_input;
#[path = "app/window_ux.rs"]
mod window_ux;

fn menu_light_click(
    audio: &crate::audio_bus::focus::SharedAudio,
    mixer: &rodio::mixer::Mixer,
    samples: &[f32],
) -> Option<crate::audio_bus::effects::Handle> {
    // 42ca26/4433df request the same unique cached sample as city controls.
    // The shared owner retains playback after this caller discards its handle.
    audio.effect(
        mixer,
        crate::audio_bus::effects::Request {
            name: "spot_any_ui_lightclick.wav",
            streamed: false,
            looping: false,
            unique: true,
        },
        samples,
        audio.source_gain(100),
    )
}

/// Vertical wheel and touchpad scrolling as whole menu and inspection steps. One
/// wheel notch is one line, so a line delta adds up directly. A touchpad or
/// precision wheel reports pixels instead, hundreds for one swipe, and would
/// otherwise take a whole step per event; 40 logical pixels make one line.
/// Horizontal and non-finite deltas produce nothing. The remainder carries to
/// the next event until the scroll reverses direction or the window loses focus.
#[derive(Default)]
struct ScrollAccumulator {
    lines: f64,
}
impl ScrollAccumulator {
    const PIXELS_PER_LINE: f64 = 40.;
    /// A burst never turns into more than this many steps from one event.
    const MAX_STEPS: f64 = 8.;
    /// Whole steps this event completes: negative scrolls up (a positive wheel
    /// delta), positive scrolls down. `None` when it completes none.
    fn steps(&mut self, delta: MouseScrollDelta, scale_factor: f64) -> Option<i32> {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => f64::from(y),
            MouseScrollDelta::PixelDelta(p) => {
                let scale = if scale_factor.is_finite() && scale_factor > 0. {
                    scale_factor
                } else {
                    1.
                };
                p.y / (Self::PIXELS_PER_LINE * scale)
            }
        };
        if lines == 0. || !lines.is_finite() {
            return None;
        }
        if self.lines != 0. && (self.lines > 0.) != (lines > 0.) {
            self.lines = 0.;
        }
        self.lines += lines;
        let whole = self.lines.trunc().clamp(-Self::MAX_STEPS, Self::MAX_STEPS);
        self.lines = self.lines.fract();
        (whole != 0.).then(|| -(whole as i32))
    }
    fn reset(&mut self) {
        self.lines = 0.;
    }
}
/// Apply a signed step count one step at a time.
fn each_scroll_step(steps: Option<i32>, mut apply: impl FnMut(i32)) {
    if let Some(steps) = steps {
        for _ in 0..steps.unsigned_abs() {
            apply(steps.signum());
        }
    }
}

/// The window mode `F11` and `Alt+Enter` leave the window in, from whether it
/// was fullscreen when they were pressed.
fn mode_after_fullscreen_toggle(was_fullscreen: bool) -> crate::render_settings::WindowMode {
    if was_fullscreen {
        crate::render_settings::WindowMode::Windowed
    } else {
        crate::render_settings::WindowMode::Borderless
    }
}

/// Menu coordinates in the presented 640x480 frame. Positions in the black
/// bars or outside the window map outside 0..640 x 0..480, as they always have
/// at 4:3, so held drags keep their existing behaviour.
fn menu_pointer(
    position: [f64; 2],
    size: [u32; 2],
    layout: crate::render_settings::FrameLayout,
) -> Option<[f32; 2]> {
    let [x, y, width, height] = crate::present::ui_rect(size, layout);
    let scale = [width / 640., height / 480.];
    if scale[0] <= 0. || scale[1] <= 0. {
        return None;
    }
    if layout.preserves_ui_aspect_over_world()
        && (position[0] < f64::from(x)
            || position[0] > f64::from(x + width)
            || position[1] < f64::from(y)
            || position[1] > f64::from(y + height))
    {
        return None;
    }
    Some([
        (position[0] as f32 - x) / scale[0],
        (position[1] as f32 - y) / scale[1],
    ])
}

/// Physical history belongs to App, ahead of every inspection/modal/pending
/// return. The result is event-local, never queued across redraw/key events.
#[derive(Default)]
pub(crate) struct ParticipantLeft {
    held: bool,
}
impl ParticipantLeft {
    #[cfg(test)]
    pub(crate) fn sample(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let down = *state == ElementState::Pressed;
                let fresh = down && !self.held;
                self.held = down;
                fresh
            }
            WindowEvent::Focused(false) => {
                self.held = false;
                false
            }
            _ => false,
        }
    }
}
/// Same upstream pending gate used by actual App dispatch and regression.
/// Sampling is deliberately separate and must occur even if this returns early.
pub(crate) fn route_menu_left(menu: &mut crate::menu::Menu, pressed: bool, fresh: bool) -> bool {
    if menu.pending.is_none() || menu.desktop_quit_active() {
        menu.mouse_button_with_participant_press(pressed, fresh);
        menu.light_click_on_held_entry()
    } else {
        false
    }
}
fn source_load_failure(error: impl std::fmt::Display, offer_repair: bool) -> String {
    let recovery = if offer_repair {
        openmt2001::player_config::config_path()
            .and_then(|path| openmt2001::player_config::request_source_repair(&path))
            .map(|()| "Setup will open the next time you start OpenMT2001.".to_owned())
            .unwrap_or_else(|failure| {
                format!("{failure}. Start OpenMT2001 with --setup to choose your files again.")
            })
    } else {
        "Start OpenMT2001 with --setup to choose your files again.".into()
    };
    format!(
        "Couldn't load the selected game files: {error}. Re-copy that file from your original game, or choose another source. {recovery}"
    )
}
struct Pixels {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}
struct Assets {
    movie: Vec<u8>,
    audio: Vec<f32>,
    ui_light_click: Vec<f32>,
    deepred: Pixels,
    /// The legal notice; `None` in every language but `usa`, which skips it.
    warning: Option<Pixels>,
    loading: Pixels,
    decoder_notice: Option<String>,
}
fn command(ffmpeg: &Path, movie: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(movie)
        .args(args)
        .arg("pipe:1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // helper has no visible console
    }
    openmt2001::media_decoder::capture(&mut command, Duration::from_secs(15), 256 * 1024 * 1024)
        .map_err(Into::into)
}
/// Why the intro music could not be loaded: its file or folder is not in the
/// game files, or the decoder could not produce samples from it.
#[derive(Debug, PartialEq)]
enum MusicLoadError {
    Missing(String),
    Decode(String),
}
impl std::fmt::Display for MusicLoadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Missing(text) | Self::Decode(text)) = self;
        formatter.write_str(text)
    }
}
/// Records the one banner row that tells the truth about `error`: missing game
/// music files are never blamed on FFmpeg.
fn record_music_failure(report: &openmt2001::executable::notice::Report, error: &MusicLoadError) {
    match error {
        MusicLoadError::Missing(text) => {
            openmt2001::media_decoder::record_missing_music(report, text)
        }
        MusicLoadError::Decode(_) => openmt2001::media_decoder::record_unavailable(
            report,
            "FFmpeg or the selected music could not be decoded.",
        ),
    }
}
fn load_intro_music(
    ffmpeg: PathBuf,
    path: PathBuf,
    cancel: Arc<AtomicBool>,
) -> std::sync::mpsc::Receiver<Result<Vec<f32>, MusicLoadError>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let decoded = openmt2001::media_decoder::cancellable(cancel, || {
            crate::transport_audio::original_case_path_or_missing(&path)
                .map_err(|(error, missing)| {
                    if missing {
                        MusicLoadError::Missing(error)
                    } else {
                        MusicLoadError::Decode(error)
                    }
                })
                .and_then(|path| {
                    command(
                        &ffmpeg,
                        &path,
                        &["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le"],
                    )
                    .map_err(|error| MusicLoadError::Decode(error.to_string()))
                })
                .and_then(|bytes| {
                    if bytes.is_empty() || !bytes.len().is_multiple_of(8) {
                        return Err(MusicLoadError::Decode(
                            "Incomplete original intro music samples".to_owned(),
                        ));
                    }
                    Ok(bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|sample| f32::from_le_bytes(*sample))
                        .collect())
                })
        });
        let _ = sender.stall_send(decoded, openmt2001::stall_site!("channel send"));
    });
    receiver
}
fn image(path: PathBuf) -> Result<Pixels, Error> {
    let image = image::open(&path)?.into_rgba8();
    Ok(Pixels {
        width: image.width(),
        height: image.height(),
        bytes: image.into_raw(),
    })
}
type Splash = (Vec<u8>, Vec<f32>);
fn decode_splash(root: &Path, ffmpeg: &Path) -> Result<Splash, Error> {
    let path = root.content_join("Standard/infogrames.mpg");
    let movie = command(
        ffmpeg,
        &path,
        &[
            "-an",
            "-vf",
            "scale=320:240,fps=25",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
        ],
    )?;
    if movie.is_empty() || !movie.len().is_multiple_of(320 * 240 * 4) {
        return Err("Incomplete movie frames".into());
    }
    let audio = command(
        ffmpeg,
        &path,
        &["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le"],
    )?;
    if !audio.len().is_multiple_of(8) {
        return Err("Incomplete movie audio".into());
    }
    Ok((
        movie,
        audio
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect(),
    ))
}
struct SplashLoading {
    receiver: std::sync::mpsc::Receiver<Result<Splash, String>>,
    cancel: Arc<AtomicBool>,
}
impl SplashLoading {
    fn start(root: PathBuf, ffmpeg: PathBuf) -> Result<Self, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("openmt-publisher-movie".into())
            .spawn(move || {
                let decoded = openmt2001::media_decoder::cancellable(worker_cancel, || {
                    openmt2001::player_startup::check_ffmpeg(&ffmpeg).map_err(|e| e.to_string())?;
                    decode_splash(&root, &ffmpeg).map_err(|e| e.to_string())
                });
                let _ = sender.send(decoded);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { receiver, cancel })
    }
}
impl Drop for SplashLoading {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // Give the decoder's bounded poll time to terminate/reap its child.
        let _ = self.receiver.recv_timeout(Duration::from_secs(2));
    }
}
impl Assets {
    fn load(root: &Path, language: &Path) -> Result<Self, Error> {
        Ok(Self {
            movie: Vec::new(),
            audio: Vec::new(),
            decoder_notice: None,
            ui_light_click: crate::gameplay_sound::pcm16(
                &root.content_join("Standard/sound/high/spot_any_ui_lightclick.wav"),
            )?,
            deepred: image(root.content_join("Standard/Screens/DeepRed.tga"))?,
            // The original shows the legal notice in the language `usa` only.
            warning: if openmt2001::player_config::shows_warning(language) {
                Some(image(openmt2001::player_config::loading_image(
                    root,
                    language,
                    "Warning.tga",
                ))?)
            } else {
                None
            },
            loading: image(openmt2001::player_config::loading_image(
                root,
                language,
                "loading.tga",
            ))?,
        })
    }
}
struct App {
    intro_loading: std::sync::mpsc::Receiver<Result<crate::intro::Assets, String>>,
    intro_worker_done: std::sync::mpsc::Receiver<()>,
    decoder_cancel: Arc<AtomicBool>,
    splash_loading: Option<SplashLoading>,
    intro: Option<crate::intro::Intro>,
    cursors: Option<crate::cursor::Cursors>,
    cursor_mode: Option<crate::cursor::Presentation>,
    menu_onload: bool,
    /// Skip keys and buttons held before the 3D intro exists (see `boot_input`).
    held_skip: boot_input::HeldSkipInputs,
    multiplayer_launch: Option<crate::multiplayer_launch::Options>,
    modifiers: ModifiersState,
    assets: Assets,
    presenter: Option<Presenter>,
    render_settings: crate::render_settings::RenderSettings,
    engine_store: crate::render_settings::storage::Store,
    /// `<profile root>/texture-overrides` when the player enabled overrides.
    texture_override_directory: Option<PathBuf>,
    stage: usize,
    since: Instant,
    audio_bus: crate::audio_bus::Bus,
    audio_mixer: crate::audio_bus::AudioMixer,
    movie_sink: Option<rodio::Sink>,
    process_frontend: Option<crate::intro::process_frontend::Owner>,
    intro_music_token: Option<crate::audio_bus::focus::MusicToken>,
    menu_click_pending: bool,
    pending_click_sounds: usize,
    intro_music_loading: Option<std::sync::mpsc::Receiver<Result<Vec<f32>, MusicLoadError>>>,
    intro_music_playing: bool,
    intro_music_attempted: bool,
    intro_music_path: PathBuf,
    intro_music_decoder: PathBuf,
    failure: Option<String>,
    repair_source_on_failure: bool,
    physical_input_diagnostics: physical_input::Diagnostics,
    exit_after: Option<Duration>,
    /// Initial physical window size (`--window-size`); `None` keeps the
    /// 960x720 logical default.
    window_size: Option<(u32, u32)>,
    saved_windowed: Option<WindowedBounds>,
    scale_factor: f64,
    scroll: ScrollAccumulator,
    launched: Instant,
    frame_profile: Option<FrameProfile>,
    next_redraw: Instant,
    desktop_keys: crate::menu::desktop_quit::Keys,
    participant_left: ParticipantLeft,
    /// An input modal (Engine Settings, a file notice) was open at the last drain.
    input_modal: bool,
    window_focus: Option<bool>,
    gamepad: crate::gamepad::GamepadController,
    last_real_mouse: Option<[f64; 2]>,
}
struct FrameProfile {
    started: Instant,
    frames: u32,
    draw_time: Duration,
    slowest: Duration,
}
impl FrameProfile {
    fn sample(&mut self, elapsed: Duration, inspecting: bool, presenter: &Presenter) {
        if self.frames == 0 {
            self.started = Instant::now();
        }
        self.frames += 1;
        self.draw_time += elapsed;
        self.slowest = self.slowest.max(elapsed);
        let window = self.started.elapsed();
        if window >= Duration::from_secs(2) {
            eprintln!(
                "FRAME {} CPU_attempts={:.1}/s draw_mean={:.2}ms draw_max={:.2}ms",
                if inspecting { "city" } else { "intro/menu" },
                f64::from(self.frames) / window.as_secs_f64(),
                self.draw_time.as_secs_f64() * 1000. / f64::from(self.frames),
                self.slowest.as_secs_f64() * 1000.,
            );
            presenter.report_presentation();
            if let Some(profile) = &presenter.frame_profile {
                profile.report();
            }
            self.started = Instant::now();
            self.frames = 0;
            self.draw_time = Duration::ZERO;
            self.slowest = Duration::ZERO;
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.decoder_cancel.store(true, Ordering::Relaxed);
        self.splash_loading.take();
        if let Some(loading) = self.intro_music_loading.take() {
            let _ = loading.recv_timeout(Duration::from_secs(2));
        }
        let _ = self.intro_worker_done.recv_timeout(Duration::from_secs(2));
    }
}
impl App {
    fn deliver_menu_event1(&mut self, before_session: bool) -> Result<(), String> {
        // Sample on each delivery: a catch-up batch must consume a physical
        // edge only once, while held state remains available on later ticks.
        let sample = self.desktop_keys.sample();
        if let Some(intro) = &mut self.intro {
            intro.save_ui_event1(sample);
            intro.dialog_ui_event1()?;
            if let Some(menu) = &mut intro.menu {
                menu.desktop_ui_event1(sample, before_session);
                if menu.take_desktop_exit() {
                    intro.request_process_exit(
                        crate::live_host::process_runtime::QuitWriter::Menu,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn update_movie_audio(&mut self) {
        if self.movie_sink.is_some()
            || self.assets.audio.is_empty()
            || self.audio_bus.output_pending()
        {
            return;
        }
        match self.audio_bus.mixer() {
            Some(mixer) => {
                let sink = rodio::Sink::connect_new(mixer);
                sink.set_volume(window_ux::movie_audio_volume(
                    self.window_focus,
                    self.audio_mixer,
                ));
                sink.append(rodio::buffer::SamplesBuffer::new(
                    2,
                    44100,
                    std::mem::take(&mut self.assets.audio),
                ));
                self.movie_sink = Some(sink);
            }
            None => {
                self.assets.audio.clear();
                eprintln!("Audio device unavailable; playing movie silently");
            }
        }
    }
    fn sync_movie_audio_focus(&self) {
        if let Some(sink) = &self.movie_sink {
            sink.set_volume(window_ux::movie_audio_volume(
                self.window_focus,
                self.audio_mixer,
            ));
        }
    }
    fn apply_audio_mixer(&mut self, mixer: crate::audio_bus::AudioMixer) {
        self.audio_mixer = mixer;
        self.sync_movie_audio_focus();
    }
    fn apply_fps_cap(&mut self, fps_cap: crate::render_settings::FpsCap) {
        self.render_settings.fps_cap = fps_cap;
        if let Some(presenter) = &self.presenter {
            presenter.set_fps_cap(fps_cap);
        }
        self.next_redraw = Instant::now();
    }
    fn drain_intro_pending_updates(&mut self) {
        let Some(intro) = &mut self.intro else {
            return;
        };
        let pending_mode = intro.take_pending_window_mode();
        let pending_size = intro.take_pending_window_size();
        let pending_fps_cap = intro.take_pending_fps_cap();
        let pending_audio = intro.take_pending_audio_mixer();
        let pending_presenter = intro.take_pending_presenter_update();
        let pending_controller = intro.take_pending_controller_config();
        if let Some(mode) = pending_mode {
            self.apply_window_mode(mode);
        }
        if let Some(window_size) = pending_size {
            self.apply_window_size(window_size);
        }
        if let Some(fps_cap) = pending_fps_cap {
            self.apply_fps_cap(fps_cap);
        }
        if let Some(mixer) = pending_audio {
            self.apply_audio_mixer(mixer);
        }
        if let Some(config) = pending_controller {
            self.render_settings.controller_enabled = config.enabled;
            self.render_settings.controller_cursor_speed = config.cursor_speed;
            self.render_settings.controller_camera_speed = config.camera_speed;
            self.render_settings.controller_magnetism = config.magnetism;
            self.gamepad.set_config(config);
        }
        if let Some(update) = pending_presenter {
            let mut effective_msaa = None;
            let mut window_px = [0, 0];
            if let Some(presenter) = &mut self.presenter {
                if let Some(layout) = update.frame_layout {
                    presenter.set_frame_layout(layout);
                    self.render_settings.frame_layout = layout;
                }
                if let Some(filter) = update.present_filter {
                    presenter.set_present_filter(filter);
                    self.render_settings.present_filter = filter;
                }
                if let Some(msaa) = update.msaa {
                    self.render_settings.msaa = msaa;
                    effective_msaa = Some(presenter.set_msaa(msaa));
                }
                let current = presenter.window.inner_size();
                window_px = [current.width, current.height];
            }
            if let (Some(intro), Some(presenter)) = (&mut self.intro, &self.presenter) {
                if let Err(error) = intro.finish_live_graphics_update(
                    presenter,
                    window_px,
                    update.frame_layout,
                    effective_msaa,
                    update.present_filter.is_some(),
                    update.reprepare_scenes,
                ) {
                    eprintln!("Graphics: live settings update failed: {error}");
                }
                self.next_redraw = Instant::now();
                presenter.window.request_redraw();
            }
        }
    }
    fn poll_gamepad(&mut self, event_loop: &ActiveEventLoop) {
        let focused = self.window_focus == Some(true);
        let hovering_interactive = self
            .intro
            .as_ref()
            .is_some_and(crate::intro::Intro::controller_hovering_interactive);
        let allow_right_stick_scroll = self
            .intro
            .as_ref()
            .is_none_or(crate::intro::Intro::controller_allow_right_stick_scroll);
        let actions = self.gamepad.poll(
            Instant::now(),
            focused,
            hovering_interactive,
            allow_right_stick_scroll,
        );
        let device_name = self.gamepad.device_name().map(str::to_owned);
        let active = self.gamepad.active();
        let cursor = self.gamepad.cursor();

        if self.intro.is_none() {
            if self.stage < 3 && (actions.a_pressed || actions.b_pressed || actions.start_pressed) {
                self.advance(boot_input::Event::Click);
            }
            return;
        }
        if let (Some(intro), Some(presenter)) = (&mut self.intro, &self.presenter) {
            match intro.apply_gamepad_frame(
                presenter,
                &actions,
                cursor,
                device_name.as_deref(),
                active,
            ) {
                Ok((snapped, menu_click)) => {
                    if let Some(pos) = snapped {
                        self.gamepad.set_cursor(pos);
                    }
                    if menu_click {
                        self.menu_click_pending = true;
                    }
                }
                Err(error) => {
                    self.failure = Some(error);
                    event_loop.exit();
                    return;
                }
            }
        }
        self.drain_intro_pending_updates();
    }
    fn wanted_window_size(&self) -> WantedSize {
        match self.window_size {
            Some((width, height)) => WantedSize::Physical(width, height),
            None => DEFAULT_WINDOW,
        }
    }
    fn apply_window_size(&mut self, window_size: Option<(u32, u32)>) {
        self.window_size = window_size;
        self.render_settings.window_size = window_size;
        let Some(presenter) = &self.presenter else {
            return;
        };
        let window = &presenter.window;
        if window.fullscreen().is_some() {
            // Keep the new preference for when the user returns to windowed mode.
            self.saved_windowed = None;
            return;
        }
        match self.wanted_window_size() {
            WantedSize::Physical(width, height) => {
                let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(width, height));
            }
            WantedSize::Logical(width, height) => {
                let _ = window.request_inner_size(winit::dpi::LogicalSize::new(width, height));
            }
        }
        self.next_redraw = Instant::now();
        window.request_redraw();
    }
    fn apply_window_mode(&mut self, mode: crate::render_settings::WindowMode) {
        self.render_settings.window_mode = mode;
        let Some(presenter) = &self.presenter else {
            return;
        };
        let want_borderless = mode == crate::render_settings::WindowMode::Borderless;
        let is_borderless = presenter.window.fullscreen().is_some();
        if want_borderless != is_borderless {
            self.toggle_fullscreen();
        }
    }
    fn toggle_fullscreen(&mut self) {
        let Some(presenter) = &self.presenter else {
            return;
        };
        let window = &presenter.window;
        let was_fullscreen = window.fullscreen().is_some();
        if was_fullscreen {
            let saved = self.saved_windowed.take();
            window.set_fullscreen(None);
            // macOS animates out of its fullscreen Space and restores the
            // prior frame itself; Linux and Windows restore explicitly.
            #[cfg(not(target_os = "macos"))]
            openmt_frontend::window_placement::restore_window(
                window,
                saved,
                self.wanted_window_size(),
            );
            #[cfg(target_os = "macos")]
            let _ = saved;
        } else {
            self.saved_windowed = capture_windowed_bounds(window);
            window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
        self.next_redraw = Instant::now();
        window.request_redraw();
        // F11 and Alt+Enter change the window outside the Engine Settings
        // panel, which must show and save what the window now is.
        let mode = mode_after_fullscreen_toggle(was_fullscreen);
        self.render_settings.window_mode = mode;
        if let Some(intro) = &mut self.intro {
            intro.sync_window_mode(mode);
        }
    }
    fn play_menu_light_click(&mut self) {
        if let Some(process) = &self.process_frontend
            && let Some(mixer) = self.audio_bus.combined_mixer()
        {
            menu_light_click(&process.borrow().audio, mixer, &self.assets.ui_light_click);
        }
    }
    fn update_intro_music(&mut self) {
        let Some(process) = self.process_frontend.clone() else {
            return;
        };
        if self
            .intro
            .as_mut()
            .is_some_and(|intro| std::mem::take(&mut intro.restart_intro_music))
        {
            if let Err(error) = process.borrow_mut().stop_menu() {
                self.failure = Some(error);
                return;
            }
            self.intro_music_loading = None;
            self.intro_music_token = None;
            self.intro_music_attempted = false;
            self.intro_music_playing = false;
        }
        if self.intro.as_ref().is_some_and(|intro| intro.inspecting()) {
            self.intro_music_loading = None;
            self.intro_music_token = None;
            self.intro_music_attempted = false;
            self.intro_music_playing = false;
            return;
        }
        if process.borrow().phase != crate::intro::process_frontend::Phase::Menu
            || self
                .intro
                .as_ref()
                .is_some_and(|intro| intro.focus_pending())
        {
            return;
        }
        if !self.intro_music_attempted {
            match process.borrow_mut().menu_token() {
                Ok(token) => self.intro_music_token = Some(token),
                Err(error) => {
                    self.failure = Some(error);
                    return;
                }
            }
            self.intro_music_loading = Some(load_intro_music(
                self.intro_music_decoder.clone(),
                self.intro_music_path.clone(),
                self.decoder_cancel.clone(),
            ));
            self.intro_music_attempted = true;
        }
        let Some(loading) = &self.intro_music_loading else {
            return;
        };
        if self.audio_bus.output_pending() {
            return;
        }
        match loading.try_recv() {
            Ok(Ok(samples)) => {
                self.intro_music_loading = None;
                let Some(token) = self.intro_music_token.take() else {
                    self.failure = Some("Menu decode lost generation token".into());
                    return;
                };
                if !token.is_current() {
                    return;
                }
                if let Some(mixer) = self.audio_bus.combined_mixer() {
                    match process.borrow_mut().attach_menu(mixer, token, samples) {
                        Ok(()) => {
                            self.intro_music_playing = true;
                            eprintln!("Audio: original intro music started");
                        }
                        Err(error) => self.failure = Some(error),
                    }
                } else {
                    eprintln!("Audio output unavailable; logical frontend remains active");
                }
            }
            Ok(Err(error)) => {
                self.intro_music_loading = None;
                self.intro_music_token = None;
                eprintln!("Intro music unavailable: {error}");
                if let Some(intro) = &self.intro {
                    record_music_failure(&intro.capabilities(), &error);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.intro_music_loading = None;
                self.intro_music_token = None;
                eprintln!("Intro music decoder disconnected");
                if let Some(intro) = &self.intro {
                    openmt2001::media_decoder::record_unavailable(
                        &intro.capabilities(),
                        "The optional music decoder stopped.",
                    );
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }
    /// Called at window-event entry, redraw and minimized wake. Prefix service
    /// is nonblocking; only typed physical projections may follow a receipt.
    fn service_process_input(&mut self) -> Result<(), String> {
        if let Some(intro) = &mut self.intro {
            intro.service_focus().map_err(physical_input::fatal)?;
        }
        self.drain_physical().map(|_| ())
    }
    fn drain_physical(&mut self) -> Result<bool, String> {
        let samples = self
            .process_frontend
            .as_ref()
            .map(|p| p.borrow_mut().take_samples())
            .unwrap_or_default();
        // A modal that just opened has taken input from the game: let go of
        // the desktop quit keys and the left button held before it appeared.
        let modal = self
            .intro
            .as_ref()
            .is_some_and(crate::intro::Intro::engine_modal_open);
        if modal && !self.input_modal {
            apply_desktop_sample(
                &mut self.desktop_keys,
                &mut self.participant_left,
                crate::intro::process_frontend::PhysicalSample::Unfocus,
            );
        }
        self.input_modal = modal;
        self.physical_input_diagnostics.drain(
            samples,
            |sample| {
                // Engine Settings and file notices own the keyboard and mouse.
                // New presses and motion never reach the game underneath;
                // releases and focus loss still do, so nothing can stick.
                if self
                    .intro
                    .as_ref()
                    .is_some_and(|intro| intro.modal_drops_sample(sample))
                {
                    return Ok(false);
                }
                if let Some(intro) = &mut self.intro {
                    intro.dialog_physical_sample(sample);
                }
                let fresh = apply_desktop_sample(
                    &mut self.desktop_keys,
                    &mut self.participant_left,
                    sample,
                );
                if let Some(intro) = &mut self.intro {
                    intro.camera_physical_sample(sample)?;
                }
                Ok(fresh)
            },
            |line| eprintln!("{line}"),
        )
    }
    /// Return immediately while the movie worker is pending; the caller draws
    /// the loading image and keeps close/skip input active.
    fn poll_splash(&mut self) -> bool {
        let Some(loading) = &self.splash_loading else {
            return false;
        };
        let decoded = match loading.receiver.try_recv() {
            Ok(decoded) => decoded,
            Err(std::sync::mpsc::TryRecvError::Empty) => return true,
            Err(error) => Err(error.to_string()),
        };
        self.splash_loading.take();
        match decoded {
            Ok((movie, audio)) => {
                self.assets.movie = movie;
                self.assets.audio = audio;
                self.since = Instant::now();
                self.update_movie_audio();
            }
            Err(error) => {
                eprintln!("Publisher movie skipped: {error}");
                self.assets.decoder_notice =
                    Some("FFmpeg is missing or couldn't decode this media.".into());
                self.menu_onload = true;
                self.stage = 3;
                self.since = Instant::now();
            }
        }
        false
    }
    fn advance(&mut self, event: boot_input::Event) {
        let next = boot_input::skip_absent_notice(
            boot_input::next(self.stage, event),
            self.assets.warning.is_some(),
        );
        if next == self.stage {
            return;
        }
        if self.stage == 0 {
            self.splash_loading.take();
            // Leaving the movie early or at its end: silence it and let go of
            // its frames and sound.
            if let Some(sink) = self.movie_sink.take() {
                sink.stop();
            }
            self.assets.audio = Vec::new();
            self.assets.movie = Vec::new();
        }
        self.stage = next;
        self.since = Instant::now();
        eprintln!(
            "Boot stage: {}",
            [
                "Infogrames movie",
                "DeepRed",
                "USA legal notice",
                "Loading original 3D intro"
            ][self.stage]
        );
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.presenter.is_some() {
            return;
        }
        let attributes =
            Window::default_attributes().with_title(openmt_frontend::build_info::window_title());
        #[cfg(target_os = "linux")]
        let attributes = {
            use winit::platform::{
                wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11,
            };
            let attributes =
                WindowAttributesExtX11::with_name(attributes, "openmt2001", "openmt2001");
            WindowAttributesExtWayland::with_name(attributes, "openmt2001", "openmt2001")
        };
        let wanted = self.wanted_window_size();
        let borderless =
            self.render_settings.window_mode == crate::render_settings::WindowMode::Borderless;
        // Where the system names the usable area (Windows) the window is made
        // hidden, then fitted into that area and centred. Elsewhere it opens
        // exactly as the wanted size says, where the system puts it, unless
        // the monitor is smaller than that size.
        let fit_after_creation = cfg!(windows) && !borderless;
        let shrunk = if cfg!(windows) || borderless {
            None
        } else {
            event_loop
                .primary_monitor()
                .or_else(|| event_loop.available_monitors().next())
                .and_then(|monitor| shrunk_to_monitor(wanted, &monitor))
        };
        let attributes = match (shrunk, wanted) {
            (Some((width, height)), _) | (None, WantedSize::Physical(width, height)) => {
                attributes.with_inner_size(winit::dpi::PhysicalSize::new(width, height))
            }
            (None, WantedSize::Logical(width, height)) => attributes.with_inner_size(
                winit::dpi::LogicalSize::new(f64::from(width), f64::from(height)),
            ),
        };
        let attributes = if borderless {
            attributes.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)))
        } else if fit_after_creation {
            // Hidden until fitted, so it never shows at a size that runs off
            // the edge.
            attributes.with_visible(false)
        } else {
            attributes
        };
        let result = (|| -> Result<Presenter, Error> {
            let window = Arc::new(event_loop.create_window(attributes)?);
            if fit_after_creation {
                fit_window(&window, wanted);
                window.set_visible(true);
            }
            #[cfg(target_os = "macos")]
            {
                // After native setup prompts (CFUserNotification / rfd) or the
                // child progress window, AppKit can leave the parent app
                // inactive or hide/order-back the newly created game window.
                // Explicitly unminimize, show, and activate the window now that
                // it exists.
                window.set_minimized(false);
                window.set_visible(true);
                window.focus_window();
            }
            pollster::block_on(Presenter::with_settings(window, &self.render_settings))
        })();
        match result {
            Ok(p) => {
                #[cfg(target_os = "macos")]
                p.window.focus_window();
                self.window_focus = Some(p.window.has_focus());
                self.scale_factor =
                    window_ux::valid_scale_factor(p.window.scale_factor()).unwrap_or(1.0);
                self.presenter = Some(p);
                self.since = Instant::now();
                self.launched = self.since;
                if self.stage == 0 {
                    self.update_movie_audio();
                    eprintln!("Boot stage: Infogrames movie");
                }
            }
            Err(e) => {
                self.failure = Some(e.to_string());
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        if self
            .presenter
            .as_ref()
            .is_none_or(|p| p.window.id() != window)
        {
            return;
        }
        let _stage = openmt2001::stall_stage!("winit window event");
        match &event {
            WindowEvent::Focused(focused) => openmt2001::stall::focused(*focused),
            WindowEvent::Occluded(hidden) => openmt2001::stall::hidden(*hidden),
            WindowEvent::Resized(size) => {
                openmt2001::stall::zero_size(size.width == 0 || size.height == 0)
            }
            _ => {}
        }
        let redraw = matches!(&event, WindowEvent::RedrawRequested);
        // All early returns are confined to the inner dispatcher. Actual menu
        // edits/profile identity changes commit before the next event's prefix.
        self.window_event_inner(event_loop, window, event);
        if let Some(intro) = &mut self.intro
            && let Err(error) = intro.commit_menu_settings()
        {
            self.failure = Some(error);
            event_loop.exit();
            return;
        }
        if std::mem::take(&mut self.menu_click_pending) && self.failure.is_none() {
            self.pending_click_sounds += 1;
        }
        if self.pending_click_sounds != 0 && !self.audio_bus.output_pending() {
            for _ in 0..std::mem::take(&mut self.pending_click_sounds) {
                self.play_menu_light_click();
            }
        }
        if redraw && self.stage == 0 {
            self.update_movie_audio();
        }
        if redraw && self.stage == 3 && self.failure.is_none() {
            self.update_intro_music();
        }
    }
    /// Raw relative mouse motion drives the camera, as the original's polled
    /// DirectInput mouse does (0x4e51c0). The mouse is foreground-only
    /// (cooperative level 6 at 0x4e4a10), so motion counts only while the city
    /// window has focus; focus loss clears what is pending.
    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _device: DeviceId,
        event: DeviceEvent,
    ) {
        if self.failure.is_some() || self.window_focus != Some(true) {
            return;
        }
        let Some(sample) =
            crate::intro::process_frontend::PhysicalSample::from_device_event(&event)
        else {
            return;
        };
        let Some(window) = self.presenter.as_ref().map(|p| p.window.id()) else {
            return;
        };
        if let Err(error) = self.service_process_input() {
            self.failure = Some(error);
            event_loop.exit();
            return;
        }
        if let Some(intro) = &mut self.intro
            && let Err(error) = intro.physical_sample(window, sample)
        {
            self.failure = Some(physical_input::fatal(error));
            event_loop.exit();
            return;
        }
        if let Err(error) = self.drain_physical() {
            self.failure = Some(error);
            event_loop.exit();
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let _stage = openmt2001::stall_stage!("winit event-loop wait");
        self.about_to_wait_inner(event_loop);
    }
}
impl App {
    fn window_event_inner(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        event: WindowEvent,
    ) {
        let _notice_scope = self
            .intro
            .as_ref()
            .map(|intro| intro.capabilities().enter());
        if let Err(error) = self.service_process_input() {
            self.failure = Some(error);
            event_loop.exit();
            return;
        }
        if let Some(presenter) = &self.presenter {
            match &event {
                WindowEvent::CursorMoved { position, .. } => {
                    let moved_enough = self.last_real_mouse.is_none_or(|prev| {
                        (position.x - prev[0]).hypot(position.y - prev[1]) > 1.5
                    });
                    if moved_enough || !self.gamepad.active() {
                        self.last_real_mouse = Some([position.x, position.y]);
                        let size = presenter.window.inner_size();
                        let logical = menu_pointer(
                            [position.x, position.y],
                            [size.width, size.height],
                            self.render_settings.frame_layout,
                        );
                        self.gamepad.notify_mouse_activity(logical);
                        let dev = self.gamepad.device_name().map(str::to_owned);
                        if let Some(intro) = &mut self.intro {
                            intro.set_controller_status(dev.as_deref(), false);
                        }
                        presenter.cursor_pointer.set(Some([position.x, position.y]));
                    } else {
                        return;
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    if self.gamepad.active() {
                        return;
                    }
                    presenter.cursor_pointer.set(None);
                    presenter.window.set_cursor_visible(true);
                    presenter
                        .window
                        .set_cursor(winit::window::CursorIcon::Default);
                    self.cursor_mode = None;
                }
                WindowEvent::Focused(false) => {
                    self.gamepad.clear_held();
                    let dev = self.gamepad.device_name().map(str::to_owned);
                    if let Some(intro) = &mut self.intro {
                        intro.set_controller_status(dev.as_deref(), false);
                    }
                    presenter.window.set_cursor_visible(true);
                    presenter
                        .window
                        .set_cursor(winit::window::CursorIcon::Default);
                    self.cursor_mode = None;
                }
                _ => {}
            }
        }
        if let WindowEvent::KeyboardInput {
            event: key_ev,
            is_synthetic: false,
            ..
        } = &event
            && key_ev.state == ElementState::Pressed
        {
            self.gamepad.notify_keyboard_activity();
            let dev = self.gamepad.device_name().map(str::to_owned);
            if let Some(intro) = &mut self.intro {
                intro.set_controller_status(dev.as_deref(), false);
            }
        }
        // Process focus and modifier state are observed even during loading and
        // before every inspection/modal early return. Sending never waits for
        // worker effects.
        match &event {
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(focused) => {
                self.window_focus = Some(*focused);
                if !*focused {
                    self.modifiers = ModifiersState::empty();
                    self.scroll.reset();
                }
                self.sync_movie_audio_focus();
                if let Some(intro) = &mut self.intro
                    && let Err(error) = intro.window_focus(*focused)
                {
                    self.failure = Some(physical_input::fatal(error));
                    event_loop.exit();
                    return;
                }
            }
            WindowEvent::Occluded(false) => {
                self.next_redraw = Instant::now();
            }
            _ => {}
        }
        if matches!(&event, WindowEvent::RedrawRequested)
            && (self.intro.is_none() || self.presenter.as_ref().is_some_and(Presenter::idle))
        {
            self.next_redraw = Instant::now() + FRAME_INTERVAL;
        }
        if window_ux::is_fullscreen_toggle(&event, self.modifiers) {
            self.toggle_fullscreen();
            return;
        }
        let participant_down = if let Some(sample) =
            crate::intro::process_frontend::PhysicalSample::from_event(&event)
        {
            if let Some(intro) = &mut self.intro
                && let Err(error) = intro.physical_sample(window, sample)
            {
                self.failure = Some(physical_input::fatal(error));
                event_loop.exit();
                return;
            }
            match self.drain_physical() {
                Ok(fresh) => fresh,
                Err(error) => {
                    self.failure = Some(error);
                    event_loop.exit();
                    return;
                }
            }
        } else {
            false
        };
        if let Some(menu) = self.intro.as_mut().and_then(|i| i.menu.as_mut()) {
            menu.desktop_right_button(self.desktop_keys.right());
        }
        let city_key_admitted = match (&event, &mut self.intro) {
            (
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                },
                Some(intro),
            ) => match event.logical_key {
                Key::Named(key) => intro.admit_city_key(
                    key,
                    event.state == ElementState::Pressed,
                    event.repeat,
                    *is_synthetic,
                ),
                _ => true,
            },
            _ => true,
        };
        if let Some(intro) = &mut self.intro
            && !intro.any_text_focused()
            && crate::screenshot_toast::is_f12_screenshot_key(&event, self.modifiers)
        {
            intro.queue_screenshot();
            return;
        }
        if let (Some(intro), Some(presenter)) = (&mut self.intro, &self.presenter) {
            let size = presenter.window.inner_size();
            let handled = intro.engine_settings_event(
                presenter,
                &event,
                [size.width, size.height],
                self.modifiers,
            );
            self.drain_intro_pending_updates();
            if handled {
                return;
            }
        }
        if let Some(intro) = &mut self.intro
            && intro.inspecting()
        {
            match &event {
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                } => {
                    match inspection_key_route(
                        &event.logical_key,
                        event.state,
                        self.modifiers,
                        intro.text_focused(),
                        *is_synthetic,
                    ) {
                        Some(InspectionKey::Named(key)) => {
                            if let Err(e) = intro.inspection_keyboard(
                                key,
                                event.state == ElementState::Pressed,
                                city_key_admitted,
                            ) {
                                self.failure = Some(e);
                                event_loop.exit();
                            }
                        }
                        Some(InspectionKey::Text(text)) => intro.inspection_text(text),
                        None => (),
                    }
                    return;
                }
                WindowEvent::Focused(false) => intro.inspection_unfocus(),
                WindowEvent::CursorMoved { position, .. } => {
                    if let Some(presenter) = &self.presenter {
                        let size = presenter.window.inner_size();
                        intro
                            .inspection_cursor([position.x, position.y], [size.width, size.height]);
                    }
                    return;
                }
                WindowEvent::MouseInput { button, state, .. } => {
                    intro.inspection_mouse(*button, *state == ElementState::Pressed);
                    return;
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let steps = self.scroll.steps(*delta, self.scale_factor);
                    each_scroll_step(steps, |step| intro.inspection_scroll(step));
                    return;
                }
                _ => (),
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Some(intro) = &self.intro {
                    if let Err(error) = intro
                        .request_process_exit(crate::live_host::process_runtime::QuitWriter::Window)
                    {
                        self.failure = Some(error);
                    }
                    match intro.process_exit_ready() {
                        Ok(true) => event_loop.exit(),
                        Ok(false) => {}
                        Err(error) => {
                            self.failure = Some(error);
                            event_loop.exit();
                        }
                    }
                } else {
                    event_loop.exit();
                }
            }
            WindowEvent::Focused(false) => {
                self.held_skip.clear();
                if let Some(menu) = self.intro.as_mut().and_then(|intro| intro.menu.as_mut()) {
                    menu.cancel_input();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Released => {
                if let Key::Named(key) = event.logical_key {
                    self.held_skip.key(key, false);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // An authentic quit ignores logical menu navigation/text.
                // Its physical edges are consumed on the next UI event1 tick.
                if self.stage == 3
                    && self
                        .intro
                        .as_ref()
                        .and_then(|intro| intro.menu.as_ref())
                        .is_some_and(|menu| menu.desktop_input_blocked())
                {
                    return;
                }
                let control = self.modifiers.control_key() || self.modifiers.super_key();
                if self.stage == 3
                    && let Some(menu) = self.intro.as_mut().and_then(|intro| intro.menu.as_mut())
                {
                    menu.key(&event.logical_key, control, event.repeat);
                } else if !event.repeat
                    && let Key::Named(key) = event.logical_key
                {
                    if self.intro.is_none() {
                        self.held_skip.key(key, true);
                    }
                    match boot_input::route_key(self.stage, self.intro.is_some(), key) {
                        boot_input::KeyRoute::IntroSkip => {
                            if let Some(intro) = &mut self.intro {
                                intro.skip_opening(key);
                            }
                        }
                        boot_input::KeyRoute::Advance => self.advance(boot_input::Event::Key(key)),
                        boot_input::KeyRoute::Ignore => (),
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let mut light_click = false;
                if let (Some(intro), Some(p)) = (&mut self.intro, &self.presenter)
                    && let Some(menu) = &mut intro.menu
                    && (menu.pending.is_none() || menu.desktop_quit_active())
                {
                    let size = p.window.inner_size();
                    if let Some(point) = menu_pointer(
                        [position.x, position.y],
                        [size.width, size.height],
                        self.render_settings.frame_layout,
                    ) {
                        menu.pointer(point);
                        light_click = menu.light_click_on_held_entry();
                    } else if self
                        .render_settings
                        .frame_layout
                        .preserves_ui_aspect_over_world()
                    {
                        // Clear the previous hover before a click in the world margin.
                        menu.pointer([-1.; 2]);
                        light_click = menu.light_click_on_held_entry();
                    }
                }
                if light_click {
                    self.menu_click_pending = true;
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let mut light_click = false;
                if let Some(intro) = &mut self.intro {
                    if let Some(menu) = &mut intro.menu {
                        light_click =
                            route_menu_left(menu, state == ElementState::Pressed, participant_down);
                    } else if state == ElementState::Pressed {
                        intro.skip_opening(NamedKey::Enter);
                    }
                } else {
                    self.held_skip
                        .button(MouseButton::Left, state == ElementState::Pressed);
                    if state == ElementState::Pressed {
                        self.advance(boot_input::Event::Click);
                    }
                }
                if light_click {
                    self.menu_click_pending = true;
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } if self.intro.is_none() => self
                .held_skip
                .button(MouseButton::Right, state == ElementState::Pressed),
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = self.scroll.steps(delta, self.scale_factor);
                if let Some(intro) = &mut self.intro
                    && let Some(menu) = &mut intro.menu
                {
                    each_scroll_step(steps, |step| menu.scroll(step));
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(p) = &mut self.presenter {
                    p.resize(size.width, size.height);
                    if let Some(intro) = &mut self.intro {
                        intro.resize(p, [size.width, size.height]);
                    }
                    if size.width > 0 && size.height > 0 {
                        self.next_redraw = Instant::now();
                        p.window.request_redraw();
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(new_scale) = window_ux::valid_scale_factor(scale_factor) {
                    let old_scale = self.scale_factor;
                    self.scale_factor = new_scale;
                    if let Some(p) = &mut self.presenter {
                        let pointer = window_ux::rescale_cursor_pointer(
                            p.cursor_pointer.get(),
                            old_scale,
                            new_scale,
                        );
                        p.cursor_pointer.set(pointer);
                        self.cursor_mode = None;
                        let size = p.window.inner_size();
                        p.resize(size.width, size.height);
                        if let Some(intro) = &mut self.intro {
                            intro.resize(p, [size.width, size.height]);
                        }
                        self.next_redraw = Instant::now();
                        p.window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.poll_gamepad(event_loop);
                if self.failure.is_some() {
                    return;
                }
                if self.stage == 0 && self.poll_splash() {
                    let image = &self.assets.loading;
                    if let Some(presenter) = &mut self.presenter
                        && let Err(error) = presenter.draw(image.width, image.height, &image.bytes)
                    {
                        self.failure = Some(error.to_string());
                        event_loop.exit();
                    }
                    return;
                }
                if self.stage == 3 {
                    if self.intro.is_none() {
                        match self.intro_loading.try_recv() {
                            Ok(Ok(mut assets)) => {
                                if let Some(reason) = self.assets.decoder_notice.take() {
                                    assets.record_decoder_issue(&reason);
                                }
                                self.cursors = assets.hardware_cursors.take().map(|images| {
                                    crate::cursor::Cursors::new(
                                        images,
                                        self.render_settings.ui_filter,
                                    )
                                });
                                let result = crate::intro::Intro::new_with_engine_store(
                                    self.presenter.as_ref().unwrap(),
                                    assets,
                                    self.texture_override_directory.clone(),
                                    &self.render_settings,
                                    &self.engine_store,
                                );
                                match result {
                                    Ok(mut intro) => {
                                        // A skip key or button still held now skips the
                                        // intro, as in the original; taps made while it
                                        // loaded are gone.
                                        if self.menu_onload || self.held_skip.any() {
                                            intro.open_menu();
                                        }
                                        self.held_skip.clear();
                                        if let Some(options) = self.multiplayer_launch.take() {
                                            intro.launch_multiplayer(options);
                                        }
                                        if let Err(error) = intro.birth_process_frontend(
                                            self.presenter.as_ref().unwrap().window.id(),
                                        ) {
                                            self.failure = Some(error);
                                            event_loop.exit();
                                            return;
                                        }
                                        self.process_frontend = intro.process_frontend.clone();
                                        self.window_focus = Some(
                                            self.presenter.as_ref().unwrap().window.has_focus(),
                                        );
                                        if let Some(focused) = self.window_focus {
                                            // Initial observation only; the
                                            // Session attachment occurs later.
                                            if let Err(error) = intro.window_focus(focused) {
                                                self.failure = Some(error);
                                                event_loop.exit();
                                                return;
                                            }
                                        }
                                        self.intro = Some(intro);
                                        self.presenter
                                            .as_ref()
                                            .unwrap()
                                            .reset_presentation_profile();
                                        eprintln!("Boot stage: original 3D intro");
                                    }
                                    Err(e) => {
                                        self.failure = Some(e);
                                        event_loop.exit();
                                        return;
                                    }
                                }
                            }
                            Ok(Err(e)) => {
                                self.failure =
                                    Some(source_load_failure(e, self.repair_source_on_failure));
                                event_loop.exit();
                                return;
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => (),
                            Err(e) => {
                                self.failure =
                                    Some(source_load_failure(e, self.repair_source_on_failure));
                                event_loop.exit();
                                return;
                            }
                        }
                    }
                    if let Err(error) = self.service_process_input() {
                        self.failure = Some(error);
                        event_loop.exit();
                        return;
                    }
                    // Keep the in-city dialog/menu path at its existing cadence.
                    // Pre-city event1 is serviced by the timer in about_to_wait,
                    // even when the window cannot redraw.
                    if self.intro.as_ref().is_some_and(|intro| intro.inspecting())
                        && let Err(error) = self.deliver_menu_event1(false)
                    {
                        self.failure = Some(error);
                        event_loop.exit();
                        return;
                    }
                    if let Some(intro) = &self.intro {
                        match intro.process_exit_ready() {
                            Ok(true) => {
                                event_loop.exit();
                                return;
                            }
                            Ok(false) => {}
                            Err(error) => {
                                self.failure = Some(error);
                                event_loop.exit();
                                return;
                            }
                        }
                    }
                    if let Some(intro) = &mut self.intro {
                        if let Some(profile) = &self.presenter.as_ref().unwrap().frame_profile {
                            profile.begin_frame();
                        }
                        let draw_started = self.frame_profile.as_ref().map(|_| Instant::now());
                        if let Err(e) = intro.draw(self.presenter.as_ref().unwrap()) {
                            self.failure = Some(e);
                            event_loop.exit();
                        }
                        if let Some(profile) = &self.presenter.as_ref().unwrap().frame_profile {
                            profile.end_frame(intro.inspecting());
                        }
                        if let (Some(profile), Some(started)) =
                            (&mut self.frame_profile, draw_started)
                        {
                            profile.sample(
                                started.elapsed(),
                                intro.inspecting(),
                                self.presenter.as_ref().unwrap(),
                            );
                        }
                        let window = &self.presenter.as_ref().unwrap().window;
                        let size = window.inner_size();
                        let active_layout = intro.frame_layout();
                        let active_ui_filter = intro.ui_filter();
                        let rebuilt = match self.cursors.as_mut().map(|cursors| {
                            cursors.set_filter(active_ui_filter);
                            cursors.update(
                                event_loop,
                                [size.width, size.height],
                                true,
                                active_layout,
                                self.scale_factor,
                            )
                        }) {
                            Some(Ok(rebuilt)) => rebuilt,
                            // Custom cursor images are cosmetic: without them the
                            // system cursor is used and the game goes on.
                            Some(Err(e)) => {
                                eprintln!(
                                    "Cursor images unavailable ({e}); using the system cursor"
                                );
                                self.cursors = None;
                                false
                            }
                            None => false,
                        };
                        let pointer = self
                            .presenter
                            .as_ref()
                            .unwrap()
                            .cursor_pointer
                            .get()
                            .and_then(|point| {
                                crate::cursor::pointer(
                                    point,
                                    [size.width, size.height],
                                    active_layout,
                                )
                            });
                        let mode = crate::cursor::presentation(
                            intro.hardware_cursor(),
                            window.has_focus(),
                            pointer,
                            intro.inspection_cursor_kind(),
                        );
                        if rebuilt || self.cursor_mode != Some(mode) {
                            use crate::cursor::Presentation;
                            window.set_cursor_visible(!matches!(mode, Presentation::Software(_)));
                            match mode {
                                Presentation::Hardware(kind) => {
                                    if let Some(cursor) =
                                        self.cursors.as_ref().and_then(|c| c.get(kind))
                                    {
                                        window.set_cursor(cursor.clone());
                                    } else {
                                        window.set_cursor(winit::window::CursorIcon::Default);
                                    }
                                }
                                _ => window.set_cursor(winit::window::CursorIcon::Default),
                            }
                            self.cursor_mode = Some(mode);
                        }
                        intro.inspection_cursor_presented();
                        return;
                    }
                }
                let elapsed = self.since.elapsed().as_secs_f64();
                let movie_frames = self.assets.movie.len() / (320 * 240 * 4);
                let duration = [movie_frames as f64 / 25., 3., 6., f64::INFINITY][self.stage];
                if elapsed >= duration {
                    self.advance(boot_input::Event::Completed);
                }
                let (width, height, pixels) = if self.stage == 0 {
                    let frame =
                        ((self.since.elapsed().as_secs_f64() * 25.) as usize).min(movie_frames - 1);
                    (
                        320,
                        240,
                        &self.assets.movie[frame * 320 * 240 * 4..(frame + 1) * 320 * 240 * 4],
                    )
                } else {
                    let image = [
                        &self.assets.deepred,
                        self.assets.warning.as_ref().unwrap_or(&self.assets.loading),
                        &self.assets.loading,
                    ][self.stage - 1];
                    (image.width, image.height, image.bytes.as_slice())
                };
                if let Some(p) = &mut self.presenter
                    && let Err(e) = p.draw(width, height, pixels)
                {
                    self.failure = Some(e.to_string());
                    event_loop.exit();
                }
            }
            _ => (),
        }
    }
    fn about_to_wait_inner(&mut self, event_loop: &ActiveEventLoop) {
        // Some sites record a failure without leaving the loop (the menu music
        // ones); none may leave a frozen window behind.
        if self.failure.is_some() {
            event_loop.exit();
            return;
        }
        // Service pending UI-only prefixes even if no surface redraw is
        // available (for example, while minimized). Never wait on a worker.
        if let Err(error) = self.service_process_input() {
            self.failure = Some(error);
            event_loop.exit();
            return;
        }
        if let Some(intro) = &mut self.intro
            && let Err(error) = intro.service_worker_requests()
        {
            self.failure = Some(error);
            event_loop.exit();
            return;
        }
        if self
            .exit_after
            .is_some_and(|limit| self.launched.elapsed() >= limit)
        {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        if self.intro.as_ref().is_some_and(|intro| !intro.inspecting()) {
            let steps = match self.process_frontend.as_ref() {
                Some(process) => process.borrow_mut().menu_event1_steps(),
                None => Ok(0),
            };
            let result = steps.and_then(|steps| {
                for _ in 0..steps {
                    self.deliver_menu_event1(true)?;
                }
                Ok(())
            });
            if let Err(error) = result {
                self.failure = Some(error);
                event_loop.exit();
                return;
            }
            if let Some(intro) = &self.intro {
                match intro.process_exit_ready() {
                    Ok(true) => {
                        event_loop.exit();
                        return;
                    }
                    Ok(false) => {}
                    Err(error) => {
                        self.failure = Some(error);
                        event_loop.exit();
                        return;
                    }
                }
            }
            // Redraws stay display-paced below: 0x4e0590 presents the fractional
            // phase of the menu orbit, so a 50Hz cap would make it less smooth.
            // Drawing also polls the lobby, network launch and city loading, so
            // a hidden window must keep requesting frames.
        }
        let presenter_idle = self.presenter.as_ref().is_some_and(Presenter::idle);
        let pacing = window_ux::frame_pacing(
            self.intro.is_some(),
            presenter_idle,
            now,
            self.next_redraw,
            FRAME_INTERVAL,
            self.render_settings.fps_cap,
        );
        self.next_redraw = pacing.next_redraw;
        if pacing.request_redraw
            && let Some(p) = &self.presenter
        {
            p.window.request_redraw();
        }
        event_loop.set_control_flow(pacing.control_flow);
    }
}
pub(crate) enum CommandLine {
    Help,
    Version,
    DesktopEntry(crate::desktop_entry::Action),
    Run(Box<Options>),
}

pub(crate) struct Options {
    path_overrides: Vec<(String, PathBuf)>,
    setup: bool,
    setup_options: openmt2001::player_config::native::Options,
    ffmpeg: Option<PathBuf>,
    quality: Option<String>,
    save_root: Option<PathBuf>,
    profile_root: PathBuf,
    explicit_profile: bool,
    compatibility: crate::compatibility::Mode,
    offline_seed: Option<u32>,
    skip_splash: bool,
    menu_onload: bool,
    exit_after: Option<Duration>,
    window_size: Option<(u32, u32)>,
    window_mode: Option<String>,
    source_options: String,
    preset: Option<String>,
    render_overrides: Vec<String>,
    spatial_audio: bool,
    multiplayer_launch: crate::multiplayer_launch::Options,
}

pub(crate) const HELP: &str = "\
OpenMT2001 — open-source engine for Monopoly Tycoon (2001)

General:
  --version, -V                       Print engine version and build commit, then exit
  --help                              Show this help message
  --install-desktop-entry             Linux: add applications menu entry
  --uninstall-desktop-entry           Linux: remove applications menu entry

Setup & game files:
  --setup                             Re-open setup (or save when paired with --source)
  --source <folder|disc|disc.iso>     Prepare game files without interactive dialogs
  --patch <patch.exe>                 Overlay a supported patch into private storage (never executed)
  --data-dir <dir>                    Destination directory for extracted game data
  --locale <code>                     Choose a detected language (e.g. usa, gb, ger)
  --non-interactive                   Prepare/validate and exit without launching the game
  --assets <dir>                      Extracted game assets directory (parameters/, Standard/)
  --scene-root <dir>                  Scene directory (archive.bin, archive.DIR)
  --executable <mc.exe>               Original game executable (read as data only)
  --intro-map <intromap.lua>          Intro map script
  --language <dir>                    Language directory (e.g. language/usa)
  --profile-dir <dir>                 Override user profile & data directory
  --save-dir <dir>                    Additional directory to load saves from
  --ffmpeg <path>                     Path to FFmpeg binary (or set OPENMT2001_FFMPEG)

Display & audio:
  --preset <original|enhanced>        Temporary render preset for this launch
  --render <key=value>                Repeatable render override (e.g. frame_layout=widescreen)
  --window-mode <windowed|borderless> Temporary window mode (Alt+Enter or F11 toggles live)
  --window-size <WIDTHxHEIGHT>        Initial window size in physical pixels
  --intro-quality <low|medium|high>   Cap intro backdrop quality (default: uncapped)
  --no-3d                             Use non-3D fallback sound

Gameplay & multiplayer:
  --seed <u32|0xhex>                  Fixed RNG seed for offline fresh games
  --strict-v14                        Disable engine compatibility fixes (match original v1.4)
  --source-options <options>          Pass native debug/test options to the source parser
  -host [-sessionname <name>]         Open New Network Session directly
  -join <IP>                          Probe an IP and open Multiplayer with Host disabled
  --spectate [IP]                     Join a multiplayer lobby or live match as a spectator
  --password <password>               Lobby password (salted SHA-256 challenge/response)
  -port <1..65535>                    Multiplayer TCP port (default 2310; a host behind a home router must forward this port)

Startup shortcuts:
  --skip-splash                       Skip the opening splash movie
  --menu                              Jump straight to the main menu
  --exit-after <seconds>              Exit automatically after N seconds

In-game hotkeys:
  F10                 Engine Settings (Display, Controls & Sim, Audio)
  F3                  Toggle FPS / frame-time overlay
  F5 / F9             Quick-Save / Quick-Load (single-player)
  F8 / Alt+Shift+M    Mute / unmute all audio
  Alt+Enter / F11     Toggle borderless fullscreen
  Alt+M               Toggle Modern Camera (WASD pan, middle-drag orbit, wheel zoom)
  Shift+4             Cycle 8x / 16x Turbo Speed (when enabled in F10)
  F12 / Alt+F5        Save a PNG screenshot";

/// Parse without opening logs, game files, setup dialogs or an event loop.
pub(crate) fn parse_args(args: impl Iterator<Item = String>) -> Result<CommandLine, Error> {
    let mut path_overrides = Vec::new();
    let mut setup = false;
    let mut setup_options = openmt2001::player_config::native::Options::default();
    let mut ffmpeg = None;
    let mut quality = None;
    let mut save_root = None;
    let mut profile_root = crate::profile::default_directory();
    let mut explicit_profile = false;
    let mut offline_seed = None;
    let mut compatibility = crate::compatibility::Mode::default();
    let mut skip_splash = false;
    let mut menu_onload = false;
    let mut exit_after = None;
    let mut window_size = None;
    let mut window_mode = None;
    let mut source_options = String::new();
    let mut preset = None;
    let mut render_overrides = Vec::new();
    let mut spatial_audio = true;
    let mut multiplayer_launch = crate::multiplayer_launch::Options::default();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        if multiplayer_launch.consume(&arg, &mut args, |line| eprintln!("{line}")) {
            continue;
        }
        match arg.as_str() {
            "--assets" | "--scene-root" | "--executable" | "--intro-map" | "--language" => {
                let value = args
                    .next()
                    .ok_or_else(|| format!("{arg} requires a path"))?;
                path_overrides.push((arg, PathBuf::from(value)));
            }
            "--setup" => setup = true,
            "--source" | "--patch" | "--data-dir" => {
                let value = PathBuf::from(
                    args.next()
                        .ok_or_else(|| format!("{arg} requires a path"))?,
                );
                match arg.as_str() {
                    "--source" => setup_options.source = Some(value),
                    "--patch" => setup_options.patch = Some(value),
                    _ => setup_options.data_dir = Some(value),
                }
            }
            "--locale" => {
                setup_options.locale = Some(args.next().ok_or("--locale requires a language code")?)
            }
            "--non-interactive" => setup_options.non_interactive = true,
            "--intro-quality" => {
                quality = Some(
                    args.next()
                        .ok_or("--intro-quality requires low, medium or high")?,
                )
            }
            "--save-dir" => {
                save_root = Some(PathBuf::from(
                    args.next().ok_or("--save-dir requires a directory")?,
                ));
            }
            "--profile-dir" => {
                explicit_profile = true;
                profile_root = args
                    .next()
                    .ok_or("--profile-dir requires V2 user data directory")?
                    .into()
            }

            "--preset" => {
                preset = Some(
                    args.next()
                        .ok_or("--preset requires original or enhanced")?,
                );
            }
            "--render" => {
                render_overrides.push(args.next().ok_or("--render requires key=value")?);
            }
            "--no-3d" => spatial_audio = false,
            "--seed" => {
                let value = args
                    .next()
                    .ok_or("--seed requires a u32 decimal or 0x hex value")?;
                offline_seed = Some(if let Some(hex) = value.strip_prefix("0x") {
                    u32::from_str_radix(hex, 16)?
                } else {
                    value.parse::<u32>()?
                });
            }
            "--strict-v14" => compatibility = crate::compatibility::Mode::StrictV14,
            "--skip-splash" => skip_splash = true,
            "--menu" => {
                skip_splash = true;
                menu_onload = true;
            }
            "--source-options" => {
                source_options = args
                    .next()
                    .ok_or("--source-options requires the native option string")?;
            }

            "--ffmpeg" => {
                ffmpeg = Some(PathBuf::from(
                    args.next().ok_or("--ffmpeg requires executable path")?,
                ))
            }
            "--exit-after" => {
                exit_after = Some(Duration::try_from_secs_f64(
                    args.next()
                        .ok_or("--exit-after requires seconds")?
                        .parse()?,
                )?)
            }
            "--window-mode" => {
                let value = args
                    .next()
                    .ok_or("--window-mode requires windowed or borderless")?;
                window_mode = Some(value);
            }
            "--window-size" => {
                let value = args.next().ok_or("--window-size requires WIDTHxHEIGHT")?;
                window_size = Some(
                    value
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                        .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0)
                        .ok_or("--window-size requires WIDTHxHEIGHT, for example 1024x768")?,
                );
            }
            "--help" => return Ok(CommandLine::Help),
            "--version" | "-V" => return Ok(CommandLine::Version),
            "--install-desktop-entry" | "--uninstall-desktop-entry" => {
                return Ok(CommandLine::DesktopEntry(
                    if arg == "--install-desktop-entry" {
                        crate::desktop_entry::Action::Install
                    } else {
                        crate::desktop_entry::Action::Uninstall
                    },
                ));
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    if multiplayer_launch.mode.is_some() {
        skip_splash = true;
        menu_onload = true;
    }
    if let Some(quality) = quality.as_deref()
        && !matches!(quality, "low" | "medium" | "high")
    {
        return Err("intro quality must be low, medium or high".into());
    }
    Ok(CommandLine::Run(Box::new(Options {
        path_overrides,
        setup,
        setup_options,
        ffmpeg,
        quality,
        save_root,
        profile_root,
        explicit_profile,
        compatibility,
        offline_seed,
        skip_splash,
        menu_onload,
        exit_after,
        window_size,
        window_mode,
        source_options,
        preset,
        render_overrides,
        spatial_audio,
        multiplayer_launch,
    })))
}

pub fn run(
    launch: &mut openmt2001::player_config::native::Launch,
    options: Options,
) -> Result<(), Error> {
    let _watchdog = openmt2001::stall::start()?;
    let _diagnostic = openmt2001::stall::register("main/winit-render");
    let _stage = openmt2001::stall_stage!("winit event loop");
    let Options {
        path_overrides,
        setup,
        setup_options,
        ffmpeg,
        quality,
        save_root,
        profile_root,
        explicit_profile,
        compatibility,
        offline_seed,
        skip_splash,
        menu_onload,
        exit_after,
        mut window_size,
        window_mode,
        source_options,
        preset,
        render_overrides,
        spatial_audio,
        multiplayer_launch,
    } = options;
    let engine_store = crate::render_settings::storage::Store::for_launch(
        &profile_root,
        explicit_profile,
        &path_overrides,
        openmt2001::player_config::config_path,
    );
    let mut render_settings = engine_store.load();
    render_settings.apply_cli(preset.as_deref(), &render_overrides);
    if let Some(mode) = window_mode {
        match mode.as_str() {
            "windowed" => {
                render_settings.window_mode = crate::render_settings::WindowMode::Windowed
            }
            "borderless" => {
                render_settings.window_mode = crate::render_settings::WindowMode::Borderless
            }
            _ => return Err("--window-mode requires windowed or borderless".into()),
        }
    }
    window_size = window_size.or(render_settings.window_size);
    eprintln!("{}", render_settings.startup_line());
    eprintln!(
        "Hotkeys: {} Engine Settings | F3 FPS | F5/F9 Quick-Save/Load | F8 Mute | F12 Screenshot",
        crate::engine_settings_ui::SHORTCUT_LABEL
    );
    let texture_override_directory = Some(profile_root.join("texture-overrides"));
    let Some(openmt2001::player_config::GamePaths {
        assets: root,
        scene_root,
        executable,
        intro_map,
        language,
    }) = openmt2001::player_config::native::resolve_with_options(
        &path_overrides,
        setup,
        setup_options,
        launch,
    )?
    else {
        return Ok(());
    };
    openmt2001::durable_write::source_paths::check_profile(&profile_root)?;
    // Held until the process ends: a second game on this profile would
    // overwrite the first one's saves. If the lock cannot be taken for another
    // reason, play on and let the save paths report their own errors.
    let _instance = match openmt2001::instance_lock::acquire(&profile_root) {
        Ok(lock) => Some(lock),
        Err(error @ openmt2001::instance_lock::Error::AlreadyRunning) => return Err(error.into()),
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };
    openmt2001::player_startup::validate_paths(
        &root,
        &scene_root,
        &executable,
        &intro_map,
        &language,
    )?;
    let repair_source_on_failure =
        launch.show_fatal_dialog() && launch.next_launch_opens_setup() && path_overrides.is_empty();
    let ffmpeg = openmt2001::ffmpeg_path::resolve(ffmpeg);
    let mut assets = Assets::load(&root, &language)
        .map_err(|error| source_load_failure(error, repair_source_on_failure))?;
    // The saved Skip Startup Logos choice, or --render skip_splash=true.
    let skip_splash = skip_splash || render_settings.skip_splash;
    let splash_loading = if skip_splash {
        None
    } else {
        match SplashLoading::start(root.clone(), ffmpeg.clone()) {
            Ok(loading) => Some(loading),
            Err(error) => {
                eprintln!("Publisher movie skipped: {error}");
                assets.decoder_notice = Some("Couldn't start the movie decoder.".into());
                None
            }
        }
    };
    let skip_splash = skip_splash || splash_loading.is_none();
    let menu_onload = menu_onload || assets.decoder_notice.is_some();
    let decoder_cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = decoder_cancel.clone();
    let (done_sender, intro_worker_done) = std::sync::mpsc::channel();
    let music_path = root.content_join("Standard/sound/music/music_intro.wma");
    let music_decoder = ffmpeg.clone();
    let (intro_sender, intro_loading) = std::sync::mpsc::channel();
    let paths = crate::intro::Paths {
        offline_seed,
        compatibility,
        installer: root,
        ffmpeg,
        scene: scene_root,
        executable,
        map: intro_map,
        quality,
        language,
        save_root: save_root.unwrap_or_else(|| profile_root.join("saves")),
        profile_root,
    };
    std::thread::spawn(move || {
        openmt2001::media_decoder::cancellable(worker_cancel, || {
            let _ = intro_sender.stall_send(
                crate::intro::Assets::load_with_source_options(paths, &source_options).map(
                    |mut assets| {
                        assets.set_spatial_audio(spatial_audio);
                        assets
                    },
                ),
                openmt2001::stall_site!("channel send"),
            );
        });
        let _ = done_sender.send(());
    });
    let now = Instant::now();
    let audio_mixer = crate::audio_bus::AudioMixer::from_settings(&render_settings);
    let gamepad_config = crate::gamepad::Config {
        enabled: render_settings.controller_enabled,
        cursor_speed: render_settings.controller_cursor_speed,
        camera_speed: render_settings.controller_camera_speed,
        magnetism: render_settings.controller_magnetism,
    };
    let mut app = App {
        intro_loading,
        intro_worker_done,
        decoder_cancel,
        splash_loading,
        intro: None,
        cursors: None,
        cursor_mode: None,
        menu_onload,
        held_skip: Default::default(),
        multiplayer_launch: Some(multiplayer_launch),
        modifiers: ModifiersState::default(),
        assets,
        presenter: None,
        render_settings,
        engine_store,
        texture_override_directory,
        stage: if skip_splash { 3 } else { 0 },
        since: now,
        audio_bus: crate::audio_bus::Bus::new(),
        audio_mixer,
        movie_sink: None,
        process_frontend: None,
        intro_music_token: None,
        menu_click_pending: false,
        pending_click_sounds: 0,
        intro_music_loading: None,
        intro_music_playing: false,
        intro_music_attempted: false,
        intro_music_path: music_path,
        intro_music_decoder: music_decoder,
        failure: None,
        repair_source_on_failure,
        physical_input_diagnostics: Default::default(),
        exit_after,
        window_size,
        saved_windowed: None,
        scale_factor: 1.0,
        scroll: ScrollAccumulator::default(),
        launched: now,
        next_redraw: now,
        desktop_keys: Default::default(),
        participant_left: Default::default(),
        input_modal: false,
        window_focus: None,
        gamepad: crate::gamepad::GamepadController::new(gamepad_config),
        last_real_mouse: None,
        frame_profile: std::env::var_os("OPENMT2001_PROFILE_PACE").map(|_| FrameProfile {
            started: now,
            frames: 0,
            draw_time: Duration::ZERO,
            slowest: Duration::ZERO,
        }),
    };
    app.audio_bus.output_pending();
    let result = build_event_loop()?.run_app(&mut app);
    if let Some(profile) = app
        .presenter
        .as_ref()
        .and_then(|p| p.frame_profile.as_ref())
    {
        profile.finish();
    }
    result?;
    if let Some(error) = app.failure.take() {
        return Err(app.stopped(error));
    }
    Ok(())
}

impl App {
    /// The fatal end of a run. A city that was running gets one emergency save,
    /// and the player a message saying the game stopped, why, whether it was
    /// saved and where the log is. Stops before any city exists (loading and
    /// setup problems) keep their own wording.
    fn stopped(&mut self, error: String) -> Error {
        let Some(intro) = self.intro.as_ref().filter(|intro| intro.inspecting()) else {
            return error.into();
        };
        let rescue = intro.emergency_save();
        eprintln!("Fatal stop: {error}; emergency save: {rescue:?}");
        let stopped = crate::stop_report::Stopped::new(&error, rescue);
        let report = crate::stop_report::write_report(&stopped.to_string());
        stopped.with_report(report).into()
    }
}

fn build_event_loop() -> Result<EventLoop<()>, winit::error::EventLoopError> {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // Native setup prompts (CFUserNotification / rfd) initialize
        // NSApplication before the game event loop starts. Explicitly request
        // a Regular foreground app policy and activate ignoring other apps so
        // the game window opens focused in the foreground.
        let mut builder = EventLoop::builder();
        builder
            .with_activation_policy(ActivationPolicy::Regular)
            .with_activate_ignoring_other_apps(true);
        builder.build()
    }
    #[cfg(not(target_os = "macos"))]
    {
        EventLoop::new()
    }
}

#[cfg(test)]
mod participant_physical_input_tests {
    use super::*;
    fn left(down: bool) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            button: MouseButton::Left,
            state: if down {
                ElementState::Pressed
            } else {
                ElementState::Released
            },
        }
    }
    #[test]
    fn event_local_left_edges_survive_filtered_delivery_and_focus_loss() {
        let mut sample = ParticipantLeft::default();
        assert!(sample.sample(&left(true))); // event could be swallowed by inspection/pending
        assert!(!sample.sample(&WindowEvent::RedrawRequested));
        assert!(!sample.sample(&WindowEvent::Focused(true)));
        assert!(
            !sample.sample(&left(true)),
            "no repeat edge after nonmouse events"
        );
        assert!(!sample.sample(&left(false))); // release need not reach Menu
        assert!(
            sample.sample(&left(true)),
            "physical release restores next edge"
        );
        assert!(!sample.sample(&WindowEvent::Focused(false)));
        assert!(
            sample.sample(&left(true)),
            "missing OS release after focus loss is harmless"
        );
        assert!(!sample.sample(&left(false)));
        assert!(!sample.sample(&left(false)));
    }
}

pub(crate) fn apply_desktop_sample(
    keys: &mut crate::menu::desktop_quit::Keys,
    left: &mut ParticipantLeft,
    sample: crate::intro::process_frontend::PhysicalSample,
) -> bool {
    use crate::intro::process_frontend::PhysicalSample;
    match sample {
        PhysicalSample::Key { key, down, repeat } => keys.physical(key, down, repeat),
        PhysicalSample::SyntheticKey { key, down } => keys.physical(key, down, false),
        PhysicalSample::Button {
            button: MouseButton::Right,
            down,
        } => keys.mouse_right(down),
        PhysicalSample::Button {
            button: MouseButton::Left,
            down,
        } => {
            let fresh = down && !left.held;
            left.held = down;
            return fresh;
        }
        PhysicalSample::Unfocus => {
            keys.release_on_unfocus();
            left.held = false;
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod pointer_tests {
    use super::menu_pointer;
    #[test]
    fn frame_layout_aspect_ui_pointer_uses_the_centred_canvas() {
        use crate::render_settings::FrameLayout::Aspect;
        assert_eq!(
            menu_pointer([240., 540.], [1920, 1080], Aspect),
            Some([0., 240.])
        );
        assert_eq!(
            menu_pointer([1680., 540.], [1920, 1080], Aspect),
            Some([640., 240.])
        );
        assert_eq!(menu_pointer([100., 540.], [1920, 1080], Aspect), None);
    }
    #[test]
    fn frame_layout_widescreen_hud_and_world_pointers_across_16_10_16_9_21_9_and_4_3() {
        use crate::render_settings::FrameLayout::{Stretch, Widescreen};
        for (window, ui_left, ui_right, left_wing_x, right_wing_x) in [
            // 16:10 standard and Retina MacBook Pro
            ([1440, 900], 120., 1320., 40., 1400.),
            ([3024, 1964], 202., 2821., 80., 2950.),
            // 16:9
            ([1920, 1080], 240., 1680., 100., 1820.),
            ([2560, 1440], 320., 2240., 120., 2440.),
            // 21:9 ultrawide
            ([3440, 1440], 760., 2680., 200., 3240.),
        ] {
            let mid_y = window[1] as f64 * 0.5;
            assert_eq!(
                menu_pointer([ui_left, mid_y], window, Widescreen),
                Some([0., 240.]),
                "{window:?} left edge"
            );
            assert_eq!(
                menu_pointer([ui_right, mid_y], window, Widescreen),
                Some([640., 240.]),
                "{window:?} right edge"
            );
            assert_eq!(
                menu_pointer([left_wing_x, mid_y], window, Widescreen),
                None,
                "{window:?} left wing outside HUD"
            );
            assert_eq!(
                menu_pointer([right_wing_x, mid_y], window, Widescreen),
                None,
                "{window:?} right wing outside HUD"
            );
            assert_eq!(
                crate::intro::internal_pointer([left_wing_x, mid_y], window, Widescreen),
                None
            );
            assert_eq!(
                crate::intro::internal_pointer([right_wing_x, mid_y], window, Widescreen),
                None
            );
            assert_eq!(
                crate::intro::internal_pointer([ui_left, mid_y], window, Widescreen),
                Some([0, 480])
            );
            assert_eq!(
                crate::intro::internal_pointer([ui_right, mid_y], window, Widescreen),
                Some([1280, 480])
            );
            // World picking covers BOTH left and right widescreen wings accurately.
            for x in [left_wing_x, ui_left, window[0] as f64 * 0.5, right_wing_x] {
                assert_eq!(
                    crate::intro::world_pointer([x, mid_y], window, Widescreen),
                    crate::intro::internal_pointer([x, mid_y], window, Stretch),
                    "{window:?} x={x}"
                );
            }
        }
        // 4:3 (1024x768) has zero wings and maps full window to both HUD and world.
        assert_eq!(
            menu_pointer([0., 384.], [1024, 768], Widescreen),
            Some([0., 240.])
        );
        assert_eq!(
            menu_pointer([1024., 384.], [1024, 768], Widescreen),
            Some([640., 240.])
        );
        assert_eq!(
            crate::intro::world_pointer([512., 384.], [1024, 768], Widescreen),
            Some([640, 480])
        );
    }
    #[test]
    fn frame_layout_integer_maps_inside_centred_multiple_and_rejects_border() {
        use crate::render_settings::FrameLayout::Integer;
        assert_eq!(
            menu_pointer([320., 60.], [1920, 1080], Integer),
            Some([0., 0.])
        );
        assert_eq!(
            menu_pointer([960., 540.], [1920, 1080], Integer),
            Some([320., 240.])
        );
        assert_eq!(
            crate::intro::internal_pointer([960., 540.], [1920, 1080], Integer),
            Some([640, 480])
        );
        assert_eq!(
            crate::intro::world_pointer([960., 540.], [1920, 1080], Integer),
            Some([640, 480])
        );
        assert_eq!(
            crate::intro::internal_pointer([319., 540.], [1920, 1080], Integer),
            None
        );
        assert_eq!(
            crate::intro::world_pointer([960., 59.], [1920, 1080], Integer),
            None
        );
    }
    #[test]
    fn frame_layout_menu_and_city_pointer_scale_per_axis() {
        use crate::render_settings::FrameLayout::{Pillarbox, Stretch};
        assert_eq!(
            menu_pointer([1920., 1080.], [1920, 1080], Stretch),
            Some([640., 480.])
        );
        assert_eq!(
            menu_pointer([1440., 810.], [1920, 1080], Stretch),
            Some([480., 360.])
        );
        assert_eq!(
            crate::intro::internal_pointer([1440., 810.], [1920, 1080], Stretch),
            Some([960, 720])
        );
        for window in [[640, 480], [1024, 768], [1280, 960]] {
            for point in [[0., 0.], [137.5, 253.25], window.map(f64::from)] {
                assert_eq!(
                    menu_pointer(point, window, Stretch),
                    menu_pointer(point, window, Pillarbox)
                );
                assert_eq!(
                    crate::intro::internal_pointer(point, window, Stretch),
                    crate::intro::internal_pointer(point, window, Pillarbox)
                );
            }
        }
    }

    #[test]
    fn pointer_mapping_stays_logical_at_every_render_scale() {
        use crate::{frame_target::physical_size, render_settings::RenderScale};
        for scale in [
            RenderScale::Fixed,
            RenderScale::Factor(0.5),
            RenderScale::Factor(1.),
            RenderScale::Factor(2.),
            RenderScale::Native,
        ] {
            let window = [1920, 1080];
            let target = physical_size(
                scale,
                crate::render_settings::FrameLayout::Pillarbox,
                window,
                8192,
            );
            assert!(target.into_iter().all(|v| v > 0));
            // Input consumes window coordinates, never the attachment dimensions.
            assert_eq!(
                menu_pointer(
                    [960., 540.],
                    window,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                Some([320., 240.])
            );
            assert_eq!(
                crate::intro::internal_pointer(
                    [960., 540.],
                    window,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                Some([640, 480])
            );
            assert_eq!(
                menu_pointer(
                    [600., 270.],
                    window,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                Some([160., 120.])
            );
            assert_eq!(
                crate::intro::internal_pointer(
                    [600., 270.],
                    window,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                Some([320, 240])
            );
            assert_eq!(
                crate::intro::internal_pointer(
                    [0., 540.],
                    window,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                None
            );
        }
    }

    #[test]
    fn menu_pointer_is_unchanged_at_four_by_three() {
        for size in [[640, 480], [960, 720], [1024, 768], [1280, 960]] {
            let scale = (size[0] as f32 / 640.).min(size[1] as f32 / 480.);
            for position in [
                [0., 0.],
                [123.25, 234.75],
                size.map(|v| f64::from(v) * 0.5),
                size.map(f64::from),
                [-15.5, f64::from(size[1]) + 40.],
            ] {
                let previous = [
                    (position[0] as f32 - (size[0] as f32 - scale * 640.) / 2.) / scale,
                    (position[1] as f32 - (size[1] as f32 - scale * 480.) / 2.) / scale,
                ];
                assert_eq!(
                    menu_pointer(
                        position,
                        size,
                        crate::render_settings::FrameLayout::Pillarbox
                    ),
                    Some(previous),
                    "{size:?}"
                );
            }
        }
    }

    #[test]
    fn menu_pointer_maps_frame_centre_and_black_bars_outside_the_ui() {
        assert_eq!(
            menu_pointer(
                [960., 540.],
                [1920, 1080],
                crate::render_settings::FrameLayout::Pillarbox
            ),
            Some([320., 240.])
        );
        assert_eq!(
            menu_pointer(
                [240., 0.],
                [1920, 1080],
                crate::render_settings::FrameLayout::Pillarbox
            ),
            Some([0., 0.])
        );
        assert_eq!(
            menu_pointer(
                [1680., 1080.],
                [1920, 1080],
                crate::render_settings::FrameLayout::Pillarbox
            ),
            Some([640., 480.])
        );
        // Black bars land outside the UI rather than on its edge entries.
        assert_eq!(
            menu_pointer(
                [0., 540.],
                [1920, 1080],
                crate::render_settings::FrameLayout::Pillarbox
            ),
            Some([-240. / 2.25, 240.])
        );
        assert_eq!(
            menu_pointer(
                [400., 0.],
                [800, 800],
                crate::render_settings::FrameLayout::Pillarbox
            ),
            Some([320., -100. / 1.25])
        );
        for size in [[0, 0], [0, 480], [640, 0]] {
            assert_eq!(
                menu_pointer(
                    [0., 0.],
                    size,
                    crate::render_settings::FrameLayout::Pillarbox
                ),
                None
            );
        }
    }
}

#[cfg(test)]
mod process_input_tests {
    use super::*;
    use crate::intro::process_frontend::{PhysicalSample, ProcessFrontend};
    #[test]
    fn app_physical_producers_consume_actual_foreground_receiver_admission() {
        let (process, receipt) = crate::live_host::process_runtime::test_frontend_startup();
        let owner = ProcessFrontend::new(
            receipt,
            process,
            WindowId::from(7),
            crate::settings_menu::Levels::default(),
        )
        .unwrap();
        let mut keys = crate::menu::desktop_quit::Keys::default();
        let mut left = ParticipantLeft::default();
        for (focused, expected) in [(false, false), (true, true)] {
            let mut p = owner.borrow_mut();
            p.observe(focused).unwrap();
            p.sample(
                WindowId::from(7),
                PhysicalSample::Button {
                    button: MouseButton::Left,
                    down: true,
                },
                0,
                0,
            )
            .unwrap();
            let samples = p.take_samples();
            drop(p);
            let fresh = samples
                .into_iter()
                .any(|s| apply_desktop_sample(&mut keys, &mut left, s));
            assert_eq!(fresh, expected);
            assert_eq!(left.held, expected);
        }
        apply_desktop_sample(&mut keys, &mut left, PhysicalSample::Unfocus);
        assert!(!left.held);
    }
}

#[cfg(test)]
mod menu_click_tests {
    include!("app_menu_click_tests.rs");
}

#[cfg(test)]
mod argument_tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<CommandLine, Error> {
        parse_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn offline_seed_flag_is_explicit_and_validated() {
        for (flags, expected) in [
            (vec![], None),
            (vec!["--seed", "0"], Some(0)),
            (vec!["--seed", "73"], Some(73)),
            (vec!["--seed", "0x49"], Some(73)),
        ] {
            let Ok(CommandLine::Run(options)) = parse(&flags) else {
                panic!("expected a launch command");
            };
            assert_eq!(options.offline_seed, expected);
        }
        for flags in [
            vec!["--seed"],
            vec!["--seed", "-1"],
            vec!["--seed", "4294967296"],
            vec!["--seed", "bad"],
        ] {
            assert!(parse(&flags).is_err());
        }
    }

    #[test]
    fn version_aliases_exit_before_launch_validation() {
        for flag in ["--version", "-V"] {
            assert!(matches!(parse(&[flag]), Ok(CommandLine::Version)));
            assert!(matches!(
                parse(&[
                    "--assets",
                    "/invented/missing-assets",
                    "--intro-quality",
                    "invented",
                    flag
                ]),
                Ok(CommandLine::Version)
            ));
        }
    }

    #[test]
    fn help_and_errors_keep_their_parser_behavior() {
        assert!(matches!(parse(&["--help"]), Ok(CommandLine::Help)));
        assert!(HELP.contains("--version, -V"));
        assert!(HELP.contains("Alt+Enter or F11"));
        // A host behind a home router has to be told to forward its port.
        assert!(HELP.contains("behind a home router must forward this port"));
        assert!(
            parse(&["--invented-option"])
                .err()
                .unwrap()
                .to_string()
                .contains("Unknown argument")
        );
        assert!(parse(&["--assets"]).is_err());
    }

    #[test]
    fn version_text_as_a_path_is_not_a_flag() {
        let Ok(CommandLine::Run(options)) = parse(&[
            "--assets",
            "--version",
            "--profile-dir",
            "/invented/profile",
        ]) else {
            panic!("expected a launch command");
        };
        assert_eq!(
            options.path_overrides,
            [("--assets".into(), PathBuf::from("--version"))]
        );
        assert_eq!(options.profile_root, PathBuf::from("/invented/profile"));
    }

    #[test]
    fn version_line_contains_crate_version_and_existing_build_commit() {
        assert_eq!(
            version_line(),
            format!(
                "OpenMT2001 {} (commit {})",
                env!("CARGO_PKG_VERSION"),
                openmt_frontend::build_info::COMMIT
            )
        );
    }

    #[test]
    fn horizontal_and_non_finite_wheel_deltas_produce_no_scroll_step() {
        use winit::dpi::PhysicalPosition;
        let mut scroll = ScrollAccumulator::default();
        let mut steps = |delta| scroll.steps(delta, 1.);
        assert_eq!(steps(MouseScrollDelta::LineDelta(3.0, 0.0)), None);
        assert_eq!(steps(MouseScrollDelta::LineDelta(-2.0, -0.0)), None);
        assert_eq!(steps(MouseScrollDelta::LineDelta(0.0, f32::NAN)), None);
        assert_eq!(steps(MouseScrollDelta::LineDelta(0.0, f32::INFINITY)), None);
        assert_eq!(
            steps(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                15.0, 0.0
            ))),
            None
        );
        assert_eq!(
            steps(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0,
                f64::NEG_INFINITY
            ))),
            None
        );
        assert_eq!(steps(MouseScrollDelta::LineDelta(0.0, 1.0)), Some(-1));
        assert_eq!(steps(MouseScrollDelta::LineDelta(0.0, -1.0)), Some(1));
    }

    #[test]
    fn fullscreen_hotkeys_report_the_mode_they_switch_to() {
        use crate::render_settings::WindowMode;
        assert_eq!(mode_after_fullscreen_toggle(false), WindowMode::Borderless);
        assert_eq!(mode_after_fullscreen_toggle(true), WindowMode::Windowed);
    }

    #[test]
    fn a_touchpad_swipe_scrolls_by_pixels_not_by_event_count() {
        use winit::dpi::PhysicalPosition;
        let pixels = |y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y));
        // Thirty small touchpad events add up to 90 px: two lines, not thirty.
        let mut scroll = ScrollAccumulator::default();
        let total: i32 = (0..30).filter_map(|_| scroll.steps(pixels(3.0), 1.0)).sum();
        assert_eq!(total, -2);
        // A whole line of pixels is one step at once, and the scale factor
        // makes a Retina line twice as many device pixels.
        let mut scroll = ScrollAccumulator::default();
        assert_eq!(scroll.steps(pixels(20.0), 1.0), None);
        assert_eq!(scroll.steps(pixels(20.0), 1.0), Some(-1));
        let mut scroll = ScrollAccumulator::default();
        assert_eq!(scroll.steps(pixels(-40.0), 2.0), None);
        assert_eq!(scroll.steps(pixels(-40.0), 2.0), Some(1));
        // An invalid scale factor falls back to one.
        let mut scroll = ScrollAccumulator::default();
        assert_eq!(scroll.steps(pixels(40.0), f64::NAN), Some(-1));
    }

    #[test]
    fn wheel_notches_step_at_once_and_the_remainder_never_outlives_a_reversal_or_focus_loss() {
        use winit::dpi::PhysicalPosition;
        let pixels = |y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y));
        let mut scroll = ScrollAccumulator::default();
        // Every notch is a step immediately, however many arrive.
        for _ in 0..5 {
            assert_eq!(
                scroll.steps(MouseScrollDelta::LineDelta(0.0, 1.0), 1.0),
                Some(-1)
            );
        }
        assert_eq!(
            scroll.steps(MouseScrollDelta::LineDelta(0.0, -3.0), 1.0),
            Some(3)
        );
        // A burst of notches is bounded.
        assert_eq!(
            scroll.steps(MouseScrollDelta::LineDelta(0.0, 1000.0), 1.0),
            Some(-8)
        );
        // Half a line down, then up: the reversal drops the leftover first.
        let mut scroll = ScrollAccumulator::default();
        assert_eq!(scroll.steps(pixels(-30.0), 1.0), None);
        assert_eq!(scroll.steps(pixels(30.0), 1.0), None);
        assert_eq!(scroll.steps(pixels(10.0), 1.0), Some(-1));
        // Focus loss forgets a partial line.
        let mut scroll = ScrollAccumulator::default();
        assert_eq!(scroll.steps(pixels(30.0), 1.0), None);
        scroll.reset();
        assert_eq!(scroll.steps(pixels(30.0), 1.0), None);
        let mut seen = Vec::new();
        each_scroll_step(Some(-3), |step| seen.push(step));
        each_scroll_step(Some(2), |step| seen.push(step));
        each_scroll_step(None, |step| seen.push(step));
        assert_eq!(seen, [-1, -1, -1, 1, 1]);
    }
}

pub(crate) fn version_line() -> String {
    format!(
        "OpenMT2001 {} (commit {})",
        env!("CARGO_PKG_VERSION"),
        openmt_frontend::build_info::COMMIT
    )
}

#[cfg(test)]
mod source_repair_tests {
    #[test]
    fn source_failure_names_the_file_and_explains_recovery() {
        let message = super::source_load_failure("archive.bin: invalid range", false);
        assert!(message.contains("archive.bin"));
        assert!(message.contains("Re-copy"));
        assert!(message.contains("--setup"));
        assert!(message.contains("choose another source"));
    }
}

#[cfg(test)]
mod profile_startup_tests {
    #[test]
    fn parseable_but_incomplete_profile_textures_report_recovery() {
        let bytes = 0u32.to_le_bytes();
        // The container parser accepts this authored empty collection.
        openmt2001::texture::TextureSet::parse(&bytes).unwrap();
        let error = crate::profile::validate_profile_textures(&bytes)
            .expect_err("profile textures are required");
        assert!(error.contains("textures.gtd"));
        assert!(error.contains("Re-copy"));
        assert!(error.contains("setup"));
    }
}

#[cfg(test)]
mod splash_loading_tests {
    use super::*;
    #[test]
    fn unavailable_decoder_finishes_as_an_optional_movie_failure() {
        let scratch = tempfile::tempdir().unwrap();
        let loading = SplashLoading::start(
            scratch.path().into(),
            scratch.path().join("missing decoder"),
        )
        .unwrap();
        let error = loading
            .receiver
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap_err();
        assert!(error.contains("skipped movies"));
        assert!(error.contains("Re-extract"));
    }
    #[test]
    fn closing_loading_cancels_a_pending_worker_without_waiting_for_gpu() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = cancel.clone();
        let thread = std::thread::spawn(move || {
            while !worker.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }
            let _ = sender.send(Err("cancelled".into()));
        });
        let loading = SplashLoading { receiver, cancel };
        assert!(matches!(
            loading.receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        let start = Instant::now();
        drop(loading);
        thread.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

#[cfg(test)]
mod music_failure_tests {
    use super::*;
    use openmt2001::executable::notice::Report;

    #[test]
    fn a_missing_music_folder_never_records_the_ffmpeg_row() {
        let report = Report::default();
        record_music_failure(
            &report,
            &MusicLoadError::Missing(
                "/game/Standard/sound/music: No such file or directory (os error 2)".into(),
            ),
        );
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].feature, "Music files missing");
    }
    #[test]
    fn a_decoder_failure_still_records_the_decoder_row() {
        let report = Report::default();
        record_music_failure(&report, &MusicLoadError::Decode("exited".into()));
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].feature, "Movies or compressed music skipped");
    }
}
