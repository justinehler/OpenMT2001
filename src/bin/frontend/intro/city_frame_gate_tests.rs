//! Deterministic city-frame gate (test-only, `#[ignore]`d).
//!
//! Loads a city through the real saved-city worker (or a fresh scenario),
//! applies the same retained-scene updates the live city performs in
//! `receive_loading` and `refresh_inspection_projection` (daylight, water and
//! cloud motion, camera reframes, tree/resident/vehicle/transport layers,
//! upload patches, pavement lettering), draws the world through the real
//! `FrameTarget` and renderer, and reads the frame back. Nothing depends on
//! wall-clock time: the logic tick and the within-hour lighting counter are
//! supplied per frame.
//!
//! The output directory holds `frames.tsv` (id, size, SHA-256 of the RGBA
//! bytes) and optionally one PNG per frame. Two output directories from two
//! builds are compared by the campaign tooling; identical hash lists mean the
//! frames are bit-identical.
//!
//! Configuration (all optional except the output directory):
//! - `OPENMT2001_GATE_OUT`: output directory.
//! - `OPENMT2001_GATE_SAVES`: comma list. `fresh` starts a new scenario city;
//!   any other name NAME is a saved game at `OPENMT2001_GATE_SAVE_<NAME>`.
//! - `OPENMT2001_GATE_SIZES`: window sizes, e.g. `1024x768,1920x1080`.
//! - `OPENMT2001_GATE_HOURS`: lighting hours (0..24) for the still frames.
//! - `OPENMT2001_GATE_POSES`: `overview`, `saved`, `block`, `tilt`.
//! - `OPENMT2001_GATE_SERIES`: frames per running-clock series (0 = none).
//! - `OPENMT2001_GATE_SERIES_HOURS`: hours that get a running-clock series.
//! - `OPENMT2001_GATE_RENDER`: comma list of render setting overrides, e.g.
//!   `render_scale=native`.
//! - `OPENMT2001_GATE_PNG`: `all` (default), `first` (each series' first and
//!   last frame, every still) or `none`.
use super::*;
use crate::{
    frame_target::{FramePresenter, FrameTarget},
    present::Blit,
    render_settings::RenderSettings,
};
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, io::BufWriter};

struct OffscreenPresenter {
    blit: Blit,
    device: wgpu::Device,
    format: wgpu::TextureFormat,
}
impl FramePresenter for OffscreenPresenter {
    fn scene_view_format(&self) -> wgpu::TextureFormat {
        self.format
    }
    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        self.blit.binding(&self.device, view, &sampler)
    }
}

fn readback(renderer: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let [width, height] = [texture.width(), texture.height()];
    let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("city frame gate readback"),
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        texture.size(),
    );
    renderer.queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = buffer
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..width as usize * 4].iter().copied())
        .collect();
    buffer.unmap();
    bytes
}

fn list(name: &str, default: &str) -> Vec<String> {
    std::env::var(format!("OPENMT2001_GATE_{name}"))
        .unwrap_or_else(|_| default.to_owned())
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum PngMode {
    All,
    First,
    None,
}

struct Output {
    directory: PathBuf,
    index: String,
    png: PngMode,
    frames: usize,
}
impl Output {
    /// `png_wanted` is the caller's view of whether this frame is one of the
    /// representative ones for `PngMode::First`.
    fn record(&mut self, id: &str, size: [u32; 2], rgba: &[u8], png_wanted: bool) {
        let digest = Sha256::digest(rgba);
        let mut hex = String::new();
        for byte in digest {
            write!(hex, "{byte:02x}").unwrap();
        }
        writeln!(self.index, "{id}\t{}x{}\t{hex}", size[0], size[1]).unwrap();
        self.frames += 1;
        if self.png == PngMode::All || self.png == PngMode::First && png_wanted {
            let path = self.directory.join(format!("{}.png", id.replace('/', "_")));
            let mut encoder = png::Encoder::new(
                BufWriter::new(fs::File::create(path).unwrap()),
                size[0],
                size[1],
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(rgba)
                .unwrap();
        }
        // Keep the list on disk as it grows so an aborted run still has it.
        fs::write(self.directory.join("frames.tsv"), &self.index).unwrap();
    }
}

#[derive(Clone, Copy)]
enum Pose {
    Overview,
    Saved,
    Block,
    Tilt,
}
impl Pose {
    fn parse(name: &str) -> Self {
        match name {
            "overview" => Self::Overview,
            "saved" => Self::Saved,
            "block" => Self::Block,
            "tilt" => Self::Tilt,
            other => panic!("unknown pose {other}"),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Saved => "saved",
            Self::Block => "block",
            Self::Tilt => "tilt",
        }
    }
}

/// The retained city and every layer the live city updates per frame.
struct City {
    scene: Scene,
    prepared: PreparedScene,
    trees: Option<crate::tree_scene::Layer>,
    people: Option<crate::people_scene::Layer>,
    vehicles: Option<crate::vehicle_scene::Layer>,
    transport: Option<crate::transport_scene::Layer>,
    detail_visibility: DetailVisibility,
    labels: PreparedScene,
    shading: crate::block_sidewalk_labels::FadeState,
    graphics: crate::settings_menu::GraphicsLevels,
    saved_viewpoint: Option<CameraSample>,
    block_center: [f32; 3],
}

fn camera_for(controls: &mut openmt2001::camera::BlockCamera) -> CameraSample {
    let (eye, target) = controls.tick([false; 4]);
    CameraSample {
        eye,
        target,
        up: [0., 1., 0.],
        vertical_fov: NORMAL_CITY_VERTICAL_FOV,
    }
}

fn pose_camera(city: &City, pose: Pose) -> Option<CameraSample> {
    match pose {
        Pose::Overview => Some(fresh_city_camera().0),
        Pose::Saved => city.saved_viewpoint,
        Pose::Block => Some(camera_for(&mut openmt2001::camera::BlockCamera {
            center: city.block_center,
            angle: -std::f32::consts::FRAC_PI_2,
            height: 60.,
            radius: 90.,
        })),
        Pose::Tilt => Some(camera_for(&mut openmt2001::camera::BlockCamera {
            center: city.block_center,
            angle: 0.9,
            height: 35.,
            radius: 55.,
        })),
    }
}

impl City {
    /// What `receive_loading` does with a freshly loaded city, minus UI state.
    fn from_loaded(
        renderer: &Renderer,
        loaded: LoadedInspection,
        settings: &RenderSettings,
        world_size: [f32; 2],
        labels: &crate::block_sidewalk_labels::Assets,
    ) -> Result<Self, String> {
        let graphics = crate::settings_menu::GraphicsLevels::default();
        let (camera, _) = fresh_city_camera();
        let saved_viewpoint = loaded.saved_viewpoint.map(|(camera, _)| camera);
        let camera = saved_viewpoint.unwrap_or(camera);
        let mut scene = loaded.scene.into_full();
        scene.world_size = world_size;
        scene
            .apply_water_options(graphics.water_effects, graphics.detail)
            .map_err(|e| format!("water options: {e}"))?;
        scene
            .apply_halo_options(graphics.halos, graphics.detail)
            .map_err(|e| format!("halo options: {e}"))?;
        scene.set_signal_distance(graphics.distance)?;
        scene.set_street_furniture_distance(graphics.distance)?;
        // A preview city without a clock still needs a lit scene before the
        // retained-detail updates below; noon is the gate's neutral start.
        let mut environment_changed = scene
            .advance_environment(loaded.logic_tick.unwrap_or(0), camera.eye)
            .map_err(|e| format!("environment: {e}"))?;
        let (hour, counter) = loaded.environment_time.unwrap_or((12, 0));
        environment_changed.extend(
            scene
                .advance_daylight(hour, counter, camera)
                .map_err(|e| format!("daylight {hour} {counter}: {e}"))?,
        );
        if settings.draw_distance_scale != 1. {
            scene.set_draw_distance_scale(settings.draw_distance_scale)?;
            environment_changed.extend(scene.reframe(camera)?);
        }
        if scene.fog_enabled() != settings.fog {
            scene.set_fog_enabled(settings.fog)?;
        }
        environment_changed.extend(loaded.updated_city_draws);
        let _ = normal_city_scene_updates(
            &mut scene,
            camera,
            Some(graphics.detail),
            environment_changed,
        )?;
        let draws = scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>();
        let mut prepared = renderer.prepare_city(&draws, scene.camera, scene.fog)?;
        renderer.sync_light_table(
            &mut prepared,
            scene.light_table(),
            scene.light_table_generation(),
        )?;
        drop(draws);
        let block_center = scene
            .inspection_buildings
            .get(scene.inspection_buildings.len() / 2)
            .map_or([0.; 3], |building| building.center);
        let (labels_prepared, _) = labels
            .prepare(renderer, &scene)
            .map_err(|e| format!("labels: {e}"))?;
        let mut city = Self {
            scene,
            prepared,
            trees: loaded.trees,
            people: loaded.people,
            vehicles: loaded.vehicles,
            transport: loaded.transport,
            detail_visibility: loaded.detail_visibility,
            labels: labels_prepared,
            shading: Default::default(),
            graphics,
            saved_viewpoint,
            block_center,
        };
        city.reframe(renderer, camera)
            .map_err(|e| format!("first reframe: {e}"))?;
        Ok(city)
    }

    /// `refresh_inspection_projection` plus the per-frame dynamic updates of
    /// `draw_inspection`, for one camera.
    fn reframe(&mut self, renderer: &Renderer, camera: CameraSample) -> Result<(), String> {
        let detail = self.graphics.detail;
        let distance = u32::from(self.graphics.distance);
        let mut changed = self
            .scene
            .reframe(camera)
            .map_err(|e| format!("scene reframe: {e}"))?;
        if let Some(trees) = &mut self.trees {
            changed.extend(
                trees
                    .reframe(&mut self.scene, camera, detail)
                    .map_err(|e| format!("trees: {e}"))?,
            );
        }
        changed.extend(self.detail_visibility.reframe(
            &mut self.scene,
            camera,
            self.graphics.distance,
        )?);
        if let Some(people) = &self.people {
            changed.extend(
                people
                    .reframe(&mut self.scene, camera, distance)
                    .map_err(|e| format!("people: {e}"))?,
            );
        }
        if let Some(vehicles) = &self.vehicles {
            changed.extend(
                vehicles
                    .reframe(&mut self.scene, camera, distance)
                    .map_err(|e| format!("vehicles: {e}"))?,
            );
            changed.extend(self.scene.set_signal_lanes(vehicles.signal_lanes())?);
        }
        if let Some(transport) = &self.transport {
            changed.extend(
                transport
                    .reframe(&mut self.scene, camera, distance)
                    .map_err(|e| format!("transport: {e}"))?,
            );
        }
        let changed = normal_city_scene_updates(&mut self.scene, camera, Some(detail), changed)
            .map_err(|e| format!("normal updates: {e}"))?;
        for index in changed {
            renderer.update_dynamic_vertices(
                &mut self.prepared,
                index,
                &self.scene.draws[index].borrowed(),
            )?;
        }
        renderer.sync_light_table(
            &mut self.prepared,
            self.scene.light_table(),
            self.scene.light_table_generation(),
        )?;
        let cameras = self
            .scene
            .draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(self.scene.camera))
            .collect::<Vec<_>>();
        renderer.update_cameras(&self.prepared, &cameras, self.scene.fog)
    }

    /// The refresh path of a city snapshot: new logic tick and lighting.
    fn advance_clock(
        &mut self,
        renderer: &Renderer,
        camera: CameraSample,
        tick: u32,
        hour: u32,
        counter: u32,
    ) -> Result<(), String> {
        let mut changed = self.scene.advance_environment(tick, camera.eye)?;
        let daylight = self.scene.advance_daylight_table(hour, counter, camera)?;
        changed.extend(daylight.geometry);
        let changed = normal_city_scene_updates(
            &mut self.scene,
            camera,
            Some(self.graphics.detail),
            changed,
        )?;
        renderer.sync_light_table(
            &mut self.prepared,
            self.scene.light_table(),
            self.scene.light_table_generation(),
        )?;
        for index in changed {
            let draw = &self.scene.draws[index];
            renderer.update_dynamic_surface(
                &mut self.prepared,
                index,
                &draw.borrowed(),
                draw.view_projection.unwrap_or(self.scene.camera),
                self.scene.fog,
            )?;
        }
        Ok(())
    }
}

fn draw_frame(
    renderer: &Renderer,
    frame: &FrameTarget,
    city: &mut City,
    labels: &crate::block_sidewalk_labels::Assets,
    camera: CameraSample,
) -> Result<Vec<u8>, String> {
    city.reframe(renderer, camera)?;
    labels.update(
        renderer,
        &mut city.labels,
        &mut city.shading,
        &city.scene,
        camera,
        city.graphics.distance,
    )?;
    let encoding = std::time::Instant::now();
    renderer.draw_city_with_pavement_labels(
        &frame.world_color_view,
        &frame.world_depth_view,
        &city.prepared,
        &city.labels,
        None,
        &city.scene.city_light_passes(),
    );
    if std::env::var_os("OPENMT2001_GATE_STATS").is_some() {
        let stats = renderer.last_submit_stats();
        eprintln!(
            "city frame gate: submit stats {stats:?} encode+submit {:?}",
            encoding.elapsed()
        );
    }
    frame.finish_world(renderer);
    Ok(readback(renderer, &frame.color))
}

#[test]
#[ignore = "requires supplied v1.4 assets and saves; see campaign/perf"]
fn city_frame_gate() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(run_gate)
        .unwrap()
        .join()
        .unwrap();
}

fn run_gate() {
    // Part of the full original-backed suites, which run every ignored test:
    // without an output directory there is nothing to render for, so do
    // nothing. `campaign/perf/city-gate` always sets the variable.
    let Some(out) = std::env::var_os("OPENMT2001_GATE_OUT").map(PathBuf::from) else {
        eprintln!("city_frame_gate: OPENMT2001_GATE_OUT is not set; nothing to do");
        return;
    };
    fs::create_dir_all(&out).unwrap();
    let png = match list("PNG", "all").first().map(String::as_str) {
        Some("none") => PngMode::None,
        Some("first") => PngMode::First,
        _ => PngMode::All,
    };
    let mut output = Output {
        directory: out,
        index: String::new(),
        png,
        frames: 0,
    };
    let sizes = list("SIZES", "1024x768")
        .into_iter()
        .map(|s| {
            let (w, h) = s.split_once('x').expect("size WxH");
            [w.parse::<u32>().unwrap(), h.parse::<u32>().unwrap()]
        })
        .collect::<Vec<_>>();
    let hours = list("HOURS", "12,19,23")
        .iter()
        .map(|s| s.parse::<u32>().unwrap())
        .collect::<Vec<_>>();
    let poses = list("POSES", "overview,block,tilt")
        .iter()
        .map(|s| Pose::parse(s))
        .collect::<Vec<_>>();
    let series_frames = list("SERIES", "31")[0].parse::<u32>().unwrap();
    let series_hours = list("SERIES_HOURS", "19")
        .iter()
        .map(|s| s.parse::<u32>().unwrap())
        .collect::<Vec<_>>();
    let mut settings = RenderSettings::original();
    settings.apply_cli(None, &list("RENDER", ""));
    assert_eq!(settings.msaa, 1, "the gate runs the single-sample frame");
    let saves = list("SAVES", "fresh,dev2010");

    let scratch = openmt2001::fixtures::ScratchDirectory::new("city-frame-gate");
    let mut inputs = super::camera_producer_live_tests::inputs(scratch.0.join("profile"));
    // The shared test inputs run the strict v1.4 rules; the shipped game uses Modern.
    Arc::get_mut(&mut inputs).unwrap().compatibility = crate::compatibility::Mode::Modern;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let base = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let mut renderer = Renderer::from_device_with_scaled_stars(
        base.device.clone(),
        base.queue.clone(),
        "city frame gate".into(),
        (settings.render_scale != crate::render_settings::RenderScale::Fixed)
            .then_some(crate::frame_target::LOGICAL_SIZE),
        1,
    );
    renderer.set_surface_anisotropy(settings.anisotropy);
    let adapter = base.adapter_name.clone();
    eprintln!(
        "city frame gate: adapter {adapter}; {}",
        settings.startup_line()
    );
    fs::write(
        output.directory.join("meta.txt"),
        format!("adapter\t{adapter}\nrender\t{}\n", settings.startup_line()),
    )
    .unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let presenter = OffscreenPresenter {
        blit: Blit::new(&renderer.device, format),
        device: renderer.device.clone(),
        format,
    };
    let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
    let index =
        openmt2001::archive::ArchiveIndex::parse(&inputs.directory, inputs.archive.len() as u64)
            .unwrap();
    let mut selection = crate::selection::Assets::load(
        &openmt2001::pe::PeImage::with_game_data(&inputs.executable, &inputs.game_data).unwrap(),
        &index,
        &inputs.archive,
    )
    .unwrap();
    inputs.style.apply_blocks(&mut selection.blocks).unwrap();
    let labels = crate::block_sidewalk_labels::Assets::load(
        &index,
        &inputs.archive,
        &inputs.installer,
        &selection.blocks,
        &inputs.style,
    )
    .unwrap();
    drop(image);

    let started = Instant::now();
    for save in &saves {
        for &window in &sizes {
            let load_started = Instant::now();
            let (camera, _) = fresh_city_camera();
            let (reply, result) = mpsc::channel();
            let worker_inputs = inputs.clone();
            let start = if save == "fresh" {
                WorkerStart::Fresh(super::camera_producer_live_tests::setup(&inputs))
            } else {
                let key = format!("GATE_SAVE_{}", save.to_uppercase());
                WorkerStart::Saved(
                    openmt2001::fixtures::path(&key),
                    Some(scratch.0.join(format!("selected-{save}"))),
                )
            };
            std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn(move || worker_inputs.session_worker(start, camera, reply, None))
                .unwrap();
            let loaded = result
                .recv_timeout(std::time::Duration::from_secs(300))
                .unwrap()
                .unwrap_or_else(|_| panic!("load {save} failed"));
            // The worker stays paused: only the loaded snapshot is drawn.
            if let Some(session) = &loaded.fresh_session {
                session.send(FreshRequest::Run(false)).unwrap();
            }
            let session = loaded.fresh_session.clone();
            let tick = loaded.logic_tick.unwrap_or(0);
            let world_size = crate::frame_target::world_logical_size(window, settings.frame_layout);
            let mut city = City::from_loaded(&renderer, loaded, &settings, world_size, &labels)
                .unwrap_or_else(|e| panic!("assemble {save}: {e}"));
            let frame = FrameTarget::for_scale(
                &presenter,
                &renderer,
                settings.render_scale,
                settings.frame_layout,
                window,
            );
            let physical = frame.physical_size();
            eprintln!(
                "city frame gate: {save} {}x{} loaded in {:.1}s; {} draws; frame {}x{}",
                window[0],
                window[1],
                load_started.elapsed().as_secs_f64(),
                city.scene.draws.len(),
                physical[0],
                physical[1],
            );
            let prefix = format!("{save}/{}x{}", window[0], window[1]);
            // Still frames: every hour and pose, lighting at the start of the hour.
            for &hour in &hours {
                for &pose in &poses {
                    let Some(camera) = pose_camera(&city, pose) else {
                        continue;
                    };
                    city.advance_clock(&renderer, camera, tick, hour, 0)
                        .unwrap();
                    let rgba = draw_frame(&renderer, &frame, &mut city, &labels, camera).unwrap();
                    output.record(
                        &format!("{prefix}/still-{hour:02}h-{}", pose.name()),
                        physical,
                        &rgba,
                        true,
                    );
                }
            }
            // Running-clock series: tick and counter advance every frame and the
            // lighting hour rolls over inside the series.
            for &hour in series_hours.iter().filter(|_| series_frames > 0) {
                let camera = pose_camera(&city, Pose::Overview).unwrap();
                for k in 0..series_frames {
                    let counter = 400 + 10 * k;
                    let (lit_hour, counter) = if counter >= 625 {
                        ((hour + 1) % 24, counter - 625)
                    } else {
                        (hour, counter)
                    };
                    city.advance_clock(&renderer, camera, tick + 1 + k, lit_hour, counter)
                        .unwrap();
                    let rgba = draw_frame(&renderer, &frame, &mut city, &labels, camera).unwrap();
                    output.record(
                        &format!("{prefix}/run-{hour:02}h-f{k:02}"),
                        physical,
                        &rgba,
                        k == 0 || k + 1 == series_frames,
                    );
                }
            }
            drop(session);
        }
    }
    eprintln!(
        "city frame gate: {} frames in {:.1}s -> {}",
        output.frames,
        started.elapsed().as_secs_f64(),
        output.directory.display()
    );
}
