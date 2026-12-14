//! A separate, data-free window process keeps setup cancellable without using
//! the game process's one winit event loop. Input is progress only, never paths
//! to execute. Closing the window or Escape cancels the parent's extraction.
use super::Progress;
use std::{
    io::{self, BufRead, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{SyncSender, channel, sync_channel},
    },
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};
mod lifecycle;
mod message;
mod message_font;
use lifecycle::ManagedChild;
const ENV: &str = "OPENMT2001_SETUP_PROGRESS_WINDOW";
const TITLE: &str = "OPENMT2001_SETUP_PROGRESS_TITLE";
const LABEL: &str = "OPENMT2001_SETUP_PROGRESS_LABEL";

/// Shows `text` in a window of the engine's own and waits until it is closed.
/// For a start that can show nothing any other way; `Err` carries the reason
/// no window could be shown.
#[cfg(target_os = "linux")]
pub(crate) fn show_message(text: &str) -> Result<(), String> {
    message::show(text)
}

pub(crate) struct ProgressWindow {
    // Close the writer before shutting down its child.
    input: Option<SyncSender<lifecycle::Update>>,
    child: ManagedChild,
    last: Instant,
}
impl ProgressWindow {
    /// The copy of the game files. The window cannot draw text (this helper
    /// process has no font), so its title carries the words: what is
    /// happening, how far it is, and how to cancel.
    pub fn open() -> Result<Self, String> {
        Self::open_labelled("Copying game files", "Copying game files")
    }
    pub fn open_titled(title: &str) -> Result<Self, String> {
        Self::open_labelled(title, "")
    }
    /// `label` names the work; once progress arrives the title reads
    /// "label — 40% — Esc cancels".
    fn open_labelled(title: &str, label: &str) -> Result<Self, String> {
        let title = if label.is_empty() {
            title.to_owned()
        } else {
            progress_title(label, 0)
        };
        let child = helper_command(
            &std::env::current_exe().map_err(|e| e.to_string())?,
            &title,
            label,
        )
        .spawn()
        .map_err(|e| format!("Setup could not open its progress window: {e}. No files were copied. Try setup again."))?;
        let mut child = ManagedChild(Some(child));
        let process = child.0.as_mut().ok_or("Missing progress process")?;
        let stdout = process.stdout.take().ok_or("Missing progress handshake")?;
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = io::BufReader::new(std::io::Read::take(stdout, 64)).read_line(&mut line);
            let _ = sender.send(read.is_ok() && line.trim() == "ready");
        });
        // The helper's own complaint is not for the screen as it is: it is read
        // here and shown only in plain words, once, if the window never opens.
        let reason = process.stderr.take().map(|stderr| {
            let (sender, reason) = channel();
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = std::io::Read::read_to_string(
                    &mut std::io::Read::take(stderr, 4096),
                    &mut text,
                );
                let _ = sender.send(text);
            });
            reason
        });
        if let Err(error) = lifecycle::ready(&receiver, Duration::from_secs(15)) {
            let reason = reason
                .and_then(|reason| reason.recv_timeout(Duration::from_millis(500)).ok())
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty());
            return Err(match reason {
                Some(reason) => format!(
                    "{error}\n\n{}",
                    crate::player_config::plain_error::plain(&reason)
                ),
                None => error,
            });
        }
        let mut input = process.stdin.take().ok_or("Missing progress input")?;
        let (sender, receiver) = sync_channel::<lifecycle::Update>(1);
        std::thread::spawn(move || {
            while let Ok((text, acknowledged)) = receiver.recv() {
                let result = input.write_all(text.as_bytes()).is_ok();
                let _ = acknowledged.send(result);
                if !result {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input: Some(sender),
            last: Instant::now() - Duration::from_secs(1),
        })
    }
    pub fn is_running(&mut self) -> bool {
        self.child
            .0
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
    pub fn update(&mut self, progress: Progress) -> bool {
        if !self.is_running() {
            return false;
        }
        if self.last.elapsed() < Duration::from_millis(80)
            && progress.completed_bytes != progress.total_bytes
        {
            return true;
        }
        self.last = Instant::now();
        let Some(input) = self.input.as_ref() else {
            return false;
        };
        let path = progress
            .path
            .to_string_lossy()
            .replace(['\n', '\r', '\t'], " ");
        lifecycle::update(
            input,
            format!(
                "{}\t{}\t{path}\n",
                progress.completed_bytes, progress.total_bytes
            ),
            Duration::from_secs(2),
        )
    }
}

/// Called before ordinary game startup. CI and argument-driven launches cannot
/// enter this internal UI helper. It reads stdin, writes no config/game data.
pub fn process() -> Option<std::process::ExitCode> {
    if cfg!(test) || std::env::var_os("CI").is_some() || std::env::args_os().nth(1).is_some() {
        return None;
    }
    match helper_for(
        std::env::var_os(message::ENV),
        std::env::var_os(crate::player_config::native::onboarding::ENV),
        std::env::var_os(ENV),
    ) {
        Some(Helper::Message(text)) => {
            let result = message::run(&text.to_string_lossy());
            if let Err(error) = &result {
                eprintln!(
                    "{}",
                    crate::player_config::plain_error::plain(&error.to_string())
                );
            }
            return Some(if result.is_ok() {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            });
        }
        Some(Helper::SetupWindow) => {
            return crate::player_config::native::onboarding::window_process();
        }
        Some(Helper::Progress) => {}
        None => return None,
    }
    let result = run();
    if let Err(error) = &result {
        eprintln!(
            "{}",
            crate::player_config::plain_error::plain(&error.to_string())
        );
    }
    Some(if result.is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}
/// The process that shows a copy's progress: this program again, started
/// for that one job. It must not also look like the other helpers: the setup
/// window's marker can be in the environment of whichever process starts it.
fn helper_command(exe: &std::path::Path, title: &str, label: &str) -> Command {
    let mut command = Command::new(exe);
    command
        .env(ENV, "1")
        .env(TITLE, title)
        .env(LABEL, label)
        .env_remove(crate::player_config::native::onboarding::ENV)
        .env_remove(message::ENV)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}
/// Which of the engine's helper windows this process was started as.
#[derive(Debug, PartialEq, Eq)]
enum Helper {
    /// One plain message, whose text is the variable's value.
    Message(std::ffi::OsString),
    /// The first-run setup window.
    SetupWindow,
    /// The copy's progress window.
    Progress,
}
/// The helper the environment asks for. A helper's own variable is what it
/// was started for, so it wins over variables it only inherited: the setup
/// window starts message helpers (its file chooser can fail) and the setup
/// process starts progress windows, and either may carry the window's marker.
fn helper_for(
    message: Option<std::ffi::OsString>,
    setup_window: Option<std::ffi::OsString>,
    progress: Option<std::ffi::OsString>,
) -> Option<Helper> {
    let is_on =
        |value: &Option<std::ffi::OsString>| value.as_deref() == Some(std::ffi::OsStr::new("1"));
    if let Some(text) = message {
        return Some(Helper::Message(text));
    }
    if is_on(&progress) {
        return Some(Helper::Progress);
    }
    is_on(&setup_window).then_some(Helper::SetupWindow)
}
enum Update {
    Bytes(u64, u64),
    Finished,
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<Update>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let mut parts = line.splitn(3, '\t');
            if let (Some(done), Some(total)) = (
                parts.next().and_then(|s| s.parse().ok()),
                parts.next().and_then(|s| s.parse().ok()),
            ) {
                let _ = proxy.send_event(Update::Bytes(done, total));
            }
        }
        let _ = proxy.send_event(Update::Finished);
    });
    let mut app = App {
        graphics: None,
        fraction: 0.,
        error: None,
        label: std::env::var(LABEL).unwrap_or_default(),
    };
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error.into());
    }
    Ok(())
}
struct App {
    graphics: Option<Graphics>,
    fraction: f32,
    error: Option<String>,
    /// What the work is called; empty for a window that only waits.
    label: String,
}
impl ApplicationHandler<Update> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        let setup = || -> Result<Graphics, Box<dyn std::error::Error>> {
            let window = Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title(
                            std::env::var(TITLE)
                                .unwrap_or_else(|_| "Preparing game files — Escape cancels".into()),
                        )
                        .with_inner_size(winit::dpi::LogicalSize::new(640., 160.))
                        .with_resizable(false),
                )?,
            );
            pollster::block_on(Graphics::new(window))
        };
        match setup() {
            Ok(graphics) => {
                graphics.window.request_redraw();
                self.graphics = Some(graphics);
                println!("ready");
                let _ = io::stdout().flush();
            }
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
            }
        }
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Update) {
        match event {
            Update::Finished => event_loop.exit(),
            Update::Bytes(done, total) => {
                self.fraction = if total == 0 {
                    1.
                } else {
                    (done as f64 / total as f64).clamp(0., 1.) as f32
                };
                if let Some(g) = &self.graphics {
                    if !self.label.is_empty() {
                        g.window
                            .set_title(&progress_title(&self.label, (self.fraction * 100.) as u32));
                    }
                    g.window.request_redraw();
                }
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested
            | WindowEvent::KeyboardInput {
                event:
                    winit::event::KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        ..
                    },
                ..
            } => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Some(g) = &mut self.graphics {
                    g.draw(self.fraction);
                }
            }
            _ => {}
        }
    }
}
/// Plain and short: what is happening, the percentage, how to cancel. No byte
/// counts and no internal file names.
fn progress_title(label: &str, percent: u32) -> String {
    format!("{label} — {percent}% — Esc cancels")
}
struct Graphics {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    binding: wgpu::BindGroup,
}
impl Graphics {
    async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        #[cfg_attr(not(any(test, feature = "test-support")), allow(unused_mut))]
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        #[cfg(any(test, feature = "test-support"))]
        crate::render::without_debug_utils_for_tests(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        let (device, queue) = adapter.request_device(&Default::default()).await?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("No setup surface configuration")?;
        surface.configure(&device, &config);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Setup progress"),
            source: wgpu::ShaderSource::Wgsl(include_str!("progress.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Setup progress"),
            layout: None,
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
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            uniform,
            binding,
        })
    }
    fn draw(&mut self, fraction: f32) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.config.width != size.width || self.config.height != size.height {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.device, &self.config);
        }
        self.queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::cast_slice(&[fraction, size.width as f32, size.height as f32, 0.]),
        );
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.binding, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}
#[cfg(test)]
mod helper_tests {
    use super::*;
    use std::ffi::OsString;

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    #[test]
    fn a_message_helper_wins_over_a_setup_window_marker_it_inherited() {
        // The setup window's file chooser failed and it started the message
        // helper: both variables are set, and this is the message.
        assert_eq!(
            helper_for(os("The chooser did not open."), os("1"), None),
            Some(Helper::Message("The chooser did not open.".into()))
        );
        assert_eq!(
            helper_for(os("text"), os("1"), os("1")),
            Some(Helper::Message("text".into()))
        );
        // Even an empty text is a message, not a setup window.
        assert_eq!(
            helper_for(os(""), os("1"), None),
            Some(Helper::Message(OsString::new()))
        );
    }

    #[test]
    fn each_helper_alone_and_no_helper_at_all() {
        assert_eq!(helper_for(None, os("1"), None), Some(Helper::SetupWindow));
        assert_eq!(helper_for(None, None, os("1")), Some(Helper::Progress));
        // The progress window is the one the setup process started it as.
        assert_eq!(helper_for(None, os("1"), os("1")), Some(Helper::Progress));
        assert_eq!(helper_for(None, None, None), None);
        // A marker is only "1".
        assert_eq!(helper_for(None, os("0"), os("yes")), None);
    }

    #[test]
    fn the_progress_helper_does_not_inherit_the_setup_window_marker() {
        let command = helper_command(std::path::Path::new("openmt2001"), "Copying", "Copying");
        let envs: std::collections::HashMap<_, _> = command.get_envs().collect();
        let marker = std::ffi::OsStr::new(crate::player_config::native::onboarding::ENV);
        assert_eq!(envs.get(marker), Some(&None), "explicitly removed");
        assert_eq!(
            envs.get(std::ffi::OsStr::new(message::ENV)),
            Some(&None),
            "explicitly removed"
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(ENV)),
            Some(&Some(std::ffi::OsStr::new("1")))
        );
    }
}

#[cfg(test)]
mod title_tests {
    #[test]
    fn the_title_says_what_is_happening_how_far_and_how_to_cancel() {
        let title = super::progress_title("Copying game files", 40);
        assert_eq!(title, "Copying game files — 40% — Esc cancels");
        assert!(!title.contains("bytes") && !title.contains('/'));
        assert!(title.chars().count() < 60);
        assert_eq!(
            super::progress_title("Copying game files", 100),
            "Copying game files — 100% — Esc cancels"
        );
    }
}
