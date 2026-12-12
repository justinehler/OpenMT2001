use super::*;
use crate::present::Blit;
use openmt2001::render::{SurfaceMode, TexturedDraw};

#[path = "auction_projection_tests.rs"]
mod auction_projection_tests;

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

fn renderer(_gpu: &crate::gpu_test::Guard) -> Renderer {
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
    let _gpu = crate::gpu_test::guard();
    let original_renderer = renderer(&_gpu);
    let renderer = Renderer::from_device_with_scaled_stars(
        original_renderer.device.clone(),
        original_renderer.queue.clone(),
        "explicit 1x offscreen test".into(),
        None,
        1,
    );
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
        light_keys: None,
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
        let mut frame = FrameTarget::for_scale(
            &presenter,
            &renderer,
            RenderScale::Fixed,
            crate::render_settings::FrameLayout::Pillarbox,
            [1920, 1080],
        );
        frame.set_post_aa(&renderer, PostAa::Off);

        let original = FrameTarget::original(&presenter, &renderer);
        assert_eq!(frame.physical_size(), [1280, 960]);
        assert_eq!(renderer.sample_count(), 1);
        assert!(frame.multisampled_color.is_none());
        assert!(frame._ui_depth.is_none());
        assert_eq!(frame.color.sample_count(), 1);
        assert_eq!(frame.depth_view.texture().sample_count(), 1);
        frame.finish_world(&renderer);
        assert!(frame.fxaa.is_none());
        // Original's resolve is a no-op, including before any drawing.
        frame.resolve_world(&renderer);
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
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &prepared);
        frame.finish_world(&renderer);
        frame.resolve_world(&renderer);
        let original_prepared = original_renderer.prepare(&[draw], identity, None).unwrap();
        original_renderer.draw_prepared(
            &original.world_color_view,
            &original.world_depth_view,
            &original_prepared,
        );
        assert_eq!(
            readback(&renderer, &frame.color),
            readback(&renderer, &original.color)
        );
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
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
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
    renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &empty);
    assert_eq!(readback(&renderer, &frame.color).len(), 317 * 239 * 4);
}

#[test]
fn concurrent_frame_fixtures_create_render_and_drop_independent_devices() {
    let start = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for width in 17..21 {
            let start = &start;
            scope.spawn(move || {
                start.wait();
                let gpu = crate::gpu_test::guard();
                let renderer = renderer(&gpu);
                let presenter = OffscreenPresenter {
                    renderer: &renderer,
                    blit: Blit::new(&renderer.device, COLOR_FORMAT),
                    format: COLOR_FORMAT,
                };
                let frame = FrameTarget::new(&presenter, &renderer, [width, 13]);
                let empty = renderer
                    .prepare(&[], glam::Mat4::IDENTITY.to_cols_array(), None)
                    .unwrap();
                renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &empty);
                let pixels = readback(&renderer, &frame.color);
                assert_eq!(pixels.len(), width as usize * 13 * 4);
                assert_eq!(pixels[3], 255);
                assert!(
                    pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|pixel| pixel == &pixels[..4])
                );
            });
        }
    });
}

#[test]
fn render_scale_dimensions_and_limits() {
    assert_eq!(
        physical_size(
            RenderScale::Fixed,
            crate::render_settings::FrameLayout::Pillarbox,
            [1920, 1080],
            8192
        ),
        LOGICAL_SIZE
    );
    assert_eq!(
        physical_size(
            RenderScale::Factor(2.),
            crate::render_settings::FrameLayout::Pillarbox,
            [1920, 1080],
            8192
        ),
        [2560, 1920]
    );
    assert_eq!(
        physical_size(
            RenderScale::Factor(0.5),
            crate::render_settings::FrameLayout::Pillarbox,
            [1920, 1080],
            8192
        ),
        [640, 480]
    );
    assert_eq!(
        physical_size(
            RenderScale::Factor(1.234),
            crate::render_settings::FrameLayout::Pillarbox,
            [1, 1],
            8192
        ),
        [1580, 1185]
    );
    assert_eq!(
        physical_size(
            RenderScale::Native,
            crate::render_settings::FrameLayout::Pillarbox,
            [1920, 1080],
            8192
        ),
        [1440, 1080]
    );
    assert_eq!(
        physical_size(
            RenderScale::Native,
            crate::render_settings::FrameLayout::Pillarbox,
            [3840, 2160],
            2048
        ),
        [2048, 1536]
    );
    for window in [[0, 0], [0, 1080], [1920, 0], [1, 1]] {
        assert_eq!(
            physical_size(
                RenderScale::Native,
                crate::render_settings::FrameLayout::Pillarbox,
                window,
                8192
            ),
            [1, 1]
        );
    }
}

#[test]
fn fixed_capture_is_original_and_only_native_rebuilds_on_resize() {
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let empty = renderer
        .prepare(&[], glam::Mat4::IDENTITY.to_cols_array(), None)
        .unwrap();
    let original = FrameTarget::original(&presenter, &renderer);
    let mut fixed = FrameTarget::for_scale(
        &presenter,
        &renderer,
        RenderScale::Fixed,
        crate::render_settings::FrameLayout::Pillarbox,
        [1920, 1080],
    );
    renderer.draw_prepared(
        &original.world_color_view,
        &original.world_depth_view,
        &empty,
    );
    renderer.draw_prepared(&fixed.world_color_view, &fixed.world_depth_view, &empty);
    assert_eq!(
        readback(&renderer, &fixed.color),
        readback(&renderer, &original.color)
    );
    let texture = fixed.color.clone();
    for scale in [RenderScale::Fixed, RenderScale::Factor(2.)] {
        fixed.resize(
            &presenter,
            &renderer,
            scale,
            crate::render_settings::FrameLayout::Pillarbox,
            [800, 600],
        );
        assert_eq!(fixed.color, texture);
    }
    fixed.resize(
        &presenter,
        &renderer,
        RenderScale::Native,
        crate::render_settings::FrameLayout::Pillarbox,
        [1920, 1080],
    );
    assert_eq!(fixed.physical_size(), [1440, 1080]);
    assert_ne!(fixed.color, texture);
    let texture = fixed.color.clone();
    fixed.resize(
        &presenter,
        &renderer,
        RenderScale::Native,
        crate::render_settings::FrameLayout::Pillarbox,
        [1920, 1080],
    );
    assert_eq!(fixed.color, texture);
    fixed.resize(
        &presenter,
        &renderer,
        RenderScale::Native,
        crate::render_settings::FrameLayout::Pillarbox,
        [0, 0],
    );
    assert_eq!(fixed.physical_size(), [1, 1]);
}

#[test]
fn double_scale_preserves_scene_and_star_size() {
    let _gpu = crate::gpu_test::guard();
    let original_renderer = renderer(&_gpu);
    let scaled_renderer = Renderer::from_device_with_scaled_stars(
        original_renderer.device.clone(),
        original_renderer.queue.clone(),
        "scaled offscreen test".into(),
        Some(LOGICAL_SIZE),
        1,
    );
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let triangle = [
        [-0.8, -0.8, 0.2, 1., 1., 1., 0., 0.],
        [0.8, -0.8, 0.2, 1., 1., 1., 1., 0.],
        [0., 0.8, 0.2, 1., 1., 1., 0.5, 1.],
    ];
    // Pixel centres make each original star correspond to a complete 2x2 block.
    let stars = [[
        2. * 64.5 / 1280. - 1.,
        1. - 2. * 48.5 / 960.,
        0.1,
        1.,
        1.,
        1.,
        0.,
        0.,
    ]];
    let triangle_draw = TexturedDraw {
        view_projection: Some(identity),
        vertices: &triangle,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode: SurfaceMode::StaticLit,
        width: 1,
        height: 1,
        rgba: &[180, 80, 20, 255],
        mipmaps: false,
        secondary: None,
    };
    let draws = [
        triangle_draw,
        TexturedDraw {
            vertices: &stars,
            mode: SurfaceMode::Stars,
            rgba: &[255; 4],
            ..triangle_draw
        },
    ];
    let capture = |renderer: &Renderer, scale| {
        let presenter = OffscreenPresenter {
            renderer,
            blit: Blit::new(&renderer.device, COLOR_FORMAT),
            format: COLOR_FORMAT,
        };
        let frame = FrameTarget::for_scale(
            &presenter,
            renderer,
            scale,
            crate::render_settings::FrameLayout::Pillarbox,
            LOGICAL_SIZE,
        );
        let prepared = renderer.prepare(&draws, identity, None).unwrap();
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &prepared);
        (frame.physical_size(), readback(renderer, &frame.color))
    };
    let (size, original) = capture(&original_renderer, RenderScale::Fixed);
    assert_eq!(size, LOGICAL_SIZE);
    let (_, fixed) = capture(&original_renderer, RenderScale::Fixed);
    assert_eq!(fixed, original);
    let (size, scaled) = capture(&scaled_renderer, RenderScale::Factor(2.));
    assert_eq!(size, [2560, 1920]);
    let mut total_error = 0u64;
    let mut max_error = 0;
    for y in 0..960 {
        for x in 0..1280 {
            for channel in 0..4 {
                let average = ((0..2)
                    .flat_map(|dy| (0..2).map(move |dx| (dy, dx)))
                    .map(|(dy, dx)| {
                        u32::from(scaled[((y * 2 + dy) * 2560 + x * 2 + dx) * 4 + channel])
                    })
                    .sum::<u32>()
                    + 2)
                    / 4;
                let error = average.abs_diff(u32::from(original[(y * 1280 + x) * 4 + channel]));
                total_error += u64::from(error);
                max_error = max_error.max(error);
            }
        }
    }
    // Single-sample edge coverage differs: allow <=100/channel at edges and
    // <=0.15/channel mean absolute error across the complete RGBA frame.
    let mean_error = total_error as f64 / original.len() as f64;
    assert!(
        max_error <= 100 && mean_error <= 0.15,
        "max={max_error}, mean={mean_error}"
    );
    let star = (48 * 1280 + 64) * 4;
    assert_eq!(&original[star..star + 4], &[255; 4]);
    for y in 96..98 {
        for x in 128..130 {
            assert_eq!(
                &scaled[(y * 2560 + x) * 4..(y * 2560 + x) * 4 + 4],
                &[255; 4]
            );
        }
    }
    // The quad must cover exactly the four corresponding pixels; its
    // neighbours keep the renderer's clear colour (the top-left corner).
    let background = &scaled[..3];
    assert_ne!(background, &[255; 3]);
    for (x, y) in [(127, 96), (130, 96), (128, 95), (128, 98)] {
        assert_eq!(
            &scaled[(y * 2560 + x) * 4..(y * 2560 + x) * 4 + 3],
            background
        );
    }
}

fn prepared_star(renderer: &Renderer, position: [f32; 2]) -> openmt2001::render::PreparedScene {
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let stars = [[position[0], position[1], 0.1, 1., 1., 1., 0., 0.]];
    let draw = TexturedDraw {
        view_projection: Some(identity),
        vertices: &stars,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode: SurfaceMode::Stars,
        width: 1,
        height: 1,
        rgba: &[255; 4],
        mipmaps: false,
        secondary: None,
    };
    renderer.prepare(&[draw], identity, None).unwrap()
}

fn assert_square_scaled_star(
    renderer: &Renderer,
    frame: &FrameTarget,
    prepared: &openmt2001::render::PreparedScene,
) {
    let [width, height] = frame.physical_size();
    renderer.draw_prepared(&frame.color_view, &frame.depth_view, prepared);
    let pixels = readback(renderer, &frame.color);
    let mut bounds = [width, height, 0, 0];
    let mut count = 0;
    for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel == &[255; 4] {
            let x = index as u32 % width;
            let y = index as u32 / width;
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
            count += 1;
        }
    }
    assert!(count > 0, "star must be visible");
    let horizontal = bounds[2] - bounds[0] + 1;
    let vertical = bounds[3] - bounds[1] + 1;
    assert_eq!(
        horizontal, vertical,
        "scaled star must be square at {width}x{height}"
    );
    assert_eq!(count, horizontal * vertical, "star must fill its square");
}

#[test]
fn native_stretch_star_is_square_at_16_by_9() {
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let renderer = Renderer::from_device_with_scaled_stars(
        original.device.clone(),
        original.queue.clone(),
        "wide scaled stars".into(),
        Some(LOGICAL_SIZE),
        1,
    );
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let frame = FrameTarget::for_scale(
        &presenter,
        &renderer,
        RenderScale::Native,
        crate::render_settings::FrameLayout::Stretch,
        [3840, 2160],
    );
    assert_eq!(frame.physical_size(), [3840, 2160]);
    // Integer pixel centres expose main's 4:3 half extents as a 3x2 star.
    let prepared = prepared_star(&renderer, [2. * 64. / 3840. - 1., 1. - 2. * 48. / 2160.]);
    assert_square_scaled_star(&renderer, &frame, &prepared);
}

#[test]
fn native_stretch_star_stays_square_after_frame_target_resize() {
    use crate::render_settings::FrameLayout::Stretch;
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let renderer = Renderer::from_device_with_scaled_stars(
        original.device.clone(),
        original.queue.clone(),
        "resized scaled stars".into(),
        Some(LOGICAL_SIZE),
        1,
    );
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let mut frame = FrameTarget::for_scale(
        &presenter,
        &renderer,
        RenderScale::Native,
        Stretch,
        [2880, 2160],
    );
    let prepared = prepared_star(&renderer, [-0.5, 0.5]);
    assert_square_scaled_star(&renderer, &frame, &prepared);
    // This is the call made by Intro::resize. Keep the scene and renderer;
    // existing star bindings must see the updated size on the very next draw.
    frame.resize(
        &presenter,
        &renderer,
        RenderScale::Native,
        Stretch,
        [3840, 2160],
    );
    assert_eq!(frame.physical_size(), [3840, 2160]);
    assert_square_scaled_star(&renderer, &frame, &prepared);
}

#[test]
fn scaled_star_frame_is_byte_identical_at_4_by_3_and_pillarbox() {
    use crate::render_settings::FrameLayout::{Pillarbox, Stretch};
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let renderer = Renderer::from_device_with_scaled_stars(
        original.device.clone(),
        original.queue.clone(),
        "scaled star parity".into(),
        Some(LOGICAL_SIZE),
        1,
    );
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let position = [2. * 64.5 / 1280. - 1., 1. - 2. * 48.5 / 960.];
    let original_frame = FrameTarget::original(&presenter, &original);
    original.draw_prepared(
        &original_frame.color_view,
        &original_frame.depth_view,
        &prepared_star(&original, position),
    );
    let original_pixels = readback(&original, &original_frame.color);
    // Main's logical-pixel quads at 2x are exactly this nearest-neighbour
    // expansion of the original point frame (also checked by double_scale).
    let mut expected = Vec::with_capacity(original_pixels.len() * 4);
    for row in original_pixels.as_chunks::<{ 1280 * 4 }>().0 {
        for _ in 0..2 {
            for pixel in row.as_chunks::<4>().0 {
                expected.extend_from_slice(pixel);
                expected.extend_from_slice(pixel);
            }
        }
    }
    let prepared = prepared_star(&renderer, position);
    for (layout, window) in [(Stretch, [2560, 1920]), (Pillarbox, [3840, 1920])] {
        let frame =
            FrameTarget::for_scale(&presenter, &renderer, RenderScale::Native, layout, window);
        assert_eq!(frame.physical_size(), [2560, 1920]);
        renderer.draw_prepared(&frame.color_view, &frame.depth_view, &prepared);
        assert!(
            readback(&renderer, &frame.color) == expected,
            "frame bytes changed for {layout:?}"
        );
    }
}

#[test]
fn msaa_resolves_diagonal_edges_and_retains_world_and_ui_layers() {
    let _gpu = crate::gpu_test::guard();
    let original_renderer = renderer(&_gpu);
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let triangle = [
        [-0.8, -0.8, 0.2, 1., 1., 1., 0., 0.],
        [0.8, -0.8, 0.2, 1., 1., 1., 1., 0.],
        [-0.8, 0.8, 0.2, 1., 1., 1., 0., 1.],
    ];
    fn solid<'a>(vertices: &'a [[f32; 8]], mode: SurfaceMode, rgba: &'a [u8]) -> TexturedDraw<'a> {
        TexturedDraw {
            view_projection: None,
            vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode,
            width: 1,
            height: 1,
            rgba,
            mipmaps: false,
            secondary: None,
        }
    }
    let rectangle = |[left, bottom, right, top]: [f32; 4], z| {
        [
            [left, bottom, z, 1., 1., 1., 0., 0.],
            [right, bottom, z, 1., 1., 1., 1., 0.],
            [left, top, z, 1., 1., 1., 0., 1.],
            [left, top, z, 1., 1., 1., 0., 1.],
            [right, bottom, z, 1., 1., 1., 1., 0.],
            [right, top, z, 1., 1., 1., 1., 1.],
        ]
    };
    let mut single_sample = None;
    for count in [1, 4] {
        // Exercise the same constructor used by Intro, including explicit 1x.
        let renderer = Renderer::from_device_with_scaled_stars(
            original_renderer.device.clone(),
            original_renderer.queue.clone(),
            "MSAA offscreen test".into(),
            None,
            count,
        );
        let presenter = OffscreenPresenter {
            renderer: &renderer,
            blit: Blit::new(&renderer.device, COLOR_FORMAT),
            format: COLOR_FORMAT,
        };
        let mut frame = FrameTarget::new(&presenter, &renderer, [64, 48]);
        assert_eq!(frame.color.sample_count(), 1);
        assert_eq!(frame.world_color_view.texture().sample_count(), count);
        assert_eq!(frame.world_depth_view.texture().sample_count(), count);
        assert_eq!(frame.color_view.texture().sample_count(), 1);
        assert_eq!(frame.depth_view.texture().sample_count(), 1);
        assert_eq!(frame._ui_depth.is_some(), count > 1);
        assert_eq!(frame.multisampled_color.is_some(), count > 1);
        let base = renderer
            .prepare(
                &[solid(&triangle, SurfaceMode::StaticOpaque, &[255; 4])],
                identity,
                None,
            )
            .unwrap();
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &base);
        frame.resolve_world(&renderer);
        let pixels = readback(&renderer, &frame.color);
        let background = pixels[0];
        let intermediate = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > background && pixel[0] < 255)
            .count();
        if count == 1 {
            assert_eq!(intermediate, 0, "1x must have binary triangle coverage");
            single_sample = Some(pixels);
        } else {
            assert!(intermediate > 20, "4x must smooth diagonal edges");
            assert_ne!(single_sample.as_ref().unwrap(), &pixels);
        }
        let behind = rectangle([-1., -1., 1., 1.], 0.8);
        let ui = rectangle([0., -1., 1., 0.], 0.9);
        let overlay = rectangle([-1., 0.5, -0.5, 1.], 0.9);
        let world = renderer
            .prepare(
                &[solid(&behind, SurfaceMode::StaticOpaque, &[0, 255, 0, 255])],
                identity,
                None,
            )
            .unwrap();
        let ui = renderer
            .prepare(
                &[solid(&ui, SurfaceMode::UiDepth, &[0, 0, 255, 255])],
                identity,
                None,
            )
            .unwrap();
        let overlay = renderer
            .prepare(
                &[solid(&overlay, SurfaceMode::Overlay, &[255, 0, 0, 255])],
                identity,
                None,
            )
            .unwrap();
        renderer.draw_world_overlay(&frame.world_color_view, &frame.world_depth_view, &world);
        frame.finish_world(&renderer);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &ui);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &overlay);
        let pixels = readback(&renderer, &frame.color);
        for (x, y, expected) in [
            (16, 36, [255; 4]), // The retained scene depth occludes the world overlay.
            (48, 12, [0, 255, 0, 255]),
            (48, 36, [0, 0, 255, 255]), // UI clears depth and draws over the world.
            (8, 6, [255, 0, 0, 255]),   // The final overlay survives the resolve.
        ] {
            assert_eq!(
                &pixels[(y * 64 + x) * 4..][..4],
                &expected,
                "{count}x at {x},{y}"
            );
        }
        assert_eq!(
            presenter
                .blit
                .capture(&renderer.device, &renderer.queue, &frame.binding, 64, 48)
                .unwrap()
                .rgba,
            pixels,
            "presentation and captures must sample the resolved image",
        );
        let old_color = frame.color.clone();
        let old_depth = frame._depth.clone();
        let old_msaa = frame.multisampled_color.clone();
        frame.resize(
            &presenter,
            &renderer,
            RenderScale::Native,
            crate::render_settings::FrameLayout::Pillarbox,
            [80, 60],
        );
        assert_eq!(frame.physical_size(), [80, 60]);
        assert_ne!(frame.color, old_color);
        assert_ne!(frame._depth, old_depth);
        if count > 1 {
            assert_ne!(frame.multisampled_color, old_msaa);
            assert_eq!(
                frame.multisampled_color.as_ref().unwrap().sample_count(),
                count
            );
        }
        assert_eq!(frame.world_depth_view.texture().sample_count(), count);
        assert_eq!(frame.color_view.texture().sample_count(), 1);
        assert_eq!(frame.depth_view.texture().sample_count(), 1);
        assert_eq!(frame._ui_depth.is_some(), count > 1);
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &base);
        frame.resolve_world(&renderer);
        assert_eq!(readback(&renderer, &frame.color).len(), 80 * 60 * 4);
    }
}

/// Pixel-aligned UI must keep its exact extent whether or not the frame is
/// multisampled: no seam along the screen edges and no softened panel edges.
#[test]
fn pixel_aligned_ui_keeps_hard_edges_with_and_without_msaa() {
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let quad = |left: f32, right: f32, bottom: f32, top: f32| {
        [
            [left, bottom],
            [right, bottom],
            [left, top],
            [left, top],
            [right, bottom],
            [right, top],
        ]
        .map(|[x, y]| [x, y, 0., 1., 1., 1., 0., 0.])
    };
    // The whole frame, then pixels x 8..56, y 12..30 of a 64x48 target.
    let backdrop = quad(-1., 1., -1., 1.);
    let panel = quad(-0.75, 0.75, -0.25, 0.5);
    let (back, front) = ([200, 40, 20, 255], [35, 190, 75, 255]);
    let mut single_sample = None;
    for count in [1, 4] {
        let renderer = Renderer::from_device_with_scaled_stars(
            original.device.clone(),
            original.queue.clone(),
            "UI edge test".into(),
            None,
            count,
        );
        let presenter = OffscreenPresenter {
            renderer: &renderer,
            blit: Blit::new(&renderer.device, COLOR_FORMAT),
            format: COLOR_FORMAT,
        };
        let draw = |vertices, rgba| TexturedDraw {
            view_projection: None,
            vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode: SurfaceMode::Overlay,
            width: 1,
            height: 1,
            rgba,
            mipmaps: false,
            secondary: None,
        };
        let world = renderer.prepare(&[], identity, None).unwrap();
        let ui = renderer
            .prepare(
                &[draw(&backdrop, &back), draw(&panel, &front)],
                identity,
                None,
            )
            .unwrap();
        let frame = FrameTarget::new(&presenter, &renderer, [64, 48]);
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
        frame.finish_world(&renderer);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &ui);
        let pixels = readback(&renderer, &frame.color);
        if let Some(reference) = &single_sample {
            assert_eq!(&pixels, reference, "UI must be byte-identical at 1x and 4x");
        } else {
            single_sample = Some(pixels.clone());
        }
        for y in 0..48 {
            for x in 0..64 {
                let inside = (8..56).contains(&x) && (12..30).contains(&y);
                let at = (y * 64 + x) * 4;
                let expected = if inside { front } else { back };
                assert_eq!(pixels[at..at + 4], expected, "{count}x MSAA at {x},{y}");
            }
        }
    }
}

#[test]
fn frame_layout_world_size_preserves_four_by_three_and_widens_horizontally() {
    use crate::render_settings::FrameLayout::{Pillarbox, Stretch};
    for layout in [Stretch, Pillarbox] {
        for window in [[640, 480], [1024, 768], [1280, 960], [4000, 3000]] {
            assert_eq!(
                world_logical_size(window, layout).map(f32::to_bits),
                [1280f32.to_bits(), 960f32.to_bits()]
            );
        }
    }
    let original =
        openmt2001::camera::projection(53., 1., 3000., 1280, 960, [0., 1., 0., 1.]).unwrap();
    for (window, factor) in [
        ([1920, 1080], 0.75),
        ([3440, 1440], 1280. / (960. * 3440. / 1440.)),
    ] {
        let size = world_logical_size(window, Stretch);
        assert!((size[0] / size[1] - window[0] as f32 / window[1] as f32).abs() < 0.000001);
        let matrix =
            openmt2001::camera::projection_for_size(53., 1., 3000., size, [0., 1., 0., 1.])
                .unwrap();
        assert_eq!(matrix[5].to_bits(), original[5].to_bits());
        assert!((matrix[0] - original[0] * factor).abs() < 0.000001);
        assert_eq!(world_logical_size(window, Pillarbox), [1280., 960.]);
    }
    for layout in [Stretch, Pillarbox] {
        let matrix = openmt2001::camera::projection_for_size(
            53.,
            1.,
            3000.,
            world_logical_size([1024, 768], layout),
            [0., 1., 0., 1.],
        )
        .unwrap();
        assert_eq!(matrix.map(f32::to_bits), original.map(f32::to_bits));
    }
    assert_eq!(
        physical_size(RenderScale::Native, Stretch, [1920, 1080], 8192),
        [1920, 1080]
    );
    assert_eq!(
        physical_size(RenderScale::Native, Pillarbox, [1920, 1080], 8192),
        [1440, 1080]
    );
}

#[test]
fn fxaa_smooths_world_edges_and_preserves_ui_with_and_without_msaa() {
    let _gpu = crate::gpu_test::guard();
    let original_renderer = renderer(&_gpu);
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let triangle = [
        [-0.8, -0.8, 0.2, 1., 1., 1., 0., 0.],
        [0.8, -0.8, 0.2, 1., 1., 1., 1., 0.],
        [-0.8, 0.8, 0.2, 1., 1., 1., 0., 1.],
    ];
    let overlay = [
        [-0.75, -0.25, 0., 1., 1., 1., 0., 0.],
        [0.75, -0.25, 0., 1., 1., 1., 1., 0.],
        [-0.75, 0.5, 0., 1., 1., 1., 0., 1.],
        [-0.75, 0.5, 0., 1., 1., 1., 0., 1.],
        [0.75, -0.25, 0., 1., 1., 1., 1., 0.],
        [0.75, 0.5, 0., 1., 1., 1., 1., 1.],
    ];
    fn solid<'a>(vertices: &'a [[f32; 8]], mode: SurfaceMode, rgba: &'a [u8]) -> TexturedDraw<'a> {
        TexturedDraw {
            view_projection: None,
            vertices,
            specular: None,
            diffuse_alpha: None,
            light_keys: None,
            mode,
            width: 1,
            height: 1,
            rgba,
            mipmaps: false,
            secondary: None,
        }
    }
    for count in [1, 4] {
        let renderer = Renderer::from_device_with_scaled_stars(
            original_renderer.device.clone(),
            original_renderer.queue.clone(),
            "FXAA offscreen test".into(),
            None,
            count,
        );
        let presenter = OffscreenPresenter {
            renderer: &renderer,
            blit: Blit::new(&renderer.device, COLOR_FORMAT),
            format: COLOR_FORMAT,
        };
        let world = renderer
            .prepare(
                &[solid(&triangle, SurfaceMode::StaticOpaque, &[255; 4])],
                identity,
                None,
            )
            .unwrap();
        let ui = renderer
            .prepare(
                &[solid(&overlay, SurfaceMode::Overlay, &[35, 190, 75, 255])],
                identity,
                None,
            )
            .unwrap();
        let capture = |post_aa| {
            let mut frame = FrameTarget::new(&presenter, &renderer, [64, 48]);
            frame.set_post_aa(&renderer, post_aa);
            assert_eq!(frame.fxaa.is_some(), post_aa == PostAa::Fxaa);
            renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
            frame.finish_world(&renderer);
            let world_pixels = readback(&renderer, &frame.color);
            renderer.draw_overlay(&frame.color_view, &frame.depth_view, &ui);
            (world_pixels, readback(&renderer, &frame.color))
        };
        let (off, off_ui) = capture(PostAa::Off);
        let (filtered, filtered_ui) = capture(PostAa::Fxaa);
        assert_eq!(&off[..4], &[6, 9, 13, 255]);
        assert_ne!(off, filtered, "FXAA must affect world at {count}x");
        assert!(
            off.as_chunks::<4>()
                .0
                .iter()
                .zip(filtered.as_chunks::<4>().0)
                .any(|(before, after)| before != after && after[0] > 6 && after[0] < 255)
        );
        for (x, y) in [(16, 32), (20, 36), (48, 12), (0, 0)] {
            let pixel = (y * 64 + x) * 4;
            assert_eq!(
                &off[pixel..pixel + 4],
                &filtered[pixel..pixel + 4],
                "interior {x},{y}"
            );
        }
        assert_eq!(
            &filtered[(32 * 64 + 16) * 4..(32 * 64 + 16) * 4 + 4],
            &[255; 4]
        );
        // Pixel-aligned opaque UI, crossing both the world edge and its background.
        // Compare its complete extent (including its perimeter) with FXAA off.
        for y in 12..30 {
            for x in 8..56 {
                let pixel = (y * 64 + x) * 4;
                assert_eq!(&off_ui[pixel..pixel + 4], &[35, 190, 75, 255]);
                assert_eq!(&off_ui[pixel..pixel + 4], &filtered_ui[pixel..pixel + 4]);
            }
        }
        let mut resized = FrameTarget::new(&presenter, &renderer, [64, 48]);
        resized.set_post_aa(&renderer, PostAa::Fxaa);
        resized.resize(
            &presenter,
            &renderer,
            RenderScale::Native,
            crate::render_settings::FrameLayout::Stretch,
            [160, 120],
        );
        let scratch = &resized.fxaa.as_ref().unwrap().scratch;
        assert_eq!([scratch.width(), scratch.height()], resized.physical_size());
        assert_eq!(resized.physical_size(), [160, 120]);
        renderer.draw_prepared(&resized.world_color_view, &resized.world_depth_view, &world);
        resized.finish_world(&renderer);
        renderer.draw_overlay(&resized.color_view, &resized.depth_view, &ui);
        assert_eq!(readback(&renderer, &resized.color).len(), 160 * 120 * 4);
    }
}

#[test]
fn one_texel_glyph_outline_survives_the_msaa_frame_target() {
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    for count in [1, 4] {
        let renderer = Renderer::from_device_with_scaled_stars(
            original.device.clone(),
            original.queue.clone(),
            "glyph frame target test".into(),
            None,
            count,
        );
        let presenter = OffscreenPresenter {
            renderer: &renderer,
            blit: Blit::new(&renderer.device, COLOR_FORMAT),
            format: COLOR_FORMAT,
        };
        // A white face surrounded by an opaque, one-texel black outline. Use
        // the real shared glyph layout, including 4554e0's -0.5 logical offset.
        let mut rgba = [0, 0, 0, 255].repeat(9);
        rgba[4 * 4..5 * 4].copy_from_slice(&[255; 4]);
        let uv: [[f32; 2]; 4] = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];
        let mut table = [0u8; 48];
        table[..4].copy_from_slice(&1u32.to_le_bytes());
        for (i, value) in uv.into_iter().flatten().enumerate() {
            table[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        table[36..40].copy_from_slice(&3i32.to_le_bytes());
        table[40..44].copy_from_slice(&3i32.to_le_bytes());
        let glyph = openmt2001::font::Font::parse(&table)
            .unwrap()
            .layout(
                &[0],
                openmt2001::font::Layout {
                    origin: [0., 0.],
                    depth: 0.5,
                    scale: 1.,
                    gap: -1,
                    baseline: 0,
                },
            )
            .unwrap()
            .remove(0);
        assert_eq!(glyph.positions[3], [-0.5, -0.5, 0.5]);
        let points = glyph.positions;
        let vertices = [0, 1, 2, 0, 2, 3].map(|i| {
            [
                points[i][0],
                points[i][1],
                0.5,
                58. / 255.,
                253. / 255.,
                135. / 255.,
                uv[i][0],
                uv[i][1],
            ]
        });
        // The frontend's 1280x960 Original target projects a 640x480 UI:
        // two target pixels per logical unit; render_scale=2 uses four.
        for scale in [1u32, 2, 4] {
            let side = 8. / scale as f32;
            let camera = [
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
            ];
            for mode in [SurfaceMode::Overlay, SurfaceMode::UiDepth] {
                let scene = renderer
                    .prepare(
                        &[TexturedDraw {
                            view_projection: None,
                            vertices: &vertices,
                            specular: None,
                            diffuse_alpha: None,
                            light_keys: None,
                            mode,
                            width: 3,
                            height: 3,
                            rgba: &rgba,
                            mipmaps: false,
                            secondary: None,
                        }],
                        camera,
                        None,
                    )
                    .unwrap();
                let frame = FrameTarget::new(&presenter, &renderer, [8, 8]);
                let world = renderer.prepare(&[], camera, None).unwrap();
                renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
                frame.finish_world(&renderer);
                renderer.draw_overlay(&frame.color_view, &frame.depth_view, &scene);
                let pixels = readback(&renderer, &frame.color);
                let pixel = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..(y * 8 + x) * 4 + 3];
                let center = scale as usize;
                let edge = 0;
                assert_eq!(pixel(edge, center), [0, 0, 0], "{mode:?}, scale {scale}");
                assert_eq!(
                    pixel(center, center),
                    [58, 253, 135],
                    "{mode:?}, scale {scale}"
                );
            }
        }
    }
}

#[test]
fn frame_layout_aspect_ui_quad_is_square_and_world_remains_visible_after_presentation() {
    use crate::render_settings::FrameLayout::Aspect;
    let _gpu = crate::gpu_test::guard();
    let mut renderer = renderer(&_gpu);
    renderer.set_aspect_ui(true);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let rectangle = |[left, top, right, bottom]: [f32; 4]| {
        let vertex = |x, y| [x, y, 0.5, 1., 1., 1., 0., 0.];
        [
            vertex(left, bottom),
            vertex(right, bottom),
            vertex(left, top),
            vertex(left, top),
            vertex(right, bottom),
            vertex(right, top),
        ]
    };
    let world_vertices = rectangle([-1., 1., 1., -1.]);
    // A 128x128 square in the unchanged 1280x960 UI canvas.
    let ui_vertices = rectangle([-0.8, 0.8, -0.6, 0.8 - 256. / 960.]);
    let solid = |vertices, mode, rgba| TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    };
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let world = renderer
        .prepare(
            &[solid(
                &world_vertices,
                SurfaceMode::StaticOpaque,
                &[0, 255, 0, 255],
            )],
            identity,
            None,
        )
        .unwrap();
    let ui = renderer
        .prepare(
            &[solid(&ui_vertices, SurfaceMode::Overlay, &[255, 0, 0, 255])],
            identity,
            None,
        )
        .unwrap();
    for scale in [
        RenderScale::Fixed,
        RenderScale::Factor(0.5),
        RenderScale::Factor(2.),
        RenderScale::Native,
    ] {
        let mut frame = FrameTarget::for_scale(&presenter, &renderer, scale, Aspect, [1920, 1080]);
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
        frame.finish_world(&renderer);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &ui);
        let pixels = presenter
            .blit
            .capture(
                &renderer.device,
                &renderer.queue,
                &frame.binding,
                1920,
                1080,
            )
            .unwrap()
            .rgba;
        assert_eq!(&pixels[(540 * 1920 + 100) * 4..][..4], &[0, 255, 0, 255]);
        assert_eq!(&pixels[(540 * 1920 + 1820) * 4..][..4], &[0, 255, 0, 255]);
        let mut bounds = [1920usize, 1080, 0, 0];
        for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] > 200 && pixel[1] < 20 {
                let (x, y) = (i % 1920, i / 1920);
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x);
                bounds[3] = bounds[3].max(y);
            }
        }
        let width = bounds[2] + 1 - bounds[0];
        let height = bounds[3] + 1 - bounds[1];
        assert!(width.abs_diff(height) <= 1, "{scale:?}: {bounds:?}");
        // Resampling a half-scale target softens the perimeter by one pixel.
        assert!((141..=147).contains(&width), "{scale:?}: {bounds:?}");
        if scale == RenderScale::Native {
            assert_eq!([width, height], [144, 144]);
        }
        // Aspect targets must follow window aspect even with a fixed/factor scale.
        frame.resize(&presenter, &renderer, scale, Aspect, [800, 800]);
        let [width, height] = frame.physical_size();
        assert_eq!(width, height);
    }
    assert_eq!(
        physical_size(RenderScale::Fixed, Aspect, [1920, 1080], 8192),
        [1707, 960]
    );
}

#[test]
fn frame_layout_legacy_targets_match_the_reference_frame_bytes() {
    use crate::render_settings::FrameLayout::{Pillarbox, Stretch};
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let vertices = [
        [-0.8, -0.8, 0.2, 1., 1., 1., 0., 0.],
        [0.8, -0.8, 0.2, 1., 1., 1., 1., 0.],
        [0., 0.8, 0.2, 1., 1., 1., 0.5, 1.],
    ];
    let draw = TexturedDraw {
        view_projection: None,
        vertices: &vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode: SurfaceMode::Overlay,
        width: 1,
        height: 1,
        rgba: &[180, 80, 20, 255],
        mipmaps: false,
        secondary: None,
    };
    let scene = renderer
        .prepare(&[draw], glam::Mat4::IDENTITY.to_cols_array(), None)
        .unwrap();
    for layout in [Stretch, Pillarbox] {
        for (scale, expected) in [
            (RenderScale::Fixed, [1280, 960]),
            (RenderScale::Factor(0.5), [640, 480]),
            (
                RenderScale::Native,
                if layout == Stretch {
                    [1920, 1080]
                } else {
                    [1440, 1080]
                },
            ),
        ] {
            let reference = FrameTarget::new(&presenter, &renderer, expected);
            let frame = FrameTarget::for_scale(&presenter, &renderer, scale, layout, [1920, 1080]);
            assert_eq!(frame.physical_size(), expected);
            for target in [&reference, &frame] {
                renderer.draw_prepared(&target.color_view, &target.depth_view, &scene);
                target.finish_world(&renderer);
                renderer.draw_overlay(&target.color_view, &target.depth_view, &scene);
            }
            assert_eq!(
                readback(&renderer, &frame.color),
                readback(&renderer, &reference.color)
            );
        }
    }
}

#[test]
fn aspect_ui_pixel_centres_follow_the_ui_viewport() {
    let _gpu = crate::gpu_test::guard();
    let mut renderer = renderer(&_gpu);
    renderer.set_aspect_ui(true);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    // A 12x6 target has an 8x6 UI viewport starting at x = 2: two target
    // pixels per logical unit, as in the frontend's fixed-scale frame.
    let frame = FrameTarget::new(&presenter, &renderer, [12, 6]);
    // A white face inside an opaque one-texel black outline, placed half a
    // logical unit before the origin like the original's glyph quads.
    let mut rgba = [0, 0, 0, 255].repeat(9);
    rgba[4 * 4..5 * 4].copy_from_slice(&[255; 4]);
    let corners = [
        [-0.5, 2.5, 0., 1.],
        [2.5, 2.5, 1., 1.],
        [2.5, -0.5, 1., 0.],
        [-0.5, -0.5, 0., 0.],
    ];
    let vertices = [0, 1, 2, 0, 2, 3].map(|i: usize| {
        let [x, y, u, v] = corners[i];
        [x, y, 0.5, 58. / 255., 253. / 255., 135. / 255., u, v]
    });
    let camera = [
        2. / 4.,
        0.,
        0.,
        0.,
        0.,
        -2. / 3.,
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
    ];
    let world = renderer.prepare(&[], camera, None).unwrap();
    let scene = renderer
        .prepare(
            &[TexturedDraw {
                view_projection: None,
                vertices: &vertices,
                specular: None,
                diffuse_alpha: None,
                light_keys: None,
                mode: SurfaceMode::Overlay,
                width: 3,
                height: 3,
                rgba: &rgba,
                mipmaps: false,
                secondary: None,
            }],
            camera,
            None,
        )
        .unwrap();
    renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
    frame.finish_world(&renderer);
    renderer.draw_overlay(&frame.color_view, &frame.depth_view, &scene);
    let pixels = readback(&renderer, &frame.color);
    let pixel = |x: usize, y: usize| &pixels[(y * 12 + x) * 4..(y * 12 + x) * 4 + 3];
    // With the offset taken from the 12-pixel target, these samples would sit
    // a sixth of a pixel off the texel centres and blend outline with face.
    assert_eq!(pixel(2, 2), [0, 0, 0], "outline texel");
    assert_eq!(pixel(4, 2), [58, 253, 135], "face texel");
}

#[path = "strategic_overlay_tests.rs"]
mod strategic_overlay_tests;

#[test]
fn result_letterbox_covers_window_and_preserves_original_pixels() {
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let quad = |left, right, bottom, top| {
        [
            [left, bottom],
            [right, bottom],
            [left, top],
            [left, top],
            [right, bottom],
            [right, top],
        ]
        .map(|[x, y]| [x, y, 0., 1., 1., 1., 0., 0.])
    };
    let backdrop = quad(-1., 1., -1., 1.);
    let bars = [quad(-1., 1., 0.65, 1.), quad(-1., 1., -1., -0.65)].concat();
    let caption = quad(-1., 1., -0.05, 0.05);
    let solid = |vertices, mode, rgba| TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    };
    for count in [1, 4] {
        let mut renderer = Renderer::from_device_with_scaled_stars(
            original.device.clone(),
            original.queue.clone(),
            "result mask test".into(),
            None,
            count,
        );
        let world = renderer
            .prepare(
                &[solid(
                    &backdrop,
                    SurfaceMode::StaticOpaque,
                    &[20, 40, 80, 255],
                )],
                identity,
                None,
            )
            .unwrap();
        let mask = renderer
            .prepare(
                &[solid(&bars, SurfaceMode::Overlay, &[0, 0, 0, 255])],
                identity,
                None,
            )
            .unwrap();
        let title = renderer
            .prepare(
                &[solid(&caption, SurfaceMode::Overlay, &[0, 255, 0, 255])],
                identity,
                None,
            )
            .unwrap();
        for size in [[160, 90], [120, 90]] {
            let render = |renderer: &mut Renderer, full_window: bool| {
                let presenter = OffscreenPresenter {
                    renderer,
                    blit: Blit::new(&renderer.device, COLOR_FORMAT),
                    format: COLOR_FORMAT,
                };
                let frame = FrameTarget::new(&presenter, renderer, size);
                renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
                frame.finish_world(renderer);
                if full_window {
                    renderer.draw_full_window_overlay(&frame.color_view, &frame.depth_view, &mask);
                } else {
                    renderer.draw_overlay(&frame.color_view, &frame.depth_view, &mask);
                }
                renderer.draw_overlay(&frame.color_view, &frame.depth_view, &title);
                readback(renderer, &frame.color)
            };
            renderer.set_aspect_ui(false);
            let unchanged = render(&mut renderer, false);
            assert_eq!(
                render(&mut renderer, true),
                unchanged,
                "Original mask and following UI must remain byte-identical ({count}x, {size:?})"
            );
            renderer.set_aspect_ui(true);
            let pixels = render(&mut renderer, true);
            let pixel = |x: usize, y: usize| &pixels[(y * size[0] as usize + x) * 4..][..4];
            for x in [2, size[0] as usize - 3] {
                assert_eq!(pixel(x, 2), [0, 0, 0, 255], "top mask spans the world");
                assert_eq!(pixel(x, 87), [0, 0, 0, 255], "bottom mask spans the world");
            }
            assert_eq!(pixel(size[0] as usize / 2, 45), [0, 255, 0, 255]);
            if size[0] == 160 {
                assert_eq!(
                    pixel(2, 45),
                    [20, 40, 80, 255],
                    "caption must still use the centered UI viewport after the mask"
                );
            }
        }
    }
}

/// UI layout is a 640x480 logical canvas projected onto whatever the frame
/// target is. At 1280x960 the native (window-sized) target must be byte for
/// byte the fixed target; at other 4:3 windows the same UI lands on the same
/// presented pixels to within one pixel (the fixed target is resampled by the
/// presenter, the native one is rasterised at the window's size).
#[test]
fn native_target_draws_the_same_ui_as_the_fixed_target() {
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    // 640x480 UI units to clip space, as the frontend's UI camera does.
    let camera = [
        2. / 640.,
        0.,
        0.,
        0.,
        0.,
        -2. / 480.,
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
    ];
    let (left, top, right, bottom) = (100., 50., 300., 200.);
    let corner = |x: f32, y: f32| [x, y, 0.5, 1., 1., 1., 0., 0.];
    let vertices = [
        corner(left, top),
        corner(right, top),
        corner(right, bottom),
        corner(left, top),
        corner(right, bottom),
        corner(left, bottom),
    ];
    let draw = TexturedDraw {
        view_projection: Some(camera),
        vertices: &vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode: SurfaceMode::Overlay,
        width: 1,
        height: 1,
        rgba: &[255; 4],
        mipmaps: false,
        secondary: None,
    };
    let prepared = renderer.prepare(&[draw], camera, None).unwrap();
    let layout = crate::render_settings::FrameLayout::Stretch;
    let ui_frame = |scale, window: [u32; 2]| {
        let frame = FrameTarget::for_scale(&presenter, &renderer, scale, layout, window);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &prepared);
        let shown = presenter
            .blit
            .capture(
                &renderer.device,
                &renderer.queue,
                &frame.binding,
                window[0],
                window[1],
            )
            .unwrap();
        (readback(&renderer, &frame.color), shown)
    };
    let bounds = |shown: &crate::present::Capture| {
        let mut found = [u32::MAX, u32::MAX, 0, 0];
        for (i, pixel) in shown.rgba.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] >= 128 {
                let [x, y] = [i as u32 % shown.width, i as u32 / shown.width];
                found = [
                    found[0].min(x),
                    found[1].min(y),
                    found[2].max(x),
                    found[3].max(y),
                ];
            }
        }
        found
    };

    let window = [1280, 960];
    let (fixed_frame, fixed_shown) = ui_frame(RenderScale::Fixed, window);
    let (native_frame, native_shown) = ui_frame(RenderScale::Native, window);
    assert_eq!(fixed_frame, native_frame, "frame attachment bytes");
    assert_eq!(fixed_shown.rgba, native_shown.rgba, "presented bytes");
    assert_eq!(bounds(&native_shown), [200, 100, 599, 399]);

    for window in [[1024, 768], [960, 720], [640, 480]] {
        let (_, fixed_shown) = ui_frame(RenderScale::Fixed, window);
        let (native_frame, native_shown) = ui_frame(RenderScale::Native, window);
        assert_eq!(native_frame.len(), (window[0] * window[1] * 4) as usize);
        let scale = window[0] as f32 / 640.;
        let expected = [left, top, right, bottom].map(|v| v * scale);
        for shown in [&fixed_shown, &native_shown] {
            let [x0, y0, x1, y1] = bounds(shown);
            for (found, want) in [x0, y0, x1 + 1, y1 + 1].into_iter().zip(expected) {
                assert!(
                    (found as f32 - want).abs() <= 1.01,
                    "{window:?}: edge at {found}, expected {want}"
                );
            }
        }
        let total: u64 = fixed_shown
            .rgba
            .iter()
            .zip(&native_shown.rgba)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        eprintln!(
            "UI {window:?}: mean abs difference fixed-vs-native presented frame {:.4}",
            total as f64 / fixed_shown.rgba.len() as f64
        );
    }
}

/// Native follows the window for every size the Original preset meets:
/// 4:3 and wide windows, a window beyond the device's texture limit (scaled
/// to fit with its aspect kept) and a tiny or empty one (never zero).
#[test]
fn native_target_size_follows_the_window_for_every_layout() {
    use crate::render_settings::FrameLayout::{Aspect, Integer, Pillarbox, Stretch};
    let limit = 8192;
    for window in [
        [960, 720],
        [1024, 768],
        [1280, 960],
        [1920, 1080],
        [1000, 700],
    ] {
        assert_eq!(
            physical_size(RenderScale::Native, Stretch, window, limit),
            window
        );
        assert_eq!(
            physical_size(RenderScale::Native, Aspect, window, limit),
            window
        );
    }
    // Pillarbox keeps the 4:3 rectangle of the window; Integer uses the largest
    // whole multiple of 640x480 (falling back to pillarbox when smaller).
    assert_eq!(
        physical_size(RenderScale::Native, Pillarbox, [1920, 1080], limit),
        [1440, 1080]
    );
    assert_eq!(
        physical_size(RenderScale::Native, Integer, [1920, 1080], limit),
        [1280, 960]
    );
    assert_eq!(
        physical_size(RenderScale::Native, Integer, [2560, 1440], limit),
        [1920, 1440]
    );
    assert_eq!(
        physical_size(RenderScale::Native, Integer, [3840, 2160], limit),
        [2560, 1920]
    );
    assert_eq!(
        physical_size(RenderScale::Native, Integer, [500, 300], limit),
        [400, 300]
    );
    // Beyond the texture limit the frame shrinks and keeps its aspect.
    assert_eq!(
        physical_size(RenderScale::Native, Stretch, [16384, 9216], limit),
        [8192, 4608]
    );
    // Tiny and empty windows never give a zero-sized attachment.
    for window in [[1, 1], [3, 2], [0, 0], [0, 700]] {
        let size = physical_size(RenderScale::Native, Stretch, window, limit);
        assert!(size.into_iter().all(|v| v >= 1), "{window:?} -> {size:?}");
    }
    // World projection inputs follow the window aspect only, never the
    // render scale, and are exactly 1280x960 at 4:3 and for pillarbox/integer.
    for window in [[960, 720], [1024, 768], [1280, 960], [4, 3]] {
        assert_eq!(world_logical_size(window, Stretch), [1280., 960.]);
    }
    assert_eq!(world_logical_size([1920, 1080], Pillarbox), [1280., 960.]);
    assert_eq!(world_logical_size([1920, 1080], Integer), [1280., 960.]);
    assert_eq!(world_logical_size([1920, 1080], Stretch), [1706.6666, 960.]);
    assert_eq!(
        world_logical_size([1920, 1080], FrameLayout::Widescreen),
        [1706.6666, 960.]
    );
}

#[test]
fn frame_layout_widescreen_projection_and_retina_targets_preserve_vertical_fov() {
    use crate::render_settings::FrameLayout::Widescreen;
    let original =
        openmt2001::camera::projection(53., 1., 3000., 1280, 960, [0., 1., 0., 1.]).unwrap();
    // 4:3 stays bit-identical to Original.
    let four_by_three = openmt2001::camera::projection_for_size(
        53.,
        1.,
        3000.,
        world_logical_size([1024, 768], Widescreen),
        [0., 1., 0., 1.],
    )
    .unwrap();
    assert_eq!(four_by_three.map(f32::to_bits), original.map(f32::to_bits));
    assert_eq!(
        physical_size(RenderScale::Native, Widescreen, [1024, 768], 8192),
        [1024, 768]
    );
    // 16:10 (1440x900, 2560x1600, 3024x1964 @ 2x Retina, 1728x1117), 16:9, 21:9.
    for window in [
        [1440, 900],
        [1728, 1117],
        [2560, 1600],
        [3024, 1964],
        [1920, 1080],
        [2560, 1440],
        [3440, 1440],
    ] {
        let logical = world_logical_size(window, Widescreen);
        let expected_aspect = window[0] as f32 / window[1] as f32;
        assert!(
            (logical[0] / logical[1] - expected_aspect).abs() < 1e-5,
            "{window:?}: {logical:?}"
        );
        assert_eq!(logical[1], 960.);
        let matrix =
            openmt2001::camera::projection_for_size(53., 1., 3000., logical, [0., 1., 0., 1.])
                .unwrap();
        // Vertical FOV stays bit-identical to 4:3; horizontal FOV expands cleanly (Hor+).
        assert_eq!(matrix[5].to_bits(), original[5].to_bits(), "{window:?}");
        let expected_x = original[0] * (4. / 3.) / expected_aspect;
        assert!(
            (matrix[0] - expected_x).abs() < 1e-5,
            "{window:?}: {} != {expected_x}",
            matrix[0]
        );
        assert_eq!(
            physical_size(RenderScale::Native, Widescreen, window, 8192),
            window,
            "{window:?}"
        );
    }
}

#[test]
fn frame_layout_widescreen_retina_renders_full_world_square_ui_and_crisp_glyph_outline() {
    use crate::render_settings::{FrameLayout::Widescreen, PresentFilter};
    let _gpu = crate::gpu_test::guard();
    let original = renderer(&_gpu);
    let mut renderer = Renderer::from_device_with_scaled_stars(
        original.device.clone(),
        original.queue.clone(),
        "widescreen retina crisp UI test".into(),
        Some(LOGICAL_SIZE),
        1,
    );
    renderer.set_aspect_ui(true);
    renderer.set_ui_mmpx(true);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::with_filter(&renderer.device, COLOR_FORMAT, PresentFilter::SharpBilinear),
        format: COLOR_FORMAT,
    };
    let rectangle = |[left, top, right, bottom]: [f32; 4]| {
        let vertex = |x, y| [x, y, 0.5, 1., 1., 1., 0., 0.];
        [
            vertex(left, bottom),
            vertex(right, bottom),
            vertex(left, top),
            vertex(left, top),
            vertex(right, bottom),
            vertex(right, top),
        ]
    };
    let solid = |vertices, mode, rgba| TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    };
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let world_vertices = rectangle([-1., 1., 1., -1.]);
    // 128x128 square inside the 1280x960 UI canvas.
    let side = 128.0_f32;
    let ui_left = -0.5_f32;
    let ui_top = 0.5_f32;
    let ui_vertices = rectangle([
        ui_left,
        ui_top,
        ui_left + side * 2. / 1280.,
        ui_top - side * 2. / 960.,
    ]);
    let world = renderer
        .prepare(
            &[solid(
                &world_vertices,
                SurfaceMode::StaticOpaque,
                &[12, 180, 48, 255],
            )],
            identity,
            None,
        )
        .unwrap();
    let ui = renderer
        .prepare(
            &[solid(
                &ui_vertices,
                SurfaceMode::Overlay,
                &[240, 20, 20, 255],
            )],
            identity,
            None,
        )
        .unwrap();
    // Exercise 16:10 (1440x900) and Retina 14" MacBook Pro aspect (1512x982 = half of 3024x1964).
    for window in [[1440, 900], [1512, 982]] {
        let frame = FrameTarget::for_scale(
            &presenter,
            &renderer,
            RenderScale::Native,
            Widescreen,
            window,
        );
        assert_eq!(frame.physical_size(), window);
        renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
        frame.finish_world(&renderer);
        renderer.draw_overlay(&frame.color_view, &frame.depth_view, &ui);
        let presented = presenter
            .blit
            .capture(
                &renderer.device,
                &renderer.queue,
                &frame.binding,
                window[0],
                window[1],
            )
            .unwrap();
        let pixel = |x: u32, y: u32| {
            let at = ((y * window[0] + x) * 4) as usize;
            &presented.rgba[at..at + 4]
        };
        // Both left and right widescreen wings show the 3D world with zero pillarbox bars.
        assert_eq!(pixel(10, window[1] / 2), &[12, 180, 48, 255], "{window:?}");
        assert_eq!(
            pixel(window[0] - 11, window[1] / 2),
            &[12, 180, 48, 255],
            "{window:?}"
        );
        // The UI square stays square (undistorted) inside the whole-pixel 4:3 UI viewport.
        let mut bounds = [window[0], window[1], 0, 0];
        for (i, px) in presented.rgba.as_chunks::<4>().0.iter().enumerate() {
            if px[0] > 200 && px[1] < 40 {
                let (x, y) = (i as u32 % window[0], i as u32 / window[0]);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x),
                    bounds[3].max(y),
                ];
            }
        }
        let ui_w = bounds[2] + 1 - bounds[0];
        let ui_h = bounds[3] + 1 - bounds[1];
        assert!(
            ui_w.abs_diff(ui_h) <= 1,
            "{window:?}: UI square distorted {ui_w}x{ui_h}"
        );
        // Native SharpBilinear presentation is 1:1 with the rendered FrameTarget.
        assert_eq!(
            presented.rgba,
            readback(&renderer, &frame.color),
            "{window:?}: Native SharpBilinear must preserve exact rendered pixels"
        );
    }
}
