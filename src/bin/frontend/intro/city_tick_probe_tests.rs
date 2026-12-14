//! Timing probe for the per-frame work a running city repeats on every logic
//! tick (relight, water/cloud update, vertex upload). Prints, does not assert.
//! Run: cargo test --release -p openmt-game --features native --bin game city_tick_probe -- --ignored --nocapture
use super::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires original intro assets and a GPU adapter; timing probe"]
fn city_tick_probe() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let build_file = read("OPENMT2001_BUILD_FILE");
    let suncols = read("OPENMT2001_SUNCOLS");
    let map = read("OPENMT2001_INTRO_MAP");
    let camera = CameraSample {
        eye: [0., 50., 0.],
        target: [0., 50., 1.],
        up: [0., 1., 0.],
        vertical_fov: NORMAL_CITY_VERTICAL_FOV,
    };
    let mut scene = render_scene::assemble(Request {
        build_file: &build_file,
        source: Source::Map(std::str::from_utf8(&map).unwrap()),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(9),
        camera: Some(camera),
        width: crate::frame_target::LOGICAL_SIZE[0],
        height: crate::frame_target::LOGICAL_SIZE[1],
        animated: true,
    })
    .unwrap();
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let vertices: usize = scene.draws.iter().map(|d| d.vertices.len()).sum();
    eprintln!(
        "probe scene: {} draws, {vertices} vertices, {} unique light keys ({:.1} KB table)",
        scene.draws.len(),
        scene.light_key_count(),
        (scene.light_table().len() * 24) as f64 / 1024.0
    );
    let started = Instant::now();
    let mut prepared = renderer
        .prepare(
            &scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>(),
            scene.camera,
            scene.fog,
        )
        .unwrap();
    renderer
        .sync_light_table(
            &mut prepared,
            scene.light_table(),
            scene.light_table_generation(),
        )
        .unwrap();
    eprintln!("prepare (snapshot adoption cost): {:?}", started.elapsed());

    let ticks = 60u32;
    let mut sums = [Duration::ZERO; 5];
    let mut uploaded = 0usize;
    for tick in 0..ticks {
        // One game hour is 625 ticks; sample 60 consecutive ticks of daytime.
        let counter = 100 + tick;
        let t = Instant::now();
        let mut changed = scene.advance_environment(1000 + tick, camera.eye).unwrap();
        sums[0] += t.elapsed();
        let t = Instant::now();
        let daylight = scene.advance_daylight_table(9, counter, camera).unwrap();
        changed.extend(daylight.geometry);
        sums[1] += t.elapsed();
        changed.sort_unstable();
        changed.dedup();
        uploaded += changed
            .iter()
            .map(|&i| scene.draws[i].vertices.len())
            .sum::<usize>();
        let t = Instant::now();
        renderer
            .sync_light_table(
                &mut prepared,
                scene.light_table(),
                scene.light_table_generation(),
            )
            .unwrap();
        for &index in &changed {
            renderer
                .update_dynamic_vertices(&mut prepared, index, &scene.draws[index].borrowed())
                .unwrap();
        }
        sums[2] += t.elapsed();
        let t = Instant::now();
        let cameras = scene
            .draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(scene.camera))
            .collect::<Vec<_>>();
        renderer
            .update_cameras(&prepared, &cameras, scene.fog)
            .unwrap();
        sums[3] += t.elapsed();
        let t = Instant::now();
        let changed = scene.reframe(camera).unwrap();
        sums[4] += t.elapsed();
        let _ = changed;
    }
    let per = |d: Duration| d / ticks;
    eprintln!(
        "per tick: advance_environment {:?}, advance_daylight {:?}, upload of changed draws {:?}, update_cameras {:?}, reframe (camera changed) {:?}; avg vertices uploaded {}",
        per(sums[0]),
        per(sums[1]),
        per(sums[2]),
        per(sums[3]),
        per(sums[4]),
        uploaded / ticks as usize
    );

    // One city pass (what a frame encodes and submits for the world).
    let size = [1280u32, 960];
    let make = |format, usage| {
        renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = make(
        openmt2001::render::COLOR_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let depth = make(
        openmt2001::render::DEPTH_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let (color, depth) = (
        color.create_view(&Default::default()),
        depth.create_view(&Default::default()),
    );
    let lights = scene.city_light_passes();
    let empty = renderer.prepare(&[], scene.camera, scene.fog).unwrap();
    let t = Instant::now();
    for _ in 0..10 {
        renderer.draw_city_with_pavement_labels(&color, &depth, &prepared, &empty, None, &lights);
    }
    eprintln!(
        "one city pass encode+submit (CPU, {} draws): {:?}",
        prepared_len(&scene),
        t.elapsed() / 10
    );
}

fn prepared_len(scene: &Scene) -> usize {
    scene
        .draws
        .iter()
        .filter(|d| !d.borrowed().vertices.is_empty())
        .count()
}
