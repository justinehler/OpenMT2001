use super::*;
use crate::present::Blit;
use openmt2001::render::{SurfaceMode, TexturedDraw};

struct OffscreenPresenter<'a> {
    renderer: &'a Renderer,
    blit: Blit,
    format: wgpu::TextureFormat,
}
impl FramePresenter for OffscreenPresenter<'_> {
    fn scene_view_format(&self) -> wgpu::TextureFormat {
        self.format
    }

    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let device = &self.renderer.device;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        self.blit.binding(device, view, &sampler)
    }
}

fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

fn readback(renderer: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let [width, height] = [texture.width(), texture.height()];
    let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("frame target parity readback"),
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
    let (tx, rx) = std::sync::mpsc::channel();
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

#[test]
fn original_matches_hand_built_single_sample_target() {
    let renderer = renderer();
    // The synthetic textured triangle used by Intro's refresh equivalence test.
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let triangle = [
        [-0.8, -0.8, 0.2, 1., 1., 1., 0., 0.],
        [0.8, -0.8, 0.2, 1., 1., 1., 1., 0.],
        [0., 0.8, 0.2, 1., 1., 1., 0.5, 1.],
    ];
    let draw = TexturedDraw {
        view_projection: Some(identity),
        vertices: &triangle,
        specular: None,
        diffuse_alpha: None,
        mode: SurfaceMode::StaticLit,
        width: 1,
        height: 1,
        rgba: &[180, 80, 20, 255],
        mipmaps: false,
        secondary: None,
    };
    let prepared = renderer.prepare(&[draw], identity, None).unwrap();
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        let presenter = OffscreenPresenter {
            renderer: &renderer,
            blit: Blit::new(&renderer.device, format),
            format,
        };
        let frame = FrameTarget::original(&presenter, &renderer);
        assert_eq!(frame.physical_size(), [1280, 960]);
        // Independent copy of the old Intro descriptors: deliberately do not
        // use FrameTarget's builder or LOGICAL_SIZE for the reference target.
        let make_texture = |format, usage, view_formats: &[wgpu::TextureFormat]| {
            renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hand-built original frame"),
                size: wgpu::Extent3d {
                    width: 1280,
                    height: 960,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats,
            })
        };
        let color = make_texture(
            COLOR_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            &[wgpu::TextureFormat::Rgba8UnormSrgb],
        );
        let depth = make_texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT, &[]);
        let display = color.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        });
        let binding = presenter.image_binding(&display);
        renderer.draw_prepared(
            &color.create_view(&Default::default()),
            &depth.create_view(&Default::default()),
            &prepared,
        );
        renderer.draw_prepared(&frame.color_view, &frame.depth_view, &prepared);
        let reference = readback(&renderer, &color);
        let actual = readback(&renderer, &frame.color);
        assert_eq!(actual.len(), 1280 * 960 * 4);
        assert!(
            actual
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[..3] == [180, 80, 20]),
            "scene must draw visible geometry"
        );
        assert!(
            actual == reference,
            "frame attachment bytes changed for {format:?}"
        );
        let display = |binding| {
            presenter
                .blit
                .capture(&renderer.device, &renderer.queue, binding, 320, 240)
                .unwrap()
        };
        assert!(
            display(&frame.binding).rgba == display(&binding).rgba,
            "display view or binding changed for {format:?}"
        );
    }
}

#[test]
fn physical_size_is_independent_of_logical_size() {
    let renderer = renderer();
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let frame = FrameTarget::new(&presenter, &renderer, [317, 239]);
    assert_eq!(LOGICAL_SIZE, [1280, 960]);
    assert_eq!(frame.physical_size(), [317, 239]);
    let empty = renderer
        .prepare(&[], glam::Mat4::IDENTITY.to_cols_array(), None)
        .unwrap();
    renderer.draw_prepared(&frame.color_view, &frame.depth_view, &empty);
    assert_eq!(readback(&renderer, &frame.color).len(), 317 * 239 * 4);
}
