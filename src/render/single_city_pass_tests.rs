//! The city frame is one world pass: a pass that clears its target makes any
//! earlier pass over the same target invisible, so the city draws only once.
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

#[test]
fn city_pass_alone_matches_the_earlier_discarded_passes() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let white = [255, 255, 255, 255];
    // A left half-plane and a right half-plane at different depths, so the
    // result depends on depth as well as on draw order.
    let triangle = |z: f32, color: [f32; 3], x: f32| {
        [
            [x, -1., z, color[0], color[1], color[2], 0., 0.],
            [x + 2., -1., z, color[0], color[1], color[2], 0., 0.],
            [x, 3., z, color[0], color[1], color[2], 0., 0.],
        ]
    };
    let scene = |vertices: &[[f32; 8]], mode| {
        renderer
            .prepare(
                &[TexturedDraw {
                    view_projection: None,
                    vertices,
                    specular: None,
                    diffuse_alpha: None,
                    light_keys: None,
                    mode,
                    width: 1,
                    height: 1,
                    rgba: &white,
                    mipmaps: false,
                    secondary: None,
                }],
                identity,
                None,
            )
            .unwrap()
    };
    let city = scene(&triangle(0.5, [0., 0.6, 0.], -1.), SurfaceMode::Diagnostic);
    let names = scene(&triangle(0.3, [1., 1., 0.], -0.5), SurfaceMode::Diagnostic);
    let dust = scene(&triangle(0.2, [0.8, 0.2, 0.2], 0.), SurfaceMode::Diagnostic);
    let lights = CityLightPasses::default();
    let size = 16;
    let target = || {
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
    };

    let (old, old_color, old_depth) = target();
    renderer.draw_prepared_with_pavement_labels(&old_color, &old_depth, &city, &names);
    renderer.draw_world_overlay(&old_color, &old_depth, &dust);
    renderer.draw_city_with_pavement_labels(
        &old_color,
        &old_depth,
        &city,
        &names,
        Some(&dust),
        &lights,
    );
    let (new, new_color, new_depth) = target();
    renderer.draw_city_with_pavement_labels(
        &new_color,
        &new_depth,
        &city,
        &names,
        Some(&dust),
        &lights,
    );

    let before = readback(&renderer, &old, size);
    let after = readback(&renderer, &new, size);
    assert!(
        before.chunks(4).any(|p| p[..3] != before[..3]),
        "the scene must paint more than one colour"
    );
    assert!(
        before == after,
        "a single city pass must match the old sequence"
    );
}
