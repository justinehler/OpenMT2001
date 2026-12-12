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
        light_keys: None,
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

#[test]
fn light_key_table_renders_bit_identical_to_colour_stream_across_day_dusk_and_night() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let primary = [220, 200, 180, 255];
    let secondary_rgba = [60, 120, 210, 255];
    let uv2 = [[0.25, 0.75]; 6];
    let alpha = [200u8; 6];
    let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);

    // Six vertex normals covering repeated keys and a constant/hover vertex (key 0).
    let normals: [Option<[f32; 3]>; 6] = [
        Some([0., 1., 0.]),
        Some([1., 0., 0.]),
        Some([0., 1., 0.]), // shares key 1 with vertex 0
        Some([0., 0., -1.]),
        Some([0.57735026, 0.57735026, 0.57735026]),
        None, // direct-colour vertex (light_key == 0, e.g. constant/hover tint)
    ];
    let keys: [u32; 6] = [1, 2, 1, 3, 4, 0];
    let unique_normals = [
        [0., 1., 0.],
        [1., 0., 0.],
        [0., 0., -1.],
        [0.57735026, 0.57735026, 0.57735026],
    ];
    let base = geometry(4);

    // Day, dusk, and night palettes + sun directions.
    let scenarios: [(&str, u32, u32, f32, [f32; 3]); 3] = [
        ("day", 0xfff8f0e0, 0xff506070, 1.25, [0.3, 0.85, -0.43]),
        ("dusk", 0xffd87840, 0xff302848, 1.1, [-0.85, 0.25, 0.46]),
        ("night", 0xff203058, 0xff101828, 1.0, [0.2, -0.7, 0.68]),
    ];

    let lit_modes = [
        SurfaceMode::StaticLit,
        SurfaceMode::StaticOpaque,
        SurfaceMode::StaticCutout,
        SurfaceMode::FacadeBlend,
        SurfaceMode::FacadeOpaque,
    ];

    for mode in lit_modes {
        let secondary = matches!(mode, SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque)
            .then_some(SecondaryTexture {
                uv: &uv2,
                diffuse_alpha: 160,
                width: 1,
                height: 1,
                rgba: &secondary_rgba,
                mipmaps: false,
            });
        // Prepare keyed scene with deliberately wrong direct colours on keyed
        // vertices (proving the shader reads the light table, not Slot 1),
        // while keeping the exact direct colour on vertex 5 (key 0).
        let mut keyed_vertices = base.vertices.clone();
        let mut keyed_specular = base.specular.clone();
        for (i, &key) in keys.iter().enumerate() {
            if key != 0 {
                keyed_vertices[i][3..6].copy_from_slice(&[0.01, 0.99, 0.02]);
                keyed_specular[i] = [0.95, 0.01, 0.95];
            }
        }
        let keyed_draw = TexturedDraw {
            view_projection: None,
            vertices: &keyed_vertices,
            specular: Some(&keyed_specular),
            diffuse_alpha: Some(&alpha),
            light_keys: Some(&keys),
            mode,
            width: 1,
            height: 1,
            rgba: &primary,
            mipmaps: false,
            secondary,
        };
        let mut keyed_scene = renderer.prepare(&[keyed_draw], identity, None).unwrap();

        // Fallback check: before any light table is bound, keyed draws fall
        // back to their direct Slot 1 colours with 0 differing pixels.
        let unkeyed_fallback = TexturedDraw {
            light_keys: None,
            ..keyed_draw
        };
        let fallback_expected = picture(
            &renderer,
            &renderer
                .prepare(&[unkeyed_fallback], identity, None)
                .unwrap(),
        );
        assert_eq!(
            picture(&renderer, &keyed_scene),
            fallback_expected,
            "{mode:?} unbound light-table fallback"
        );

        let mut stream_scene = renderer
            .prepare(&[unkeyed_fallback], identity, None)
            .unwrap();

        let mut previous_frame: Option<Vec<u8>> = None;
        for (step, &(label, diffuse, ambient, scale, raw_sun)) in scenarios.iter().enumerate() {
            let len = (raw_sun[0] * raw_sun[0] + raw_sun[1] * raw_sun[1] + raw_sun[2] * raw_sun[2])
                .sqrt();
            let sun = raw_sun.map(|v| v / len);
            let palette = crate::lighting::Palette::new(diffuse, ambient, diffuse, 0, scale);

            // Build the 1-based light table (entry 0 is sentinel).
            let mut table: Vec<LightTableEntry> = vec![[[0.; 3]; 2]];
            for &normal in &unique_normals {
                let [d, s] = palette.shade_static(normal, sun).unwrap();
                table.push([unpack(d), unpack(s)]);
            }
            // Colour-stream path writes per-vertex diffuse + specular.
            let mut stream_vertices = base.vertices.clone();
            let mut stream_specular = base.specular.clone();
            for (i, normal) in normals.iter().enumerate() {
                if let Some(normal) = normal {
                    let [d, s] = palette.shade_static(*normal, sun).unwrap();
                    stream_vertices[i][3..6].copy_from_slice(&unpack(d));
                    stream_specular[i] = unpack(s);
                }
            }
            let stream_draw = TexturedDraw {
                view_projection: None,
                vertices: &stream_vertices,
                specular: Some(&stream_specular),
                diffuse_alpha: Some(&alpha),
                light_keys: None,
                mode,
                width: 1,
                height: 1,
                rgba: &primary,
                mipmaps: false,
                secondary,
            };
            renderer
                .update_colours_batch(&mut stream_scene, &[(0, stream_draw)])
                .unwrap();
            let expected = picture(&renderer, &stream_scene);

            // Light-key table path uploads ONLY the table; vertex & colour
            // buffers of `keyed_scene` are never touched.
            assert!(
                renderer
                    .sync_light_table(&mut keyed_scene, &table, (step + 1) as u64)
                    .unwrap()
            );
            assert!(
                !renderer
                    .sync_light_table(&mut keyed_scene, &table, (step + 1) as u64)
                    .unwrap(),
                "unchanged generation must skip upload"
            );
            let actual = picture(&renderer, &keyed_scene);
            let differing = actual
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                differing, 0,
                "{mode:?} {label}: light-key table differed from colour stream on {differing} pixels"
            );
            assert_eq!(actual, expected, "{mode:?} {label} RGBA bytes");
            if let Some(prev) = &previous_frame {
                assert_ne!(
                    &actual, prev,
                    "{mode:?} {label} must visibly change from previous hour"
                );
            }
            previous_frame = Some(actual);
        }

        // Table growth (e.g. runtime pose patch adding a new key) recreates
        // the storage buffer cleanly and still matches bit-for-bit.
        let mut grown_keys = keys;
        grown_keys[4] = 5;
        let palette = crate::lighting::Palette::new(0xffe0c080, 0xff304050, 0xffe0c080, 0, 1.2);
        let sun = [0.6, 0.8, 0.0];
        let mut grown_table: Vec<LightTableEntry> = vec![[[0.; 3]; 2]];
        for &normal in &unique_normals {
            let [d, s] = palette.shade_static(normal, sun).unwrap();
            grown_table.push([unpack(d), unpack(s)]);
        }
        let extra_normal = [-0.6, 0.8, 0.0];
        let [ed, es] = palette.shade_static(extra_normal, sun).unwrap();
        grown_table.push([unpack(ed), unpack(es)]);
        let grown_keyed_draw = TexturedDraw {
            light_keys: Some(&grown_keys),
            ..keyed_draw
        };
        renderer
            .update_dynamic_vertices(&mut keyed_scene, 0, &grown_keyed_draw)
            .unwrap();
        renderer
            .sync_light_table(&mut keyed_scene, &grown_table, 99)
            .unwrap();

        let mut grown_vertices = base.vertices.clone();
        let mut grown_specular = base.specular.clone();
        for (i, &key) in grown_keys.iter().enumerate() {
            if key != 0 {
                grown_vertices[i][3..6].copy_from_slice(&grown_table[key as usize][0]);
                grown_specular[i] = grown_table[key as usize][1];
            }
        }
        let grown_stream = renderer
            .prepare(
                &[TexturedDraw {
                    vertices: &grown_vertices,
                    specular: Some(&grown_specular),
                    light_keys: None,
                    ..keyed_draw
                }],
                identity,
                None,
            )
            .unwrap();
        assert_eq!(
            picture(&renderer, &keyed_scene),
            picture(&renderer, &grown_stream),
            "{mode:?} grown light-key table"
        );
    }
}
