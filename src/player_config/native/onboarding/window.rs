//! The window process: one `winit` window that stays responsive while a
//! worker thread reads discs and the setup process copies files. This runs
//! in a helper process of the game itself (the game process owns the one
//! event loop a process can have), speaking `protocol` lines on its pipes.
use super::{
    copy,
    font::Fonts,
    gpu::Gpu,
    model::{Effect, Event, Model, Pick, Screen},
    protocol::{self, FromWindow, ToWindow},
    view::{self, Frame, HEIGHT, Motion, Pointer, WIDTH},
    worker::{self, SetupEvent, Work, emit},
};
use std::{
    io::BufReader,
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Window, WindowId},
};

/// Runs until the window closes. `Err` means no window could be shown, and the
/// setup process then asks its questions another way.
pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<SetupEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    read_setup_process(proxy.clone());
    let work = worker::spawn(proxy.clone())?;
    let mut model = Model::new(super::inspect::default_destination());
    model.drops = drops_reach_window(
        cfg!(all(unix, not(target_vendor = "apple"))),
        std::env::var_os("WAYLAND_DISPLAY"),
        std::env::var_os("WAYLAND_SOCKET"),
    );
    let mut app = App {
        model,
        fonts: Fonts::new(),
        gpu: None,
        frame: Frame::default(),
        pointer: Pointer::default(),
        work,
        proxy,
        started: Instant::now(),
        changed: Instant::now(),
        last_draw: Instant::now(),
        bar: 0.,
        last_pick: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}

/// Whether a file dropped on this window reaches it. `winit` 0.30 reports
/// drops on X11, Windows and macOS but not on its native Wayland backend,
/// which it uses whenever `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` is set (and
/// not empty) and a backend is not forced; this window never forces one. A
/// Wayland desktop with XWayland would use X11 only without those variables.
fn drops_reach_window(
    desktop_with_wayland_backend: bool,
    wayland_display: Option<std::ffi::OsString>,
    wayland_socket: Option<std::ffi::OsString>,
) -> bool {
    let set = |value: &Option<std::ffi::OsString>| value.as_ref().is_some_and(|v| !v.is_empty());
    !(desktop_with_wayland_backend && (set(&wayland_display) || set(&wayland_socket)))
}

/// What the setup process says arrives as events; when it goes away, the
/// window has nothing left to do and closes.
fn read_setup_process(proxy: EventLoopProxy<SetupEvent>) {
    let _ = std::thread::Builder::new()
        .name("setup-window-input".into())
        .spawn(move || {
            let mut input = BufReader::new(std::io::stdin().lock());
            while let Some(line) = protocol::read_line(&mut input) {
                if let Some(message) = protocol::decode::<ToWindow>(&line)
                    && proxy.send_event(Event::Setup(message)).is_err()
                {
                    return;
                }
            }
            let _ = proxy.send_event(Event::Setup(ToWindow::Close));
        });
}

struct App {
    model: Model,
    fonts: Fonts,
    gpu: Option<Gpu>,
    /// The last frame drawn: what the pointer is tested against.
    frame: Frame,
    pointer: Pointer,
    work: Sender<Work>,
    proxy: EventLoopProxy<SetupEvent>,
    started: Instant,
    /// When the screen last changed, for the fade-in.
    changed: Instant,
    last_draw: Instant,
    /// The progress bar as drawn.
    bar: f32,
    last_pick: Option<PathBuf>,
    error: Option<String>,
}

const FADE_SECONDS: f32 = 0.22;

impl App {
    fn dispatch(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        let screen = self.model.screen;
        let effects = self.model.update(event);
        if self.model.screen != screen {
            self.changed = Instant::now();
        }
        self.apply(event_loop, effects);
        self.redraw();
    }

    fn apply(&mut self, event_loop: &ActiveEventLoop, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Inspect(id, path) => {
                    let _ = self.work.send(Work::Inspect(id, path));
                }
                Effect::SearchPatch(id, path, version) => {
                    let _ = self.work.send(Work::SearchPatch(id, path, version));
                }
                Effect::CheckPatch(id, path) => {
                    let _ = self.work.send(Work::CheckPatch(id, path));
                }
                Effect::CheckSpace(path) => {
                    let _ = self.work.send(Work::CheckSpace(path));
                }
                Effect::Pick(pick) => self.pick(event_loop, pick),
                Effect::Send(message) => {
                    if !emit(&message) {
                        self.dispatch(event_loop, Event::SendFailed);
                    }
                }
                Effect::Exit => event_loop.exit(),
            }
        }
    }

    /// macOS only lets its chooser run on the main thread, and it keeps the
    /// window alive itself while it is open. Elsewhere the chooser runs on a
    /// thread of its own and the window keeps drawing.
    fn pick(&mut self, event_loop: &ActiveEventLoop, pick: Pick) {
        let last = self.last_pick.clone();
        if cfg!(target_os = "macos") {
            let event = self.chosen(worker::choose(pick, last.as_deref()), pick);
            self.dispatch(event_loop, event);
            return;
        }
        let proxy = self.proxy.clone();
        let started = std::thread::Builder::new()
            .name("setup-window-chooser".into())
            .spawn(move || {
                let event = match worker::choose(pick, last.as_deref()) {
                    Ok(path) => Event::Picked(pick, path),
                    Err(error) => {
                        emit(&FromWindow::Log { text: error });
                        Event::PickFailed
                    }
                };
                let _ = proxy.send_event(event);
            });
        if started.is_err() {
            self.model.picker_failed();
        }
    }
    fn chosen(&mut self, result: Result<Option<PathBuf>, String>, pick: Pick) -> Event {
        match result {
            Ok(path) => {
                if path.is_some() && pick != Pick::Destination {
                    self.last_pick.clone_from(&path);
                }
                Event::Picked(pick, path)
            }
            Err(error) => {
                emit(&FromWindow::Log { text: error });
                Event::PickFailed
            }
        }
    }

    fn redraw(&self) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }

    fn scale(&self) -> f32 {
        self.gpu
            .as_ref()
            .map_or(1., |gpu| gpu.window.scale_factor() as f32)
    }

    fn set_hover(&mut self, position: PhysicalPosition<f64>) {
        let scale = f64::from(self.scale());
        let hover = self
            .frame
            .control_at((position.x / scale) as f32, (position.y / scale) as f32);
        if hover != self.pointer.hover {
            self.pointer.hover = hover;
            if let Some(gpu) = &self.gpu {
                gpu.window.set_cursor(if hover.is_some() {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
            }
            self.redraw();
        }
    }

    fn draw(&mut self) {
        let now = Instant::now();
        let seconds = now.duration_since(self.last_draw).as_secs_f32().min(0.25);
        self.last_draw = now;
        // The bar eases toward the real value instead of jumping.
        let target = self.model.working.fraction.unwrap_or(0.);
        self.bar += (target - self.bar) * (1. - (-seconds * 9.).exp());
        if (target - self.bar).abs() < 0.002 {
            self.bar = target;
        }
        let progress = (self.changed.elapsed().as_secs_f32() / FADE_SECONDS).min(1.);
        let motion = Motion {
            time: self.started.elapsed().as_secs_f32(),
            fade: 1. - (1. - progress) * (1. - progress),
            bar: self.bar,
        };
        let frame = view::build(&self.model, &self.fonts, self.pointer, motion);
        if let Some(gpu) = &mut self.gpu {
            gpu.render(&frame, &self.fonts);
        }
        self.frame = frame;
        let moving = self.model.animating()
            || progress < 1.
            || (self.model.screen == Screen::Working && (target - self.bar).abs() > 0.);
        if moving {
            self.redraw();
        }
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title(copy::WINDOW_TITLE)
                    .with_inner_size(LogicalSize::new(f64::from(WIDTH), f64::from(HEIGHT)))
                    .with_resizable(false)
                    .with_visible(false),
            )?,
        );
        let gpu = pollster::block_on(Gpu::new(window.clone()))?;
        if let Some(monitor) = window
            .current_monitor()
            .or_else(|| event_loop.primary_monitor())
        {
            let (size, at, own) = (monitor.size(), monitor.position(), window.outer_size());
            window.set_outer_position(PhysicalPosition::new(
                at.x + (size.width as i32 - own.width as i32) / 2,
                at.y + (size.height as i32 - own.height as i32) / 2,
            ));
        }
        self.gpu = Some(gpu);
        self.draw();
        window.set_visible(true);
        window.focus_window();
        Ok(())
    }
}

impl ApplicationHandler<SetupEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(()) => {
                emit(&FromWindow::Ready);
                let effects = vec![Effect::CheckSpace(self.model.destination.path.clone())];
                self.apply(event_loop, effects);
            }
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: SetupEvent) {
        self.dispatch(event_loop, event);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.dispatch(event_loop, Event::CloseRequested),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize();
                }
                self.redraw();
            }
            WindowEvent::CursorMoved { position, .. } => self.set_hover(position),
            WindowEvent::CursorLeft { .. } => {
                if self.pointer.hover.take().is_some() {
                    self.redraw();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.pointer.pressed = self.pointer.hover;
                    self.redraw();
                }
                ElementState::Released => {
                    let pressed = self.pointer.pressed.take();
                    if let Some(control) = pressed.filter(|c| Some(*c) == self.pointer.hover) {
                        self.dispatch(event_loop, Event::Click(control));
                    } else {
                        self.redraw();
                    }
                }
            },
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => self.dispatch(event_loop, Event::Escape),
                    Key::Named(NamedKey::Enter) => self.dispatch(event_loop, Event::Enter),
                    _ => {}
                }
            }
            WindowEvent::HoveredFile(_) => self.dispatch(event_loop, Event::DragOver(true)),
            WindowEvent::HoveredFileCancelled => self.dispatch(event_loop, Event::DragOver(false)),
            WindowEvent::DroppedFile(path) => self.dispatch(event_loop, Event::Dropped(path)),
            _ => {}
        }
    }
}

/// Which control a pointer position (in physical pixels) is over, for a window
/// drawn at `scale`: the same arithmetic the window uses.
#[cfg(test)]
pub(super) fn control_at(
    frame: &Frame,
    scale: f64,
    x: f64,
    y: f64,
) -> Option<super::model::Control> {
    frame.control_at((x / scale) as f32, (y / scale) as f32)
}

#[cfg(test)]
mod tests {
    use super::super::model::Control;
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn drops_are_not_promised_on_a_native_wayland_session() {
        let set = |value: &str| Some(OsString::from(value));
        // Wayland socket named: winit picks its Wayland backend, which gets no drops.
        assert!(!drops_reach_window(true, set("wayland-0"), None));
        assert!(!drops_reach_window(true, None, set("3")));
        assert!(!drops_reach_window(true, set("wayland-0"), set("3")));
        // An empty variable is treated as not set, as winit does.
        assert!(drops_reach_window(true, set(""), set("")));
        assert!(drops_reach_window(true, None, None));
        // X11 (or no Wayland variables), Windows and macOS are unaffected.
        assert!(drops_reach_window(false, set("wayland-0"), None));
    }

    #[test]
    fn hit_testing_follows_the_screen_density() {
        let fonts = Fonts::new();
        let model = Model::new("/data".into());
        let frame = view::build(
            &model,
            &fonts,
            Pointer::default(),
            Motion {
                time: 0.,
                fade: 1.,
                bar: 0.,
            },
        );
        let iso = frame.rect_of(Control::ChooseIso).unwrap();
        let (cx, cy) = (iso.x + iso.w / 2., iso.y + iso.h / 2.);
        for scale in [1., 1.25, 2., 3.] {
            assert_eq!(
                control_at(&frame, scale, f64::from(cx) * scale, f64::from(cy) * scale),
                Some(Control::ChooseIso),
                "at {scale}x"
            );
            assert_eq!(control_at(&frame, scale, 2. * scale, 2. * scale), None);
        }
    }
}
