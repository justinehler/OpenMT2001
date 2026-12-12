//! The UI pixel-centre shift is written only when a draw's slot does not
//! already hold it; pictures must not depend on what was drawn before.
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

fn panel(renderer: &Renderer, mode: SurfaceMode) -> PreparedScene {
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    // Left of x = 0.2 (in clip space): its edge falls on different sides of
    // the pixel centres with and without the half-pixel shift.
    let vertices = [
        [-1., -1., 0.5, 1., 0.5, 0.25, 0., 0.],
        [0.2, -1., 0.5, 1., 0.5, 0.25, 0., 0.],
        [-1., 1., 0.5, 1., 0.5, 0.25, 0., 0.],
        [0.2, -1., 0.5, 1., 0.5, 0.25, 0., 0.],
        [0.2, 1., 0.5, 1., 0.5, 0.25, 0., 0.],
        [-1., 1., 0.5, 1., 0.5, 0.25, 0., 0.],
    ];
    renderer
        .prepare(
            &[TexturedDraw {
                view_projection: None,
                vertices: &vertices,
                specular: None,
                diffuse_alpha: None,
                light_keys: None,
                mode,
                width: 1,
                height: 1,
                rgba: &[255; 4],
                mipmaps: false,
                secondary: None,
                light_keys: None,
            }],
            identity,
            None,
        )
        .unwrap()
}

fn draw(renderer: &Renderer, scene: &PreparedScene, size: u32) -> Vec<u8> {
    let (color, color_view, depth_view) = target(renderer, size);
    renderer.draw_overlay(&color_view, &depth_view, scene);
    readback(renderer, &color, size)
}

#[test]
fn pixel_centre_cache_never_changes_the_picture() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    for mode in [SurfaceMode::Overlay, SurfaceMode::UiDepth] {
        let fresh = |size| draw(&renderer, &panel(&renderer, mode), size);
        let reused = panel(&renderer, mode);
        // Same scene over alternating target sizes, then after a full camera
        // slot rewrite (which zeroes the shift), then again.
        for size in [16, 16, 32, 16, 32, 32] {
            assert!(
                draw(&renderer, &reused, size) == fresh(size),
                "{mode:?} {size}"
            );
        }
        let camera = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        renderer.update_camera(&reused, 0, camera, None).unwrap();
        assert!(
            draw(&renderer, &reused, 16) == fresh(16),
            "{mode:?} after update_camera"
        );
        renderer.update_cameras(&reused, &[camera], None).unwrap();
        assert!(
            draw(&renderer, &reused, 32) == fresh(32),
            "{mode:?} after update_cameras"
        );
        // The two sizes really differ in the shifted column.
        let (a, b) = (fresh(16), fresh(32));
        assert!(a.len() != b.len());
    }
}
