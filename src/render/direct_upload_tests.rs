//! Retained draws updated through the direct staging write hold exactly the
//! bytes a fresh `prepare` of the same data would.
use super::*;

fn readback(renderer: &Renderer, texture: &wgpu::Texture, size: u32) -> Vec<u8> {
    let row = 256;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * size),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(size),
            },
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).unwrap()
        });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    receiver.recv().unwrap().unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    (0..size as usize)
        .flat_map(|y| bytes[y * row as usize..][..size as usize * 4].to_vec())
        .collect()
}

fn target(renderer: &Renderer, size: u32) -> (wgpu::Texture, wgpu::TextureView, wgpu::TextureView) {
    let make = |format, usage| {
        renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size,
                height: size,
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
        COLOR_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = make(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    (color, color_view, depth_view)
}

struct Geometry {
    vertices: Vec<[f32; 8]>,
    specular: Vec<[f32; 3]>,
    alpha: Vec<u8>,
}

fn geometry(seed: u32) -> Geometry {
    let value = |i: u32, k: u32| ((i * 31 + k * 17 + seed * 7) % 97) as f32 / 97.;
    let corners = [
        [-1., -1.],
        [1., -1.],
        [-1., 1.],
        [1., -1.],
        [1., 1.],
        [-1., 1.],
    ];
    let vertices = corners
        .iter()
        .zip(0..)
        .map(|(c, i): (&[f32; 2], u32)| {
            [
                c[0] * 0.9,
                c[1] * 0.9,
                0.5,
                value(i, 1),
                value(i, 2),
                value(i, 3),
                value(i, 4),
                value(i, 5),
            ]
        })
        .collect::<Vec<_>>();
    Geometry {
        specular: (0..6)
            .map(|i| [value(i, 6), value(i, 7), value(i, 8)])
            .collect(),
        alpha: (0..6).map(|i| 128 + (value(i, 9) * 100.) as u8).collect(),
        vertices,
    }
}

fn draw<'a>(g: &'a Geometry, mode: SurfaceMode, pixels: &'a [u8; 4]) -> TexturedDraw<'a> {
    TexturedDraw {
        view_projection: None,
        vertices: &g.vertices,
        specular: Some(&g.specular),
        diffuse_alpha: Some(&g.alpha),
        mode,
        width: 1,
        height: 1,
        rgba: pixels,
        mipmaps: false,
        secondary: None,
    }
}

fn picture(renderer: &Renderer, scene: &PreparedScene) -> Vec<u8> {
    let (color, color_view, depth_view) = target(renderer, 16);
    renderer.draw_prepared(&color_view, &depth_view, scene);
    readback(renderer, &color, 16)
}

#[test]
fn direct_vertex_writes_match_a_fresh_prepare() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let white = [250, 240, 230, 255];
    let (before, after) = (geometry(1), geometry(2));
    for mode in [
        SurfaceMode::Diagnostic,
        SurfaceMode::StaticLit,
        SurfaceMode::TreeFoliage,
    ] {
        let fresh = renderer
            .prepare(&[draw(&after, mode, &white)], identity, None)
            .unwrap();
        let expected = picture(&renderer, &fresh);
        let initial = renderer
            .prepare(&[draw(&before, mode, &white)], identity, None)
            .unwrap();
        assert!(picture(&renderer, &initial) != expected, "{mode:?} premise");
        for path in 0..3 {
            let mut scene = renderer
                .prepare(&[draw(&before, mode, &white)], identity, None)
                .unwrap();
            let after_draw = draw(&after, mode, &white);
            match path {
                0 => renderer
                    .update_surface(&mut scene, 0, &after_draw, identity, None)
                    .unwrap(),
                1 => renderer
                    .update_dynamic_surface(&mut scene, 0, &after_draw, identity, None)
                    .unwrap(),
                _ => renderer
                    .update_dynamic_vertices(&mut scene, 0, &after_draw)
                    .unwrap(),
            }
            assert!(
                picture(&renderer, &scene) == expected,
                "{mode:?} update path {path}"
            );
        }
    }
}

#[test]
fn colour_only_updates_match_a_fresh_prepare() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let white = [250, 240, 230, 255];
    let before = geometry(1);
    let other = geometry(2);
    // Same geometry, UVs and alpha as `before`; only the colours differ.
    let mut after = Geometry {
        vertices: before.vertices.clone(),
        specular: other.specular.clone(),
        alpha: before.alpha.clone(),
    };
    for (vertex, source) in after.vertices.iter_mut().zip(&other.vertices) {
        vertex[3..6].copy_from_slice(&source[3..6]);
    }
    for mode in [
        SurfaceMode::Diagnostic,
        SurfaceMode::StaticLit,
        SurfaceMode::TreeFoliage,
    ] {
        let fresh = renderer
            .prepare(&[draw(&after, mode, &white)], identity, None)
            .unwrap();
        let expected = picture(&renderer, &fresh);
        let mut scene = renderer
            .prepare(&[draw(&before, mode, &white)], identity, None)
            .unwrap();
        assert!(picture(&renderer, &scene) != expected, "{mode:?} premise");
        renderer
            .update_colours(&mut scene, 0, &draw(&after, mode, &white))
            .unwrap();
        assert!(picture(&renderer, &scene) == expected, "{mode:?} colours");
        // A colour update never touches the geometry stream: moving the
        // geometry through it must leave the old geometry in place.
        let moved = geometry(3);
        renderer
            .update_colours(&mut scene, 0, &draw(&moved, mode, &white))
            .unwrap();
        let kept = renderer
            .prepare(
                &[draw(
                    &Geometry {
                        vertices: after
                            .vertices
                            .iter()
                            .zip(&moved.vertices)
                            .map(|(old, new)| {
                                let mut vertex = *old;
                                vertex[3..6].copy_from_slice(&new[3..6]);
                                vertex
                            })
                            .collect(),
                        specular: moved.specular.clone(),
                        alpha: after.alpha.clone(),
                    },
                    mode,
                    &white,
                )],
                identity,
                None,
            )
            .unwrap();
        assert!(
            picture(&renderer, &scene) == picture(&renderer, &kept),
            "{mode:?} geometry stream stays as uploaded"
        );
    }
}

#[test]
fn batched_colour_updates_match_fresh_prepares() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let white = [250, 240, 230, 255];
    let (one, two) = (geometry(1), geometry(2));
    let recoloured = |g: &Geometry, from: &Geometry| Geometry {
        vertices: g
            .vertices
            .iter()
            .zip(&from.vertices)
            .map(|(old, new)| {
                let mut vertex = *old;
                vertex[3..6].copy_from_slice(&new[3..6]);
                vertex
            })
            .collect(),
        specular: from.specular.clone(),
        alpha: g.alpha.clone(),
    };
    let (new_one, new_two) = (recoloured(&one, &two), recoloured(&two, &one));
    let modes = [SurfaceMode::Diagnostic, SurfaceMode::StaticLit];
    let fresh = renderer
        .prepare(
            &[
                draw(&new_one, modes[0], &white),
                draw(&new_two, modes[1], &white),
            ],
            identity,
            None,
        )
        .unwrap();
    let expected = picture(&renderer, &fresh);
    let mut scene = renderer
        .prepare(
            &[draw(&one, modes[0], &white), draw(&two, modes[1], &white)],
            identity,
            None,
        )
        .unwrap();
    assert!(picture(&renderer, &scene) != expected, "premise");
    renderer
        .update_colours_batch(
            &mut scene,
            &[
                (0, draw(&new_one, modes[0], &white)),
                (1, draw(&new_two, modes[1], &white)),
            ],
        )
        .unwrap();
    assert!(picture(&renderer, &scene) == expected, "batched colours");
}
