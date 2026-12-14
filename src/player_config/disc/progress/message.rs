//! One plain message in a window of the engine's own, for a start where no
//! dialog helper (zenity, kdialog) and no terminal can show it. Without this a
//! double-click on a desktop that lacks the helper shows nothing at all. It is
//! a helper process of the game itself, like the progress window beside it,
//! and draws its letters from a small built-in table because no game file is
//! available during setup.
use super::message_font;
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

pub(super) const ENV: &str = "OPENMT2001_SETUP_MESSAGE_WINDOW";
/// Characters per line and lines per window; the shader holds exactly this many cells.
const COLUMNS: usize = 64;
const ROWS: usize = 25;
/// How long the window stays when nobody closes it.
#[cfg(target_os = "linux")]
const LIMIT: Duration = Duration::from_secs(600);

/// The text broken into lines of at most `columns` characters at word ends
/// (a word longer than a line is cut). Blank lines stay, a line that starts
/// with spaces keeps them on the lines it wraps to, and at most `ROWS` lines
/// are kept.
pub(super) fn lines(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let indent = paragraph
            .chars()
            .take_while(|c| *c == ' ')
            .count()
            .min(columns / 2);
        let pad = " ".repeat(indent);
        let mut line = pad.clone();
        for word in paragraph.split_whitespace() {
            let mut word = word;
            loop {
                let empty = line.chars().count() == indent;
                let need = usize::from(!empty) + word.chars().count();
                if line.chars().count() + need <= columns {
                    if !empty {
                        line.push(' ');
                    }
                    line.push_str(word);
                    break;
                }
                if empty {
                    let cut: String = word.chars().take(columns - indent).collect();
                    line.push_str(&cut);
                    word = &word[cut.len()..];
                }
                lines.push(std::mem::replace(&mut line, pad.clone()));
            }
        }
        lines.push(if line.trim().is_empty() {
            String::new()
        } else {
            line
        });
    }
    lines.truncate(ROWS);
    lines
}

/// The cells the shader reads: 0 for blank, shape number + 1 otherwise.
pub(super) fn cells(lines: &[String]) -> Vec<u32> {
    let mut cells = vec![0u32; COLUMNS * ROWS];
    for (row, line) in lines.iter().take(ROWS).enumerate() {
        for (column, character) in line.chars().take(COLUMNS).enumerate() {
            if character != ' ' {
                cells[row * COLUMNS + column] = message_font::glyph_index(character) + 1;
            }
        }
    }
    cells
}

/// Shows `text` in a window of its own and returns when it is closed. `Err`
/// means no window could be shown, so the caller must say it some other way.
#[cfg(target_os = "linux")]
pub(super) fn show(text: &str) -> Result<(), String> {
    let mut child = helper_command(&std::env::current_exe().map_err(|e| e.to_string())?, text)
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                let mut reason = String::new();
                if let Some(stderr) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(
                        &mut std::io::Read::take(stderr, 2048),
                        &mut reason,
                    );
                }
                return Err(reason.trim().to_owned());
            }
            Ok(None) if started.elapsed() > LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// The process that shows `text`: this program again, started for that one
/// job. The setup window can be the process that needs a message (its file
/// chooser failed), and the helper must not start as that window too, so the
/// window's marker is not passed on.
#[cfg(target_os = "linux")]
fn helper_command(exe: &std::path::Path, text: &str) -> Command {
    let mut command = Command::new(exe);
    command
        .env(ENV, text)
        .env_remove(crate::player_config::native::onboarding::ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

/// The helper process: shows the text it was given and exits when it is closed.
pub(super) fn run(text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        lines: lines(text, COLUMNS),
        graphics: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}
struct App {
    lines: Vec<String>,
    graphics: Option<Graphics>,
    error: Option<String>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        let height = (self.lines.len().max(1) * 20 + 40) as f64;
        let setup = || -> Result<Graphics, Box<dyn std::error::Error>> {
            let window = Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title("OpenMT2001")
                        .with_inner_size(winit::dpi::LogicalSize::new(
                            (COLUMNS * 12 + 40) as f64,
                            height,
                        ))
                        .with_resizable(false),
                )?,
            );
            pollster::block_on(Graphics::new(window))
        };
        match setup() {
            Ok(graphics) => {
                graphics.window.request_redraw();
                self.graphics = Some(graphics);
            }
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event:
                    winit::event::KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape | NamedKey::Enter),
                        state: winit::event::ElementState::Pressed,
                        ..
                    },
                ..
            } => event_loop.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(g) = &self.graphics {
                    g.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(g) = &mut self.graphics {
                    g.draw(&cells(&self.lines), self.lines.len());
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
    glyphs: Vec<[u32; 4]>,
}
/// Bytes of the shader's `Message`: info, 400 text entries, 95 shapes.
const UNIFORM_BYTES: u64 = 16 + 400 * 16 + 95 * 16;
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
            .ok_or("No message surface configuration")?;
        surface.configure(&device, &config);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Setup message"),
            source: wgpu::ShaderSource::Wgsl(include_str!("message.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Setup message"),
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
            size: UNIFORM_BYTES,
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
            glyphs: message_font::packed(),
        })
    }
    fn draw(&mut self, cells: &[u32], rows: usize) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.config.width != size.width || self.config.height != size.height {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.device, &self.config);
        }
        let factor = self.window.scale_factor();
        let scale = (2. * factor).round().max(1.) as u32;
        let margin = (20. * factor).round() as u32;
        let mut data: Vec<u32> = vec![COLUMNS as u32, rows as u32, scale, margin];
        data.extend(
            cells
                .chunks(4)
                .flat_map(|chunk| (0..4).map(move |i| chunk.get(i).copied().unwrap_or(0))),
        );
        data.extend(self.glyphs.iter().flatten());
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&data));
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
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn the_message_helper_does_not_inherit_the_setup_window_marker() {
        let command = helper_command(std::path::Path::new("openmt2001"), "No chooser here.");
        let envs: std::collections::HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            envs.get(std::ffi::OsStr::new(
                crate::player_config::native::onboarding::ENV
            )),
            Some(&None),
            "explicitly removed from the child's environment"
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(ENV)),
            Some(&Some(std::ffi::OsStr::new("No chooser here.")))
        );
    }

    #[test]
    fn text_is_broken_between_words_and_keeps_paragraphs_and_indents() {
        let text = "OpenMT2001 shows its setup questions in windows made by a helper program.\nInstall it, then open OpenMT2001 again:\n  Ubuntu or Debian: sudo apt install zenity\n\nEnd";
        let shown = lines(text, 30);
        assert!(shown.iter().all(|l| l.chars().count() <= 30), "{shown:?}");
        assert_eq!(shown[0], "OpenMT2001 shows its setup");
        assert!(shown.contains(&"  Ubuntu or Debian: sudo apt".to_string()));
        assert!(
            shown.contains(&"install zenity".to_string())
                || shown.iter().any(|l| l.ends_with("install zenity"))
        );
        assert!(shown.contains(&String::new()), "the blank line stays");
        assert_eq!(shown.last().unwrap(), "End");
        let words: Vec<_> = text.split_whitespace().collect();
        assert_eq!(
            shown.join(" ").split_whitespace().collect::<Vec<_>>(),
            words
        );
    }

    #[test]
    fn a_word_longer_than_a_line_is_cut_and_a_long_text_stops_at_the_window_height() {
        let shown = lines(&"x".repeat(150), 64);
        assert_eq!(
            shown.iter().map(|l| l.chars().count()).collect::<Vec<_>>(),
            [64, 64, 22]
        );
        let long = (0..200)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(lines(&long, 64).len(), ROWS);
    }

    #[test]
    fn cells_hold_one_shape_number_per_letter_and_zero_for_blanks() {
        let cells = cells(&["Hi there".to_string(), String::new(), "~".to_string()]);
        assert_eq!(cells.len(), COLUMNS * ROWS);
        assert_eq!(cells[0], 'H' as u32 - 32 + 1);
        assert_eq!(cells[2], 0, "the space between words");
        assert_eq!(cells[COLUMNS * 2], '~' as u32 - 32 + 1);
        assert_eq!(cells[COLUMNS], 0);
        assert!(cells.iter().all(|c| *c <= 95));
    }

    #[test]
    fn the_uniform_the_shader_expects_is_what_is_written() {
        // info + text cells (400 entries of four) + shapes (95 of four).
        assert_eq!(UNIFORM_BYTES as usize, (4 + COLUMNS * ROWS + 95 * 4) * 4);
        assert_eq!(message_font::packed().len(), 95);
    }
}
