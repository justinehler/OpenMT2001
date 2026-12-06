//! Shared offscreen frontend integration-test capture.
//!
//! Every helper takes the PNG path to write as a string. An absolute path is
//! written as given; a relative one, such as `"frontend/intro.png"`, lands
//! under the `CAPTURE` scratch directory (see [`output_path`]), never under the
//! current directory.
use openmt2001::{
    render::{PreparedScene, Renderer},
    render_scene::Scene,
};
use std::fs;
use std::path::{Path, PathBuf};

/// Resolves where a capture named `path` is written, creating its parent
/// directory.
///
/// Absolute paths are returned unchanged. A relative path is placed under
/// `openmt2001::fixtures::scratch("CAPTURE")`; a leading `work/` is dropped so
/// older names keep their layout. Tests that read a capture back use this to
/// find it.
pub fn output_path(path: &str) -> PathBuf {
    let path = Path::new(path);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        openmt2001::fixtures::scratch("CAPTURE").join(path.strip_prefix("work").unwrap_or(path))
    };
    if let Some(parent) = resolved.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| {
            panic!(
                "cannot create capture directory {}: {error}",
                parent.display()
            )
        });
    }
    resolved
}
pub fn capture(renderer: &Renderer, panel: Option<&PreparedScene>, scene: &Scene, path: &str) {
    capture_impl(
        renderer,
        &[],
        &panel.into_iter().collect::<Vec<_>>(),
        Some(scene),
        None,
        path,
    );
}
pub fn capture_prepared(renderer: &Renderer, scene: &Scene, prepared: &PreparedScene, path: &str) {
    capture_impl(renderer, &[], &[], Some(scene), Some(prepared), path);
}
pub fn capture_standalone(renderer: &Renderer, prepared: &PreparedScene, path: &str) {
    capture_impl(renderer, &[], &[], None, Some(prepared), path);
}
pub fn capture_overlay(
    renderer: &Renderer,
    prepared: &PreparedScene,
    panel: &PreparedScene,
    path: &str,
) {
    capture_impl(renderer, &[], &[panel], None, Some(prepared), path);
}
pub fn capture_scene_overlays(
    renderer: &Renderer,
    scene: &Scene,
    panels: &[&PreparedScene],
    path: &str,
) {
    capture_impl(renderer, &[], panels, Some(scene), None, path);
}
pub fn capture_scene_overlays_at_size(
    renderer: &Renderer,
    scene: &Scene,
    panels: &[&PreparedScene],
    path: &str,
    size: [u32; 2],
) {
    capture_impl_at_size(renderer, &[], panels, Some(scene), None, path, size);
}
pub fn capture_scene_world_overlays(
    renderer: &Renderer,
    scene: &Scene,
    world: &[&PreparedScene],
    panels: &[&PreparedScene],
    path: &str,
) {
    capture_impl(renderer, world, panels, Some(scene), None, path);
}
pub fn capture_prepared_world_overlays(
    renderer: &Renderer,
    prepared: &PreparedScene,
    world: &[&PreparedScene],
    panels: &[&PreparedScene],
    path: &str,
) {
    capture_impl(renderer, world, panels, None, Some(prepared), path);
}
fn capture_impl(
    renderer: &Renderer,
    world: &[&PreparedScene],
    panels: &[&PreparedScene],
    scene: Option<&Scene>,
    prepared: Option<&PreparedScene>,
    path: &str,
) {
    capture_impl_at_size(
        renderer,
        world,
        panels,
        scene,
        prepared,
        path,
        crate::frame_target::LOGICAL_SIZE,
    );
}

pub fn capture_scene_at_size(renderer: &Renderer, scene: &Scene, path: &str, size: [u32; 2]) {
    capture_impl_at_size(renderer, &[], &[], Some(scene), None, path, size);
}

fn capture_impl_at_size(
    renderer: &Renderer,
    world: &[&PreparedScene],
    panels: &[&PreparedScene],
    scene: Option<&Scene>,
    prepared: Option<&PreparedScene>,
    path: &str,
    [width, height]: [u32; 2],
) {
    let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let size = wgpu::Extent3d {
        width,
        height,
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
        openmt2001::render::COLOR_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        openmt2001::render::DEPTH_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let cv = color.create_view(&Default::default());
    let dv = depth.create_view(&Default::default());
    if let Some(prepared) = prepared {
        renderer.draw_prepared(&cv, &dv, prepared);
    } else {
        let scene = scene.expect("unprepared capture requires scene geometry");
        renderer
            .draw_textured(
                &cv,
                &dv,
                &scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>(),
                scene.camera,
                scene.fog,
            )
            .unwrap();
    }
    // OPENMT2001_TEST_BATCH_OVERLAYS=1 records the UI passes into one shared
    // encoder, as the game does; the captured pixels must not change.
    renderer
        .set_batching(std::env::var_os("OPENMT2001_TEST_BATCH_OVERLAYS").is_some_and(|v| v != "0"));
    for geometry in world {
        renderer.draw_world_overlay(&cv, &dv, geometry);
    }
    for panel in panels {
        renderer.draw_overlay(&cv, &dv, panel);
    }
    renderer.set_batching(false);
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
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
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        size,
    );
    renderer.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let mut rgba: Vec<u8> = buffer
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..width as usize * 4].iter().copied())
        .collect();
    buffer.unmap();
    for p in rgba.as_chunks_mut::<4>().0 {
        p[3] = 255;
    }
    let mut png = png::Encoder::new(
        std::io::BufWriter::new(fs::File::create(output_path(path)).unwrap()),
        width,
        height,
    );
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(&rgba).unwrap();
}

/// Capture an actual retained construction record without advancing its state.
pub fn construction_stage(
    session: &openmt2001::session::Session,
    build: &[u8],
    original: openmt2001::render_scene::OriginalAssets<'_>,
    slot: usize,
    path: &str,
) {
    let record = &session.world.buildings[slot];
    let value = |at| f32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    let center = [value(0x58), 0., value(0x60)];
    // Fixed diagnostic camera across stages; this does not activate a game camera mode.
    let camera = openmt2001::flyby::CameraSample {
        vertical_fov: 45.,
        eye: [center[0], 120., center[2] + 100.],
        target: center,
        up: [0., 1., 0.],
    };
    let sun = fs::read(openmt2001::fixtures::path("SUNCOLS")).unwrap();
    let scene = session
        .scene(build, original, &sun, Some(camera), false)
        .unwrap();
    assert!(
        scene
            .inspection_buildings
            .iter()
            .any(|b| b.runtime_slot == Some(slot))
    );
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    capture(&renderer, None, &scene, path);
}

#[test]
fn relative_capture_paths_land_in_scratch_not_the_current_directory() {
    let scratch = openmt2001::fixtures::scratch("CAPTURE");
    let resolved = output_path("frontend/resolver-check.png");
    assert_eq!(resolved, scratch.join("frontend/resolver-check.png"));
    assert!(resolved.parent().unwrap().is_dir());
    assert_eq!(output_path("work/frontend/resolver-check.png"), resolved);
    let absolute = scratch.join("absolute/resolver-check.png");
    assert_eq!(output_path(absolute.to_str().unwrap()), absolute);
}

#[test]
fn unaligned_capture_rows_are_tightly_packed_in_png() {
    let _gpu = crate::gpu_test::guard();
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let empty = renderer
        .prepare(&[], glam::Mat4::IDENTITY.to_cols_array(), None)
        .unwrap();
    let scratch = openmt2001::fixtures::ScratchDirectory::new("CAPTURE");
    let path = scratch.0.join("unaligned.png");
    capture_impl_at_size(
        &renderer,
        &[],
        &[],
        None,
        Some(&empty),
        path.to_str().unwrap(),
        [317, 239],
    );
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!([info.width, info.height], [317, 239]);
    assert_eq!(info.buffer_size(), 317 * 239 * 4);
    // An empty scene is the renderer's opaque clear colour everywhere; row
    // padding left in the PNG would shift or corrupt pixels.
    let background: [u8; 4] = pixels[..4].try_into().unwrap();
    assert_eq!(background[3], 255);
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == background)
    );
    drop(reader);
    fs::remove_file(path).unwrap();
}
