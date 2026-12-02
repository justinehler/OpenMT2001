//! A separate, data-free window process keeps setup cancellable without using
//! the game process's one winit event loop. Input is progress only, never paths
//! to execute. Closing the window or Escape cancels the parent's extraction.
use super::Progress;
use std::{
    io::{self, BufRead, Read, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};
const ENV: &str = "OPENMT2001_SETUP_PROGRESS_WINDOW";

const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const OPEN_FAILED: &str = "OpenMT2001 could not open the extraction progress window in time; no files were extracted. Try setup again. If it keeps happening, check whether Windows security or macOS privacy settings blocked the engine helper.";

pub(crate) struct ProgressWindow {
    child: Option<Child>,
    input: Option<mpsc::SyncSender<String>>,
    last: Instant,
}

fn handshake(ready: &mpsc::Receiver<bool>, timeout: Duration) -> Result<(), String> {
    match ready.recv_timeout(timeout) {
        Ok(true) => Ok(()),
        _ => Err(OPEN_FAILED.into()),
    }
}

/// Never wait without a deadline, even after a failed kill request.
fn stop_with(timeout: Duration, mut exited: impl FnMut() -> bool, mut kill: impl FnMut()) {
    let deadline = Instant::now() + timeout;
    while !exited() {
        if Instant::now() >= deadline {
            kill();
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn stop(child: Child) {
    // RefCell permits the two callbacks to share the child without unsafe code.
    let child = std::cell::RefCell::new(child);
    stop_with(
        CLOSE_TIMEOUT,
        || matches!(child.borrow_mut().try_wait(), Ok(Some(_))),
        || {
            let _ = child.borrow_mut().kill();
        },
    );
    let mut child = child.into_inner();
    if !matches!(child.try_wait(), Ok(Some(_))) {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
impl ProgressWindow {
    pub fn open() -> Result<Self, String> {
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .env(ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{OPEN_FAILED} Details: {e}"))?;
        let (sender, ready) = mpsc::sync_channel(1);
        if let Some(stdout) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut line = String::new();
                let result = io::BufReader::new(stdout.take(64)).read_line(&mut line);
                let _ = sender.send(result.is_ok() && line.trim() == "ready");
            });
        }
        if let Err(error) = handshake(&ready, OPEN_TIMEOUT) {
            stop(child);
            return Err(error);
        }
        let (input, receiver) = mpsc::sync_channel::<String>(1);
        if let Some(mut pipe) = child.stdin.take() {
            // A suspended helper cannot block extraction on a full pipe. Only
            // one update can queue; closing the channel ends this writer.
            std::thread::spawn(move || {
                for line in receiver {
                    if writeln!(pipe, "{line}").is_err() {
                        break;
                    }
                }
            });
        }
        Ok(Self {
            child: Some(child),
            input: Some(input),
            last: Instant::now() - Duration::from_secs(1),
        })
    }
    pub fn update(&mut self, progress: Progress) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        if !matches!(child.try_wait(), Ok(None)) {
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
        match input.try_send(format!(
            "{}\t{}\t{path}",
            progress.completed_bytes, progress.total_bytes
        )) {
            Ok(()) | Err(mpsc::TrySendError::Full(_)) => true,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        }
    }
}
impl Drop for ProgressWindow {
    fn drop(&mut self) {
        self.input.take();
        if let Some(child) = self.child.take() {
            stop(child);
        }
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    #[test]
    fn stalled_and_failed_handshakes_have_a_recovery_message() {
        let (_sender, receiver) = mpsc::sync_channel(1);
        let message = handshake(&receiver, Duration::ZERO).unwrap_err();
        assert!(message.contains("no files were extracted"));
        assert!(message.contains("Try setup again"));
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(false).unwrap();
        assert_eq!(handshake(&receiver, Duration::ZERO).unwrap_err(), message);
    }
    #[test]
    fn successful_handshake_continues() {
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(true).unwrap();
        handshake(&receiver, Duration::ZERO).unwrap();
    }
    #[test]
    fn wedged_shutdown_is_killed_without_waiting_again() {
        let mut killed = false;
        stop_with(Duration::ZERO, || false, || killed = true);
        assert!(killed);
        stop_with(Duration::ZERO, || true, || panic!("already exited"));
    }
}

/// Called before ordinary game startup. CI and argument-driven launches cannot
/// enter this internal UI helper. It reads stdin, writes no config/game data.
pub fn process() -> Option<std::process::ExitCode> {
    if cfg!(test)
        || std::env::var_os("CI").is_some()
        || std::env::args_os().nth(1).is_some()
        || std::env::var_os(ENV).as_deref() != Some(std::ffi::OsStr::new("1"))
    {
        return None;
    }
    let result = run();
    if let Err(error) = &result {
        eprintln!("Setup progress: {error}");
    }
    Some(if result.is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}
enum Update {
    Bytes(u64, u64, String),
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
                let _ = proxy.send_event(Update::Bytes(
                    done,
                    total,
                    parts.next().unwrap_or("").into(),
                ));
            }
        }
        let _ = proxy.send_event(Update::Finished);
    });
    let mut app = App {
        graphics: None,
        fraction: 0.,
        error: None,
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
                        .with_title("Extracting game files — Escape cancels")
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
            Update::Bytes(done, total, path) => {
                self.fraction = if total == 0 {
                    1.
                } else {
                    (done as f64 / total as f64).clamp(0., 1.) as f32
                };
                if let Some(g) = &self.graphics {
                    g.window.set_title(&format!(
                        "{}% — {done}/{total} bytes — {path} — Escape cancels",
                        (self.fraction * 100.) as u32
                    ));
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
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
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
