use super::*;

// Keep the pre-enhancement literal independent of the builder: descriptor and
// capture comparisons must catch changes to the Original path.
fn original_literal() -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("repeat surface sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        lod_min_clamp: 0.,
        lod_max_clamp: 32.,
        compare: None,
        anisotropy_clamp: 1,
        border_color: None,
    }
}

#[test]
fn original_descriptor_matches_every_field() {
    // SamplerDescriptor's PartialEq compares all fields, including the label,
    // address modes, LOD clamps, compare and border color.
    assert_eq!(surface_sampler_descriptor(1), original_literal());
}

#[test]
fn original_diffuse_sampling_keeps_point_mips_and_material_biases() {
    // Halos have the same -0.5 bias, built into their unfogged shader; the
    // capture test below checks the mip level they select.
    for mode in [SurfaceMode::Overlay, SurfaceMode::UiDepth] {
        assert_eq!(surface_sampler_descriptor(1), original_literal());
        assert_eq!(
            diffuse_fragment_constants(mode),
            &[("diffuse_mip_bias", -0.5)],
            "{mode:?}"
        );
    }
    // Fireworks have an explicit zero bias, unlike the UI state. The
    // untextured star/dust paths also keep the shader's zero default.
    for mode in [
        SurfaceMode::Stars,
        SurfaceMode::ResultParticles,
        SurfaceMode::ResultFireworks,
    ] {
        assert!(diffuse_fragment_constants(mode).is_empty(), "{mode:?}");
    }
}

#[test]
fn anisotropy_requires_trilinear_filters() {
    for anisotropy in [2, 4, 8, 16] {
        let descriptor = surface_sampler_descriptor(anisotropy);
        assert_eq!(descriptor.anisotropy_clamp, anisotropy);
        assert_eq!(descriptor.mag_filter, wgpu::FilterMode::Linear);
        assert_eq!(descriptor.min_filter, wgpu::FilterMode::Linear);
        assert_eq!(descriptor.mipmap_filter, wgpu::MipmapFilterMode::Linear);
        assert_eq!(
            descriptor,
            wgpu::SamplerDescriptor {
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: anisotropy,
                ..original_literal()
            }
        );
    }
}

#[cfg(feature = "capture")]
#[test]
fn diffuse_mip_bias_selects_native_levels_on_minified_textures() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    } else if cfg!(target_os = "linux") {
        descriptor.backends = wgpu::Backends::VULKAN;
    }
    super::without_debug_utils_for_tests(&mut descriptor);
    let instance = wgpu::Instance::new(descriptor);
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("Skipping mip-bias capture: no GPU adapter");
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let renderer = Renderer::from_device(device, queue, adapter.get_info().name);
    // 128 texels across 40 target pixels gives LOD log2(3.2) = 1.678.
    // Point mip selection picks level 2 at zero bias and level 1 at -0.5.
    let vertex = |x, y, u, v| [x, y, 0.5, 1., 1., 1., u, v];
    let vertices = [
        vertex(-0.15625, -0.15625, 0., 0.),
        vertex(0.15625, -0.15625, 1., 0.),
        vertex(-0.15625, 0.15625, 0., 1.),
        vertex(-0.15625, 0.15625, 0., 1.),
        vertex(0.15625, -0.15625, 1., 0.),
        vertex(0.15625, 0.15625, 1., 1.),
    ];
    let rgba = [255; 4].repeat(128 * 128);
    for (mode, expected) in [
        (SurfaceMode::Overlay, [0u8, 255, 0, 255]),
        (SurfaceMode::UiDepth, [0, 255, 0, 255]),
        (SurfaceMode::LightHalos, [0, 255, 0, 255]),
        (SurfaceMode::ResultFireworks, [0, 0, 255, 255]),
    ] {
        let scene = renderer
            .prepare(
                &[TexturedDraw {
                    view_projection: None,
                    vertices: &vertices,
                    specular: None,
                    diffuse_alpha: None,
                    mode,
                    width: 128,
                    height: 128,
                    rgba: &rgba,
                    mipmaps: true,
                    secondary: None,
                }],
                glam::Mat4::IDENTITY.to_cols_array(),
                None,
            )
            .unwrap();
        // Distinct solid mip colors make the selected level unambiguous.
        let texture = &scene.draws[0].texture;
        for (level, color) in [(1, [0, 255, 0, 255]), (2, [0, 0, 255, 255])] {
            let side = 128 >> level;
            renderer.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &color.repeat((side * side) as usize),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
        let pixels = capture_scene(&renderer, &scene);
        let center = (128 * 256 + 128) * 4;
        let expected = if matches!(mode, SurfaceMode::LightHalos | SurfaceMode::ResultFireworks) {
            // Native SRCALPHA/ONE adds the texture to the untouched background.
            std::array::from_fn(|i| expected[i].saturating_add(pixels[i]))
        } else {
            expected
        };
        assert_eq!(&pixels[center..center + 4], &expected, "{mode:?}");
    }
}

#[cfg(feature = "capture")]
#[test]
fn angled_checkerboard_capture_preserves_original_and_changes_far_ground() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    } else if cfg!(target_os = "linux") {
        descriptor.backends = wgpu::Backends::VULKAN;
    }
    let mut renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    eprintln!("Anisotropy capture adapter: {}", renderer.adapter_name);
    let checkerboard = (0..128 * 128)
        .flat_map(|i| {
            let value = if (i % 128 / 8 + i / 128 / 8) % 2 == 0 {
                255
            } else {
                0
            };
            [value, value, value, 255]
        })
        .collect::<Vec<u8>>();
    let vertex = |x, z| [x, 0., z, 1., 1., 1., x / 8., -z / 8.];
    let vertices = [
        vertex(-60., -2.),
        vertex(60., -2.),
        vertex(-60., -120.),
        vertex(-60., -120.),
        vertex(60., -2.),
        vertex(60., -120.),
    ];
    let camera = (glam::camera::rh::proj::directx::perspective(45_f32.to_radians(), 1., 0.1, 200.)
        * glam::camera::rh::view::look_at_mat4(
            glam::vec3(0., 3., 0.),
            glam::vec3(0., 0., -12.),
            glam::Vec3::Y,
        ))
    .to_cols_array();
    let draw = TexturedDraw {
        view_projection: None,
        vertices: &vertices,
        specular: None,
        diffuse_alpha: None,
        mode: SurfaceMode::StaticOpaque,
        width: 128,
        height: 128,
        rgba: &checkerboard,
        mipmaps: true,
        secondary: None,
    };
    let capture = |renderer: &Renderer, draw| {
        let scene = renderer.prepare(&[draw], camera, None).unwrap();
        capture_scene(renderer, &scene)
    };
    renderer.set_surface_anisotropy(1);
    let original = capture(&renderer, draw);
    renderer.surface_sampler = renderer.device.create_sampler(&original_literal());
    let previous_path = capture(&renderer, draw);
    assert_eq!(original, previous_path, "1x changed the previous image");

    renderer.set_surface_anisotropy(16);
    let enhanced = capture(&renderer, draw);
    let far_changed = original[..256 * 128 * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(enhanced.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        far_changed > 64,
        "only {far_changed} far-half pixels changed"
    );
    eprintln!("Anisotropy changed {far_changed} far-half pixels");

    // Both screen-space modes must keep their original sampler even with mips.
    for mode in [SurfaceMode::Overlay, SurfaceMode::UiDepth] {
        let scene = renderer
            .prepare(&[TexturedDraw { mode, ..draw }], camera, None)
            .unwrap();
        assert_eq!(scene.draws[0].sampler, renderer.surface_sampler);
    }
    // Check actual mip counts: mipmaps=true on a 1x1 image still has no mips.
    let one_pixel = [255; 4];
    for draw in [
        TexturedDraw {
            mipmaps: false,
            ..draw
        },
        TexturedDraw {
            width: 1,
            height: 1,
            rgba: &one_pixel,
            ..draw
        },
    ] {
        let enhanced = capture(&renderer, draw);
        let scene = renderer.prepare(&[draw], camera, None).unwrap();
        assert_eq!(scene.draws[0].sampler, renderer.surface_sampler);
        renderer.set_surface_anisotropy(1);
        assert_eq!(enhanced, capture(&renderer, draw));
        renderer.set_surface_anisotropy(16);
    }

    // Two-layer materials share a sampler: an unmipped secondary keeps both
    // stages on Original rather than applying anisotropy to an unmipped image.
    let uv = [[0.; 2]; 6];
    let secondary = SecondaryTexture {
        uv: &uv,
        diffuse_alpha: 255,
        width: 1,
        height: 1,
        rgba: &one_pixel,
        mipmaps: false,
    };
    let mixed = renderer
        .prepare(
            &[TexturedDraw {
                mode: SurfaceMode::FacadeBlend,
                secondary: Some(secondary),
                ..draw
            }],
            camera,
            None,
        )
        .unwrap();
    assert_eq!(mixed.draws[0].sampler, renderer.surface_sampler);

    renderer.set_surface_anisotropy(1);
    assert_eq!(
        original,
        capture(&renderer, draw),
        "Original was not restored"
    );
}

#[cfg(feature = "capture")]
fn capture_scene(renderer: &Renderer, scene: &PreparedScene) -> Vec<u8> {
    let size = wgpu::Extent3d {
        width: 256,
        height: 256,
        depth_or_array_layers: 1,
    };
    let texture = |format, usage| {
        renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("anisotropy capture"),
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
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("anisotropy readback"),
        size: 256 * 256 * 4,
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
                bytes_per_row: Some(256 * 4),
                rows_per_image: Some(256),
            },
        },
        size,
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
    buffer.slice(..).get_mapped_range().unwrap().to_vec()
}
