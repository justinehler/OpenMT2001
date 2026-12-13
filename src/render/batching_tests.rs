//! Batched overlay passes must leave every pixel exactly as one submit per pass does.
use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

const SIDE: u32 = 64;

fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

fn camera() -> [f32; 16] {
    let side = SIDE as f32;
    [
        2. / side,
        0.,
        0.,
        0.,
        0.,
        -2. / side,
        0.,
        0.,
        0.,
        0.,
        1.,
        0.,
        -1.,
        1.,
        0.,
        1.,
    ]
}

fn quad(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    depth: f32,
    color: [f32; 3],
) -> [[f32; 8]; 6] {
    let corner = |x: f32, y: f32, u: f32, v: f32| [x, y, depth, color[0], color[1], color[2], u, v];
    let a = corner(left, top, 0., 0.);
    let b = corner(right, top, 1., 0.);
    let c = corner(right, bottom, 1., 1.);
    let d = corner(left, bottom, 0., 1.);
    [a, b, c, a, c, d]
}

fn draw<'a>(vertices: &'a [[f32; 8]], mode: SurfaceMode) -> TexturedDraw<'a> {
    TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba: &[255; 4],
        mipmaps: false,
        secondary: None,
    }
}

fn read(renderer: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let stride = (SIDE * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("batching readback"),
        size: u64::from(stride * SIDE),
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
                rows_per_image: Some(SIDE),
            },
        },
        texture.size(),
    );
    renderer.queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).unwrap();
        });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    receiver.recv().unwrap().unwrap();
    let bytes = buffer
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..SIDE as usize * 4].iter().copied())
        .collect();
    buffer.unmap();
    bytes
}

/// One frame with every kind of ordering hazard: scenes drawn twice with
/// different contents in between, a camera rewrite, a depth-tested world
/// overlay (a non-batched submit between batched ones) and an overlay that
/// clears depth. Returns the pixels and the number of queue submissions.
fn frame(renderer: &Renderer, batching: bool) -> (Vec<u8>, u32) {
    let submits = Arc::new(AtomicU32::new(0));
    let counter = submits.clone();
    let mut renderer_with_hook = renderer_clone(renderer);
    renderer_with_hook.submission_profile = Some(Arc::new(move |_, _| {
        counter.fetch_add(1, Ordering::Relaxed);
    }));
    let renderer = &renderer_with_hook;
    renderer.set_batching(batching);
    let extent = wgpu::Extent3d {
        width: SIDE,
        height: SIDE,
        depth_or_array_layers: 1,
    };
    let make = |format, usage| {
        renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = make(
        COLOR_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = make(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let (color_view, depth_view) = (
        color.create_view(&Default::default()),
        depth.create_view(&Default::default()),
    );
    let background = quad(0., 0., 64., 64., 0.9, [0.1, 0.2, 0.3]);
    let first = quad(4., 4., 40., 20., 0.5, [1., 0., 0.]);
    let second = quad(20., 12., 60., 36., 0.4, [0., 1., 0.]);
    let moved = quad(10., 30., 50., 60., 0.5, [0., 0., 1.]);
    let world = quad(30., 2., 62., 50., 0.2, [1., 1., 0.]);
    let mask = quad(0., 40., 64., 48., 0.3, [1., 0., 1.]);
    let recoloured = quad(0., 40., 64., 48., 0.3, [0., 1., 1.]);
    let base = renderer
        .prepare(
            &[draw(&background, SurfaceMode::StaticOpaque)],
            camera(),
            None,
        )
        .unwrap();
    let mut a = renderer
        .prepare(&[draw(&first, SurfaceMode::Overlay)], camera(), None)
        .unwrap();
    let b = renderer
        .prepare(&[draw(&second, SurfaceMode::UiDepth)], camera(), None)
        .unwrap();
    let w = renderer
        .prepare(&[draw(&world, SurfaceMode::StaticOpaque)], camera(), None)
        .unwrap();
    let mut m = renderer
        .prepare(&[draw(&mask, SurfaceMode::Overlay)], camera(), None)
        .unwrap();
    submits.store(0, Ordering::Relaxed);
    renderer.draw_prepared(&color_view, &depth_view, &base);
    renderer.draw_world_overlay(&color_view, &depth_view, &w);
    renderer.draw_overlay(&color_view, &depth_view, &a);
    renderer.draw_overlay(&color_view, &depth_view, &b);
    // The same retained scene gets different contents between two draws.
    renderer
        .update_surface(
            &mut a,
            0,
            &draw(&moved, SurfaceMode::Overlay),
            camera(),
            None,
        )
        .unwrap();
    renderer.draw_overlay(&color_view, &depth_view, &a);
    renderer.update_camera(&b, 0, camera(), None).unwrap();
    renderer.draw_overlay(&color_view, &depth_view, &b);
    renderer.draw_overlay(&color_view, &depth_view, &m);
    renderer.draw_overlay(&color_view, &depth_view, &m);
    // Colour-stream-only rewrite of a scene already recorded in the batch must flush first
    // so the earlier draw still observes the original magenta colour, not cyan.
    renderer
        .update_colours(&mut m, 0, &draw(&recoloured, SurfaceMode::Overlay))
        .unwrap();
    renderer.flush_batch();
    let pixels = read(renderer, &color);
    (pixels, submits.load(Ordering::Relaxed))
}

fn renderer_clone(renderer: &Renderer) -> Renderer {
    Renderer::from_device(
        renderer.device.clone(),
        renderer.queue.clone(),
        renderer.adapter_name.clone(),
    )
}

#[test]
fn batched_overlay_frames_equal_one_submit_per_pass_and_use_fewer_submits() {
    let renderer = renderer();
    let (immediate, immediate_submits) = frame(&renderer, false);
    let (batched, batched_submits) = frame(&renderer, true);
    assert!(
        immediate == batched,
        "batched overlay frame differs from the one-submit-per-pass frame"
    );
    // The frame is not trivially empty: every overlay colour and a background are present.
    for (name, rgb) in [
        ("red overlay", [255u8, 0, 0]),
        ("green ui", [0, 255, 0]),
        ("moved blue overlay", [0, 0, 255]),
        ("mask", [255, 0, 255]),
    ] {
        assert!(
            immediate
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[..3] == rgb),
            "{name} missing from the frame"
        );
    }
    let colours: std::collections::HashSet<_> = immediate
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    assert!(
        colours.len() >= 5,
        "only {} distinct colours",
        colours.len()
    );
    assert!(
        batched_submits < immediate_submits,
        "{batched_submits} batched submits vs {immediate_submits} immediate"
    );
}

#[test]
fn coalesced_overlay_passes_share_render_pass_and_preserve_depth_barriers() {
    let renderer = renderer();
    let run = |batching: bool, with_ui_depth: bool| -> (Vec<u8>, u32) {
        let mut r = renderer_clone(&renderer);
        r.set_batching(batching);
        r.set_aspect_ui(true);
        let extent = wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        };
        let make = |format, usage| {
            r.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = make(
            COLOR_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let depth = make(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let (color_view, depth_view) = (
            color.create_view(&Default::default()),
            depth.create_view(&Default::default()),
        );
        let bg = quad(0., 0., 64., 64., 0.9, [0.1, 0.1, 0.2]);
        let full = quad(0., 0., 64., 16., 0.5, [0.9, 0.2, 0.2]);
        let q1 = quad(4., 4., 44., 44., 0.2, [0.2, 0.9, 0.2]);
        let q2 = quad(20., 20., 60., 60., 0.8, [0.2, 0.3, 0.9]);
        let q3 = quad(12., 36., 52., 58., 0.5, [0.9, 0.9, 0.1]);

        let base = r
            .prepare(&[draw(&bg, SurfaceMode::StaticOpaque)], camera(), None)
            .unwrap();
        r.draw_prepared(&color_view, &depth_view, &base);

        if with_ui_depth {
            // Two consecutive UiDepth overlays: the second has a FARTHER depth (0.8 > 0.2)
            // and must still overwrite the first because each UiDepth overlay pass clears
            // the depth buffer. They must NOT coalesce into one render pass.
            let d1 = r
                .prepare(&[draw(&q1, SurfaceMode::UiDepth)], camera(), None)
                .unwrap();
            let d2 = r
                .prepare(&[draw(&q2, SurfaceMode::UiDepth)], camera(), None)
                .unwrap();
            r.draw_overlay(&color_view, &depth_view, &d1);
            r.draw_overlay(&color_view, &depth_view, &d2);
            r.flush_batch();
        } else {
            // Four consecutive SurfaceMode::Overlay draws, mixing full-window and
            // aspect-fitted UI viewports, must coalesce into a single render pass.
            let s0 = r
                .prepare(&[draw(&full, SurfaceMode::Overlay)], camera(), None)
                .unwrap();
            let s1 = r
                .prepare(&[draw(&q1, SurfaceMode::Overlay)], camera(), None)
                .unwrap();
            let s2 = r
                .prepare(&[draw(&q2, SurfaceMode::Overlay)], camera(), None)
                .unwrap();
            let s3 = r
                .prepare(&[draw(&q3, SurfaceMode::Overlay)], camera(), None)
                .unwrap();
            r.draw_full_window_overlay(&color_view, &depth_view, &s0);
            r.draw_overlay(&color_view, &depth_view, &s1);
            r.draw_overlay(&color_view, &depth_view, &s2);
            r.draw_overlay(&color_view, &depth_view, &s3);
            r.flush_batch();
        }
        (read(&r, &color), r.last_batch_render_passes.get())
    };

    let (unbatched_overlays, _) = run(false, false);
    let (batched_overlays, overlay_passes) = run(true, false);
    assert_eq!(
        batched_overlays, unbatched_overlays,
        "coalesced Overlay passes must be bit-identical to unbatched draws"
    );
    assert_eq!(
        overlay_passes, 1,
        "consecutive SurfaceMode::Overlay draws should coalesce into 1 render pass"
    );

    let (unbatched_depth, _) = run(false, true);
    let (batched_depth, depth_passes) = run(true, true);
    assert_eq!(
        batched_depth, unbatched_depth,
        "consecutive UiDepth passes must preserve per-pass depth clear"
    );
    assert_eq!(
        depth_passes, 2,
        "consecutive UiDepth draws must stay in separate render passes"
    );
}
