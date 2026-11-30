//! Check retained snapshot uploads against freshly prepared GPU data.
use super::*;
use sha2::{Digest, Sha256};

#[cfg(test)]
fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    eprintln!("SNAPSHOT_REFRESH adapter={}", renderer.adapter_name);
    renderer
}

fn gpu_bytes(renderer: &Renderer, scene: &PreparedScene) -> Vec<u8> {
    let size: u64 = scene
        .draws
        .iter()
        .map(|d| u64::from(d.count) * 56 + 96)
        .sum();
    if size == 0 {
        return Vec::new();
    }
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot equivalence readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    let mut at = 0;
    for draw in &scene.draws {
        let bytes = u64::from(draw.count) * 56;
        if bytes != 0 {
            encoder.copy_buffer_to_buffer(&draw.vertices, 0, &buffer, at, bytes);
            at += bytes;
        }
        encoder.copy_buffer_to_buffer(&draw.camera, draw.camera_offset, &buffer, at, 96);
        at += 96;
    }
    renderer.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).unwrap();
    });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let result = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    buffer.unmap();
    result
}

pub fn assert_same(renderer: &Renderer, full: &PreparedScene, retained: &PreparedScene) -> String {
    assert_eq!(full.draws.len(), retained.draws.len());
    let mut pairs = Vec::new();
    for (index, (a, b)) in full.draws.iter().zip(&retained.draws).enumerate() {
        assert_eq!(
            (a.mode, a.count, a.world_overlay),
            (b.mode, b.count, b.world_overlay),
            "draw {index}"
        );
        for (a, b) in [
            (Some(&a.texture), Some(&b.texture)),
            (
                a.secondary.as_ref().map(|i| &i.0),
                b.secondary.as_ref().map(|i| &i.0),
            ),
        ] {
            match (a, b) {
                (Some(a), Some(b)) if a != b => {
                    if !pairs.iter().any(|(x, y)| x == a && y == b) {
                        pairs.push((a.clone(), b.clone()));
                    }
                }
                (None, None) | (Some(_), Some(_)) => (),
                _ => panic!("draw {index} secondary presence"),
            }
        }
        assert_eq!(a.sampler, b.sampler, "draw {index} sampler");
    }
    assert_texture_pixels(renderer, &pairs);
    let a = gpu_bytes(renderer, full);
    let b = gpu_bytes(renderer, retained);
    assert!(
        a == b,
        "ordered vertex/camera bytes differ at {:?}",
        a.iter().zip(&b).position(|(a, b)| a != b)
    );
    format!("{:x}", Sha256::digest(&a))
}

// The working set can exceed the upload cache. Compare every mip's actual GPU
// pixels when equal source images happen to occupy different texture objects.
fn assert_texture_pixels(renderer: &Renderer, pairs: &[(wgpu::Texture, wgpu::Texture)]) {
    if pairs.is_empty() {
        return;
    }
    let mut size = 0;
    let mut regions = Vec::new();
    for (index, (a, b)) in pairs.iter().enumerate() {
        assert_eq!(
            (a.width(), a.height(), a.mip_level_count(), a.format()),
            (b.width(), b.height(), b.mip_level_count(), b.format())
        );
        for level in 0..a.mip_level_count() {
            let width = (a.width() >> level).max(1);
            let height = (a.height() >> level).max(1);
            let stride = (width * 4).div_ceil(256) * 256;
            let length = u64::from(stride) * u64::from(height);
            regions.push((index, level, width, height, stride, size, size + length));
            size += length * 2;
        }
    }
    assert!(
        size <= renderer.device.limits().max_buffer_size,
        "texture readback allocation"
    );
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot material parity"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    for &(index, level, width, height, stride, a, b) in &regions {
        for (texture, offset) in [(&pairs[index].0, a), (&pairs[index].1, b)] {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(stride),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    renderer.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).unwrap();
    });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    for &(index, level, width, height, stride, a, b) in &regions {
        for row in 0..height {
            let a = (a + u64::from(row) * u64::from(stride)) as usize;
            let b = (b + u64::from(row) * u64::from(stride)) as usize;
            assert!(
                bytes[a..a + width as usize * 4] == bytes[b..b + width as usize * 4],
                "texture {index} mip {level} row {row}"
            );
        }
    }
    drop(bytes);
    buffer.unmap();
}

pub fn capture(renderer: &Renderer, scene: &PreparedScene, width: u32, height: u32) -> Vec<u8> {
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
        COLOR_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
    renderer.draw_prepared(
        &color.create_view(&Default::default()),
        &depth.create_view(&Default::default()),
        scene,
    );
    let stride = (width * 4).div_ceil(256) * 256;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        color.as_image_copy(),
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
        tx.send(r).unwrap();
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

#[test]
fn material_and_layout_changes_match_fresh_preparation() {
    let mut r = renderer();
    let vertices = [[0., 0., 0., 1., 1., 1., 0., 0.]; 6];
    let red = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    let mut draw = TexturedDraw {
        view_projection: None,
        mode: SurfaceMode::StaticLit,
        vertices: &vertices[..3],
        specular: None,
        diffuse_alpha: None,
        width: 1,
        height: 1,
        rgba: &red,
        mipmaps: false,
        secondary: None,
    };
    let camera = glam::Mat4::IDENTITY.to_cols_array();
    let mut retained = r.prepare(&[draw], camera, None).unwrap();
    let allocation = retained.draws[0].vertices.clone();
    let binding = retained.draws[0].bind_group.clone();
    let mut previous = vec![draw];
    r.refresh_prepared_from(&mut retained, &previous, &[draw], camera, None)
        .unwrap();
    assert_eq!(allocation, retained.draws[0].vertices);
    assert_eq!(binding, retained.draws[0].bind_group);
    for change in 0..5 {
        match change {
            0 => draw.vertices = &vertices,
            1 => draw.rgba = &green,
            2 => draw.mode = SurfaceMode::StaticOpaque,
            3 => draw.vertices = &vertices[..0],
            _ => draw.vertices = &vertices[..3],
        }
        let camera =
            glam::Mat4::from_translation(glam::vec3(change as f32, 0., 0.)).to_cols_array();
        let fog = Some(EyeFog {
            color: 0xff123456,
            start: 10.,
            end: 100.,
        });
        r.refresh_prepared_from(&mut retained, &previous, &[draw], camera, fog)
            .unwrap();
        let full = r.prepare(&[draw], camera, fog).unwrap();
        assert_same(&r, &full, &retained);
        previous = vec![draw];
    }
    let uv = [[0., 0.]; 6];
    draw.mode = SurfaceMode::FacadeBlend;
    draw.secondary = Some(SecondaryTexture {
        uv: &uv[..3],
        diffuse_alpha: 127,
        width: 1,
        height: 1,
        rgba: &red,
        mipmaps: false,
    });
    for pixels in [&red, &green] {
        draw.secondary.as_mut().unwrap().rgba = pixels;
        r.refresh_prepared_from(&mut retained, &previous, &[draw], camera, None)
            .unwrap();
        assert_same(&r, &r.prepare(&[draw], camera, None).unwrap(), &retained);
        previous = vec![draw];
    }
    r.refresh_prepared_from(&mut retained, &previous, &[draw, draw], camera, None)
        .unwrap();
    assert_same(
        &r,
        &r.prepare(&[draw, draw], camera, None).unwrap(),
        &retained,
    );
    // The frontend retains these handles until all later UI validation passes.
    // A rejected snapshot must be able to restore the previous shared bytes.
    let mut rejected = retained.clone();
    let old_draws = [draw, draw];
    let mut changed_draw = draw;
    changed_draw.vertices = &vertices[..3];
    let changed_uv = [[1., 0.]; 3];
    changed_draw.secondary.as_mut().unwrap().uv = &changed_uv;
    r.refresh_prepared_from(
        &mut rejected,
        &old_draws,
        &[changed_draw, draw],
        camera,
        None,
    )
    .unwrap();
    r.refresh_prepared_from(&mut retained, &old_draws, &old_draws, camera, None)
        .unwrap();
    assert_same(&r, &r.prepare(&old_draws, camera, None).unwrap(), &retained);
    let allocation = retained.draws[0].vertices.clone();
    r.set_texture_overrides(None);
    r.refresh_prepared_from(&mut retained, &[draw, draw], &[draw, draw], camera, None)
        .unwrap();
    assert_ne!(
        allocation, retained.draws[0].vertices,
        "material-setting invalidation"
    );
    assert_same(
        &r,
        &r.prepare(&[draw, draw], camera, None).unwrap(),
        &retained,
    );
    let previous_draws = [draw, draw];
    let mip_pixels = [0, 255, 0, 255].repeat(4);
    draw.mode = SurfaceMode::StaticLit;
    draw.secondary = None;
    draw.width = 2;
    draw.height = 2;
    draw.mipmaps = true;
    draw.rgba = &mip_pixels;
    r.refresh_prepared_from(&mut retained, &previous_draws, &[draw, draw], camera, None)
        .unwrap();
    r.set_surface_anisotropy(4);
    r.refresh_prepared_from(&mut retained, &[draw, draw], &[draw, draw], camera, None)
        .unwrap();
    assert_same(
        &r,
        &r.prepare(&[draw, draw], camera, None).unwrap(),
        &retained,
    );
    let directory = crate::texture_override::test_support::TempDirectory::new();
    let key = crate::texture_override::key(draw.width, draw.height, draw.rgba);
    directory.png(
        &key,
        4,
        4,
        png::ColorType::Rgba,
        &[255, 0, 0, 255].repeat(16),
    );
    r.set_texture_overrides(Some(crate::texture_override::OverrideIndex::new(
        &directory.0,
    )));
    r.refresh_prepared_from(&mut retained, &[draw, draw], &[draw, draw], camera, None)
        .unwrap();
    directory.png(
        &key,
        4,
        4,
        png::ColorType::Rgba,
        &[0, 0, 255, 255].repeat(16),
    );
    // Exercise the existing file-lookup seam after its upload cache is evicted.
    *r.texture_cache.borrow_mut() = TextureCache::default();
    r.refresh_prepared_from(&mut retained, &[draw, draw], &[draw, draw], camera, None)
        .unwrap();
    assert_same(
        &r,
        &r.prepare(&[draw, draw], camera, None).unwrap(),
        &retained,
    );
}

#[test]
#[ignore = "requires developed-city assets and a GPU; snapshot resource parity"]
fn developed_city_snapshot_refresh_matches_full_gpu_data() {
    use crate::render_scene::{self, OriginalAssets, Request, Source};
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build_file = read("BUILD_FILE");
    let suncols = read("SUNCOLS");
    let save = read("DEVELOPED_2010_SAVE");
    let cameras = [
        ([600., 400., 600.], [0.; 3]),
        ([-250., 150., 100.], [0.; 3]),
        ([100., 80., -200.], [0.; 3]),
    ]
    .map(|(eye, target)| crate::flyby::CameraSample {
        eye,
        target,
        up: [0., 1., 0.],
        vertical_fov: 45.,
    });
    let seed = render_scene::assemble(Request {
        build_file: &build_file,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(9),
        camera: Some(cameras[0]),
        width: 1024,
        height: 768,
        animated: true,
    })
    .unwrap();
    let r = renderer();
    let mut retained = PreparedScene::default();
    let mut previous_scene: Option<render_scene::Scene> = None;
    for hour in [9, 21] {
        for (camera_index, camera) in cameras.into_iter().enumerate() {
            let mut previous = None;
            // Repeated inputs, then changed discrete light step, then simulation tick.
            // The CPU scene is frozen during each old/new GPU comparison.
            for (step, (counter, tick)) in [(100, 100), (100, 100), (140, 100), (140, 101)]
                .into_iter()
                .enumerate()
            {
                let mut scene = seed.clone();
                scene.advance_environment(tick, camera.eye).unwrap();
                scene.advance_daylight(hour, counter, camera).unwrap();
                scene.reframe(camera).unwrap();
                let draws = scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>();
                let previous_draws = previous_scene
                    .as_ref()
                    .map(|s| s.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>())
                    .unwrap_or_default();
                r.refresh_prepared_from(
                    &mut retained,
                    &previous_draws,
                    &draws,
                    scene.camera,
                    scene.fog,
                )
                .unwrap();
                let full = r.prepare(&draws, scene.camera, scene.fog).unwrap();
                let digest = assert_same(&r, &full, &retained);
                if let Some(previous) = &previous {
                    if step == 1 {
                        assert_eq!(&digest, previous, "unchanged inputs");
                    } else {
                        assert_ne!(&digest, previous, "light/tick invalidation");
                    }
                }
                previous = Some(digest.clone());
                eprintln!(
                    "SNAPSHOT_IDENTITY hour={hour} camera={camera_index} step={step} counter={counter} tick={tick} sha256={digest}"
                );
                if camera_index == 0 && step == 3 {
                    let before = capture(&r, &full, 1024, 768);
                    let after = capture(&r, &retained, 1024, 768);
                    assert!(before == after, "paused snapshot pixels differ hour={hour}");
                    for (name, pixels) in [("before", before), ("after", after)] {
                        let path = crate::fixtures::scratch("snapshot-refresh")
                            .join(format!("{hour}-{name}.png"));
                        let file = std::fs::File::create(&path).unwrap();
                        let mut encoder = png::Encoder::new(file, 1024, 768);
                        encoder.set_color(png::ColorType::Rgba);
                        encoder.set_depth(png::BitDepth::Eight);
                        encoder
                            .write_header()
                            .unwrap()
                            .write_image_data(&pixels)
                            .unwrap();
                        eprintln!("SNAPSHOT_CAPTURE {}", path.display());
                    }
                }
                previous_scene = Some(scene);
            }
        }
    }
}
