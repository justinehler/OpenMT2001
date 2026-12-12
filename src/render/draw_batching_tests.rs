//! Tests for empty-draw zero-allocation skipping, shared static vertex/colour
//! buffers with dynamic growth fallback, coplanar-safe opaque draw batching,
//! and `prepare_retaining` + light-table compatibility.
use super::*;

const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

fn gpu_renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

fn quad(x0: f32, y0: f32, x1: f32, y1: f32, z: f32, rgb: [f32; 3]) -> Vec<[f32; 8]> {
    let v = |x, y, u, w| [x, y, z, rgb[0], rgb[1], rgb[2], u, w];
    vec![
        v(x0, y0, 0., 0.),
        v(x1, y0, 1., 0.),
        v(x0, y1, 0., 1.),
        v(x1, y0, 1., 0.),
        v(x1, y1, 1., 1.),
        v(x0, y1, 0., 1.),
    ]
}

fn textured<'a>(vertices: &'a [[f32; 8]], rgba: &'a [u8], mode: SurfaceMode) -> TexturedDraw<'a> {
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

fn render_readback(renderer: &Renderer, scene: &PreparedScene, size: u32) -> Vec<u8> {
    let stride = (size * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let extent = wgpu::Extent3d {
        width: size,
        height: size,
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
    renderer.draw_prepared(
        &color.create_view(&Default::default()),
        &depth.create_view(&Default::default()),
        scene,
    );
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("draw batching readback"),
        size: u64::from(stride * size),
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
                rows_per_image: Some(size),
            },
        },
        extent,
    );
    renderer.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |res| tx.send(res).unwrap());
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
        .flat_map(|row| row[..size as usize * 4].iter().copied())
        .collect();
    buffer.unmap();
    bytes
}

#[test]
fn layout_order_groups_disjoint_triangles_and_preserves_close_and_barrier_order() {
    // Draws 0 and 2 share state 10; draw 1 has state 20.
    // All three sit inside the SAME 8x8x8 cell [0..8)^3, yet draw 1's triangle
    // is separated from draws 0 and 2 by 4 units (> 2 * 0.25), so exact
    // triangle-AABB checking lets state 10 group together.
    let tri_a = [
        [0., 0., 0., 1., 1., 1., 0., 0.],
        [1., 0., 0., 1., 1., 1., 0., 0.],
        [0., 1., 0., 1., 1., 1., 0., 0.],
    ];
    let tri_b = [
        [5., 0., 0., 1., 1., 1., 0., 0.],
        [6., 0., 0., 1., 1., 1., 0., 0.],
        [5., 1., 0., 1., 1., 1., 0., 0.],
    ];
    let tri_c = [
        [0., 5., 0., 1., 1., 1., 0., 0.],
        [1., 5., 0., 1., 1., 1., 0., 0.],
        [0., 6., 0., 1., 1., 1., 0., 0.],
    ];
    let keys = [
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_a,
        },
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 20,
            vertices: &tri_b,
        },
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_c,
        },
    ];
    let order = layout_order(&keys, STATE_SORT_MARGIN, STATE_SORT_CELL);
    assert_eq!(
        order,
        vec![0, 2, 1],
        "disjoint triangles inside one cell must group"
    );

    // Now place draw 1 coplanar with draw 0 and draw 2: exact scene order must hold.
    let tri_overlap = [
        [0., 0., 0., 1., 1., 1., 0., 0.],
        [1., 6., 0., 1., 1., 1., 0., 0.],
        [0., 6., 0., 1., 1., 1., 0., 0.],
    ];
    let coplanar = [
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_a,
        },
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 20,
            vertices: &tri_overlap,
        },
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_c,
        },
    ];
    assert_eq!(
        layout_order(&coplanar, STATE_SORT_MARGIN, STATE_SORT_CELL),
        vec![0, 1, 2],
        "coplanar draws must keep exact scene order"
    );

    // A non-opaque barrier between draws 0 and 2 must never be crossed.
    let barrier = [
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_a,
        },
        LayoutKey {
            opaque: false,
            mode: SurfaceMode::StaticLit,
            bind_id: 20,
            vertices: &tri_b,
        },
        LayoutKey {
            opaque: true,
            mode: SurfaceMode::StaticOpaque,
            bind_id: 10,
            vertices: &tri_c,
        },
    ];
    assert_eq!(
        layout_order(&barrier, STATE_SORT_MARGIN, STATE_SORT_CELL),
        vec![0, 1, 2],
        "opaque draw must never cross a blended barrier"
    );
}

#[test]
fn empty_draws_skip_gpu_resources_and_materialize_on_update() {
    let renderer = gpu_renderer();
    let red = [255, 40, 40, 255];
    let green = [40, 255, 40, 255];
    let blue = [40, 40, 255, 255];
    let q = quad(-0.8, -0.8, 0.8, 0.8, 0.5, [1., 1., 1.]);

    // All-empty scene: zero vertex/colour buffers, zero texture uploads, zero bind groups.
    let empty_draws = [
        textured(&[], &red, SurfaceMode::StaticOpaque),
        textured(&[], &green, SurfaceMode::StaticOpaque),
    ];
    let empty_scene = renderer.prepare_city(&empty_draws, IDENTITY, None).unwrap();
    assert_eq!(renderer.texture_cache.borrow().entries.len(), 0);
    for draw in &empty_scene.draws {
        assert!(draw.vertices.is_none());
        assert!(draw.colours.is_none());
        assert!(draw.resources.is_none());
        assert_eq!(draw.count, 0);
    }

    // Invalid texture dimensions still fail validation even when vertices are empty.
    let invalid = TexturedDraw {
        width: 2,
        height: 2,
        rgba: &red, // 4 bytes instead of 16
        ..textured(&[], &red, SurfaceMode::StaticOpaque)
    };
    assert!(renderer.prepare(&[invalid], IDENTITY, None).is_err());

    // Mixed scene: draws 0 and 2 are empty, draw 1 is non-empty.
    let mixed = [
        textured(&[], &red, SurfaceMode::StaticOpaque),
        textured(&q, &green, SurfaceMode::StaticOpaque),
        textured(&[], &blue, SurfaceMode::StaticOpaque),
    ];
    let mut scene = renderer.prepare_city(&mixed, IDENTITY, None).unwrap();
    assert_eq!(renderer.texture_cache.borrow().entries.len(), 1);
    assert!(scene.draws[0].resources.is_none());
    assert!(scene.draws[0].vertices.is_none());
    assert!(scene.draws[1].resources.is_some());
    assert!(scene.draws[2].resources.is_none());

    // Populating empty draws 0 (via single update) and 2 (via batch update)
    // materializes their GPU resources and matches a fresh prepare bit-for-bit.
    let q0 = quad(-0.9, -0.9, -0.1, 0.9, 0.3, [1., 1., 1.]);
    let q2 = quad(0.1, -0.9, 0.9, 0.9, 0.3, [1., 1., 1.]);
    renderer
        .update_dynamic_vertices(
            &mut scene,
            0,
            &textured(&q0, &red, SurfaceMode::StaticOpaque),
        )
        .unwrap();
    renderer
        .update_dynamic_vertices_batch(
            &mut scene,
            &[(2, textured(&q2, &blue, SurfaceMode::StaticOpaque))],
        )
        .unwrap();
    assert!(scene.draws[0].resources.is_some());
    assert!(scene.draws[2].resources.is_some());
    let expected_draws = [
        textured(&q0, &red, SurfaceMode::StaticOpaque),
        textured(&q, &green, SurfaceMode::StaticOpaque),
        textured(&q2, &blue, SurfaceMode::StaticOpaque),
    ];
    let fresh = renderer.prepare(&expected_draws, IDENTITY, None).unwrap();
    assert_eq!(
        render_readback(&renderer, &scene, 32),
        render_readback(&renderer, &fresh, 32)
    );
}

#[test]
fn shared_vertex_buffer_and_growth_fallback_match_fresh() {
    let renderer = gpu_renderer();
    let white = [255, 255, 255, 255];
    let q0 = quad(-0.9, -0.9, -0.3, 0.9, 0.5, [1., 0., 0.]);
    let q1 = quad(-0.2, -0.9, 0.2, 0.9, 0.5, [0., 1., 0.]);
    let q2 = quad(0.3, -0.9, 0.9, 0.9, 0.5, [0., 0., 1.]);
    let draws = [
        textured(&q0, &white, SurfaceMode::StaticOpaque),
        textured(&q1, &white, SurfaceMode::StaticOpaque),
        textured(&q2, &white, SurfaceMode::StaticOpaque),
    ];
    let mut scene = renderer.prepare(&draws, IDENTITY, None).unwrap();
    // All three draws share ONE geometry buffer and ONE colour buffer.
    let shared_v = scene.draws[0].vertices.clone().unwrap();
    let shared_c = scene.draws[0].colours.clone().unwrap();
    for draw in &scene.draws {
        assert_eq!(draw.vertices.as_ref(), Some(&shared_v));
        assert_eq!(draw.colours.as_ref(), Some(&shared_c));
    }

    // Grow draw 1 beyond its slot: only draw 1 gets a standalone buffer;
    // draws 0 and 2 stay untouched in the shared buffers.
    let mut q1_grown = quad(-0.2, -0.9, 0.2, 0.0, 0.4, [1., 1., 0.]);
    q1_grown.extend(quad(-0.2, 0.0, 0.2, 0.9, 0.4, [0., 1., 1.]));
    renderer
        .update_dynamic_vertices(
            &mut scene,
            1,
            &textured(&q1_grown, &white, SurfaceMode::StaticOpaque),
        )
        .unwrap();
    assert_eq!(scene.draws[0].vertices.as_ref(), Some(&shared_v));
    assert_eq!(scene.draws[2].vertices.as_ref(), Some(&shared_v));
    assert_ne!(scene.draws[1].vertices.as_ref(), Some(&shared_v));
    assert_eq!(scene.draws[1].vertex_offset, 0);
    assert_eq!(scene.draws[1].colour_offset, 0);

    let after_draws = [
        textured(&q0, &white, SurfaceMode::StaticOpaque),
        textured(&q1_grown, &white, SurfaceMode::StaticOpaque),
        textured(&q2, &white, SurfaceMode::StaticOpaque),
    ];
    let fresh = renderer.prepare(&after_draws, IDENTITY, None).unwrap();
    assert_eq!(
        render_readback(&renderer, &scene, 32),
        render_readback(&renderer, &fresh, 32)
    );
}

#[test]
fn prepare_city_state_sorts_coalesces_and_preserves_coplanar_order() {
    let renderer = gpu_renderer();
    let tex_a = [240, 80, 80, 255];
    let tex_b = [80, 240, 80, 255];
    // Four non-overlapping quads placed well apart (using a scaled ortho camera
    // so world separation is >> 2 * STATE_SORT_MARGIN).
    let camera = [
        0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0.5, 1.,
    ];
    let q0 = quad(-18., -18., -10., -10., 0., [1., 1., 1.]);
    let q1 = quad(10., -18., 18., -10., 0., [1., 1., 1.]);
    let q2 = quad(-18., 10., -10., 18., 0., [1., 1., 1.]);
    let q3 = quad(10., 10., 18., 18., 0., [1., 1., 1.]);
    let draws = [
        textured(&q0, &tex_a, SurfaceMode::StaticOpaque),
        textured(&q1, &tex_b, SurfaceMode::StaticOpaque),
        textured(&q2, &tex_a, SurfaceMode::StaticOpaque),
        textured(&q3, &tex_b, SurfaceMode::StaticOpaque),
    ];
    let baseline = renderer.prepare(&draws, camera, None).unwrap();
    let expected = render_readback(&renderer, &baseline, 32);
    let baseline_stats = renderer.last_submit_stats();
    assert_eq!(baseline_stats.draw_calls, 4);

    let city = renderer.prepare_city(&draws, camera, None).unwrap();
    let actual = render_readback(&renderer, &city, 32);
    let city_stats = renderer.last_submit_stats();
    assert_eq!(actual, expected, "batched city must be bit-identical");
    assert_eq!(city_stats.input_draws, 4);
    assert_eq!(
        city_stats.draw_calls, 2,
        "4 interleaved draws -> 2 coalesced calls"
    );
    assert_eq!(
        city_stats.pipeline_binds, 1,
        "one pipeline bind for all 4 draws"
    );
    // 2 group-0 binds + 1 light-table group-1 bind = 3 total bind group binds.
    assert_eq!(city_stats.bind_group_binds, 3);
    // Shared vertex buffer + shared colour buffer bound once each.
    assert_eq!(city_stats.vertex_buffer_binds, 2);

    // Coplanar overlapping draws (same Z=0 plane, same XY footprint):
    // A(red) -> B(green) -> C(red) must keep exact order so C wins over B.
    let full = quad(-16., -16., 16., 16., 0., [1., 1., 1.]);
    let coplanar_draws = [
        textured(&full, &tex_a, SurfaceMode::StaticOpaque),
        textured(&full, &tex_b, SurfaceMode::StaticOpaque),
        textured(&full, &tex_a, SurfaceMode::StaticOpaque),
    ];
    let coplanar_base = renderer.prepare(&coplanar_draws, camera, None).unwrap();
    let coplanar_city = renderer
        .prepare_city(&coplanar_draws, camera, None)
        .unwrap();
    assert_eq!(
        render_readback(&renderer, &coplanar_city, 32),
        render_readback(&renderer, &coplanar_base, 32),
        "coplanar draws must preserve depth-tie winner"
    );
    assert_eq!(
        renderer.last_submit_stats().draw_calls,
        3,
        "coplanar tie chain cannot merge across conflicting middle draw"
    );
}

#[test]
fn prepare_city_retaining_and_light_table_match_fresh() {
    let renderer = gpu_renderer();
    let tex_a = [220, 180, 140, 255];
    let tex_b = [140, 180, 220, 255];
    let camera = [
        0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0.5, 1.,
    ];
    let q0 = quad(-18., -18., -2., -2., 0., [0.5, 0.5, 0.5]);
    let q2 = quad(2., -18., 18., -2., 0., [0.5, 0.5, 0.5]);
    let q4 = quad(-18., 2., -2., 18., 0., [0.5, 0.5, 0.5]);
    let keys_one = [1u32; 6];
    let keys_two = [2u32; 6];
    let before = [
        TexturedDraw {
            light_keys: Some(&keys_one),
            ..textured(&q0, &tex_a, SurfaceMode::StaticOpaque)
        },
        textured(&[], &tex_b, SurfaceMode::StaticOpaque),
        TexturedDraw {
            light_keys: Some(&keys_two),
            ..textured(&q2, &tex_b, SurfaceMode::StaticOpaque)
        },
        textured(&[], &tex_a, SurfaceMode::StaticOpaque),
        TexturedDraw {
            light_keys: Some(&keys_one),
            ..textured(&q4, &tex_a, SurfaceMode::StaticOpaque)
        },
    ];
    let table: [LightTableEntry; 3] = [
        [[0.; 3]; 2],
        [[0.9, 0.6, 0.3], [0.05, 0.05, 0.05]],
        [[0.3, 0.6, 0.9], [0.1, 0.05, 0.0]],
    ];
    let mut previous = renderer.prepare_city(&before, camera, None).unwrap();
    renderer.sync_light_table(&mut previous, &table, 1).unwrap();

    // Next snapshot: draw 1 becomes non-empty, draw 2 becomes empty, draw 3 stays empty,
    // draw 0 & 4 stay unchanged, and camera shifts slightly.
    let q1_new = quad(2., 2., 18., 18., 0., [0.8, 0.8, 0.8]);
    let after = [
        before[0],
        textured(&q1_new, &tex_b, SurfaceMode::StaticOpaque),
        textured(&[], &tex_b, SurfaceMode::StaticOpaque),
        textured(&[], &tex_a, SurfaceMode::StaticOpaque),
        before[4],
    ];
    let camera2 = [
        0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0., 0.05, 0., 0.02, 0., 0.5, 1.,
    ];
    let retained = renderer
        .prepare_retaining(&after, camera2, None, &previous, &before, &[])
        .unwrap()
        .expect("retained city scene");
    let mut fresh = renderer.prepare_city(&after, camera2, None).unwrap();
    renderer.sync_light_table(&mut fresh, &table, 1).unwrap();

    assert_eq!(
        renderer.fingerprint(&retained).unwrap(),
        renderer.fingerprint(&fresh).unwrap(),
        "retained city fingerprint must equal fresh prepare_city"
    );
    assert_eq!(
        render_readback(&renderer, &retained, 32),
        render_readback(&renderer, &fresh, 32),
        "retained city pixels must equal fresh prepare_city"
    );
    // Draw 3 stayed empty with zero GPU allocations.
    assert!(retained.draws[3].resources.is_none());
    assert!(retained.draws[3].vertices.is_none());
}

#[test]
fn degenerate_and_identity_scaled_detail_updates_keep_coalescing() {
    let renderer = gpu_renderer();
    let tex_a = [240, 120, 80, 255];
    let tex_b = [80, 120, 240, 255];
    let camera = [
        0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0., 0.05, 0., 0., 0., 0.5, 1.,
    ];
    let q0 = quad(-18., -18., -10., -10., 0., [1., 1., 1.]);
    let q1 = quad(10., -18., 18., -10., 0., [1., 1., 1.]);
    let q2 = quad(-18., 10., -10., 18., 0., [1., 1., 1.]);
    let q3 = quad(10., 10., 18., 18., 0., [1., 1., 1.]);
    let draws = [
        textured(&q0, &tex_a, SurfaceMode::StaticCutout),
        textured(&q1, &tex_b, SurfaceMode::StaticCutout),
        textured(&q2, &tex_a, SurfaceMode::StaticCutout),
        textured(&q3, &tex_b, SurfaceMode::StaticCutout),
    ];
    let mut city = renderer.prepare_city(&draws, camera, None).unwrap();

    // Collapse draw 1 to degenerate triangles (as DetailVisibility does when hidden),
    // and apply a 1-ULP identity-scale Y rewrite to draw 2.
    let collapsed = vec![q1[0]; q1.len()];
    let mut ulp_y = q2.clone();
    for v in &mut ulp_y {
        v[1] = f32::from_bits(v[1].to_bits() + 1);
    }
    renderer
        .update_dynamic_vertices(
            &mut city,
            1,
            &textured(&collapsed, &tex_b, SurfaceMode::StaticCutout),
        )
        .unwrap();
    renderer
        .update_dynamic_vertices(
            &mut city,
            2,
            &textured(&ulp_y, &tex_a, SurfaceMode::StaticCutout),
        )
        .unwrap();
    assert!(city.draws[1].degenerate);
    assert!(city.draws[1].state_sorted);
    assert!(city.draws[2].state_sorted);

    let expected_draws = [
        textured(&q0, &tex_a, SurfaceMode::StaticCutout),
        textured(&collapsed, &tex_b, SurfaceMode::StaticCutout),
        textured(&ulp_y, &tex_a, SurfaceMode::StaticCutout),
        textured(&q3, &tex_b, SurfaceMode::StaticCutout),
    ];
    let baseline = renderer.prepare(&expected_draws, camera, None).unwrap();
    let city_pixels = render_readback(&renderer, &city, 32);
    let stats = renderer.last_submit_stats();
    let baseline_pixels = render_readback(&renderer, &baseline, 32);
    assert_eq!(city_pixels, baseline_pixels);
    // Draw 1 is skipped as degenerate; draws 0 and 2 still coalesce into 1 call,
    // and draw 3 is 1 call -> 2 total draw calls!
    assert_eq!(stats.draw_calls, 2);

    // Moving a draw vertically beyond tolerance clears state_sorted safely.
    let mut shifted = q2.clone();
    for v in &mut shifted {
        v[1] += 2.0;
    }
    renderer
        .update_dynamic_vertices(
            &mut city,
            2,
            &textured(&shifted, &tex_a, SurfaceMode::StaticCutout),
        )
        .unwrap();
    assert!(!city.draws[2].state_sorted);
}
