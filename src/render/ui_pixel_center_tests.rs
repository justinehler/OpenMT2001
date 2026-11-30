use super::{texture_override_tests::capture, *};

#[test]
fn ui_pixel_centers_preserve_a_one_texel_glyph_outline_at_multiple_scales() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    assert_eq!(
        surface_sampler_descriptor(1).mag_filter,
        wgpu::FilterMode::Linear
    );
    assert_eq!(
        surface_sampler_descriptor(1).min_filter,
        wgpu::FilterMode::Linear
    );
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
    let glyph = crate::font::Font::parse(&table)
        .unwrap()
        .layout(
            &[0],
            crate::font::Layout {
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
        for mode in [
            SurfaceMode::Overlay,
            SurfaceMode::UiDepth,
            SurfaceMode::ResultParticles,
        ] {
            let draw = TexturedDraw {
                view_projection: None,
                vertices: &vertices,
                specular: None,
                diffuse_alpha: None,
                mode,
                width: 3,
                height: 3,
                rgba: &rgba,
                mipmaps: false,
                secondary: None,
            };
            let mut scene = renderer.prepare(&[draw], camera, None).unwrap();
            let pixels = capture(&renderer, &scene);
            assert_eq!(capture(&renderer, &scene), pixels, "retained frame");
            renderer.update_camera(&scene, 0, camera, None).unwrap();
            assert_eq!(capture(&renderer, &scene), pixels, "camera overwrite");
            renderer.update_cameras(&scene, &[camera], None).unwrap();
            assert_eq!(
                capture(&renderer, &scene),
                pixels,
                "shared camera overwrite"
            );
            renderer
                .update_surface(&mut scene, 0, &draw, camera, None)
                .unwrap();
            assert_eq!(capture(&renderer, &scene), pixels, "surface overwrite");
            let pixel = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..(y * 8 + x) * 4 + 3];
            let center = scale as usize;
            let edge = 0;
            if mode == SurfaceMode::ResultParticles {
                assert_ne!(
                    pixel(edge, center),
                    [0, 0, 0],
                    "world particles keep their projection"
                );
            } else {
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
