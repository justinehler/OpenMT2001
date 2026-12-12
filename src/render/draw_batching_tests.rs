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
    let order = layout_order(&keys, STATE_SORT_MARGIN);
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
        layout_order(&coplanar, STATE_SORT_MARGIN),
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
        layout_order(&barrier, STATE_SORT_MARGIN),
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

#[test]
fn close_cross_state_pairs_matches_bruteforce_bvh_and_huge_triangles() {
    let mut state: u64 = 0x517c_c1b7_2722_0a95;
    let mut next_f32 = || -> f32 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 40) as f32) / ((1u32 << 24) as f32)
    };
    let make_tri = |x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32| -> [[f32; 8]; 3] {
        [
            [x, y, z, 1., 1., 1., 0., 0.],
            [x + dx, y, z + dz, 1., 1., 1., 1., 0.],
            [x, y + dy, z, 1., 1., 1., 0., 1.],
        ]
    };

    // Build 28 draws across 5 states with:
    // - multi-level BVH meshes (up to 40 triangles each),
    // - huge triangles spanning the scene,
    // - single-triangle draws (fast-path),
    // - degenerate triangles mixed in and an all-degenerate draw.
    let mut meshes: Vec<Vec<[f32; 8]>> = Vec::new();
    let mut groups: Vec<usize> = Vec::new();
    for d in 0..28usize {
        let mut verts = Vec::new();
        if d == 3 {
            // All-degenerate draw.
            verts.extend_from_slice(&[
                [1., 1., 1., 1., 1., 1., 0., 0.],
                [1., 1., 1., 1., 1., 1., 0., 0.],
                [2., 2., 2., 1., 1., 1., 0., 0.],
            ]);
        } else if d == 7 || d == 19 {
            // Single non-degenerate triangle draw.
            let x = (d as f32) * 1.5;
            verts.extend_from_slice(&make_tri(x, 0., 0., 1.2, 1.2, 0.5));
        } else {
            let tri_count = if d % 4 == 0 { 36 } else { 14 };
            let ox = next_f32() * 30.0;
            let oy = next_f32() * 8.0;
            let oz = next_f32() * 30.0;
            for t in 0..tri_count {
                if t % 7 == 0 {
                    // Interleaved degenerate triangle.
                    verts.extend_from_slice(&[
                        [ox, oy, oz, 1., 1., 1., 0., 0.],
                        [ox, oy, oz, 1., 1., 1., 0., 0.],
                        [ox + 5., oy, oz, 1., 1., 1., 0., 0.],
                    ]);
                } else {
                    let x = ox + next_f32() * 12.0;
                    let y = oy + next_f32() * 4.0;
                    let z = oz + next_f32() * 12.0;
                    verts.extend_from_slice(&make_tri(x, y, z, 1.5, 1.0, 1.5));
                }
            }
            if d == 0 || d == 12 {
                // Huge ground triangle spanning the whole test volume.
                verts.extend_from_slice(&make_tri(-20., 0.1, -20., 80., 0.1, 80.));
            }
        }
        meshes.push(verts);
        groups.push(d % 5);
    }

    let keys: Vec<LayoutKey<'_>> = meshes
        .iter()
        .enumerate()
        .map(|(i, verts)| LayoutKey {
            opaque: true,
            mode: if i % 2 == 0 {
                SurfaceMode::StaticOpaque
            } else {
                SurfaceMode::FacadeOpaque
            },
            bind_id: (groups[i] + 1) as u64,
            vertices: verts,
        })
        .collect();
    let run: Vec<usize> = (0..keys.len()).collect();
    let actual = close_cross_state_pairs(&keys, &run, &groups, STATE_SORT_MARGIN);

    // Brute-force O(T^2) reference.
    let tri_boxes: Vec<Vec<[[f32; 3]; 2]>> = meshes
        .iter()
        .map(|verts| {
            verts
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|tri| {
                    tri[0][..3] != tri[1][..3]
                        && tri[1][..3] != tri[2][..3]
                        && tri[0][..3] != tri[2][..3]
                })
                .map(|tri| {
                    [
                        [
                            tri[0][0].min(tri[1][0]).min(tri[2][0]) - STATE_SORT_MARGIN,
                            tri[0][1].min(tri[1][1]).min(tri[2][1]) - STATE_SORT_MARGIN,
                            tri[0][2].min(tri[1][2]).min(tri[2][2]) - STATE_SORT_MARGIN,
                        ],
                        [
                            tri[0][0].max(tri[1][0]).max(tri[2][0]) + STATE_SORT_MARGIN,
                            tri[0][1].max(tri[1][1]).max(tri[2][1]) + STATE_SORT_MARGIN,
                            tri[0][2].max(tri[1][2]).max(tri[2][2]) + STATE_SORT_MARGIN,
                        ],
                    ]
                })
                .collect()
        })
        .collect();
    let mut expected = Vec::new();
    for a in 0..meshes.len() {
        for b in (a + 1)..meshes.len() {
            if groups[a] == groups[b] {
                continue;
            }
            if tri_boxes[a]
                .iter()
                .any(|ba| tri_boxes[b].iter().any(|bb| boxes_overlap(ba, bb)))
            {
                expected.push((a as u32, b as u32));
            }
        }
    }
    assert_eq!(
        actual, expected,
        "BVH cross-state conflict detection must match brute-force exactly"
    );

    // Conflict-free fast path in schedule_opaque_run chains matching modes
    // and preserves per-state scene order.
    let far: Vec<Vec<[f32; 8]>> = (0..6)
        .map(|i| make_tri((i as f32) * 20.0, 0., 0., 1., 1., 1.).to_vec())
        .collect();
    let modes = [
        SurfaceMode::StaticOpaque,
        SurfaceMode::FacadeOpaque,
        SurfaceMode::StaticOpaque,
        SurfaceMode::FacadeOpaque,
        SurfaceMode::StaticOpaque,
        SurfaceMode::FacadeOpaque,
    ];
    let binds = [1u64, 2, 3, 2, 1, 4];
    let disjoint: Vec<LayoutKey<'_>> = (0..6)
        .map(|i| LayoutKey {
            opaque: true,
            mode: modes[i],
            bind_id: binds[i],
            vertices: &far[i],
        })
        .collect();
    assert_eq!(
        layout_order(&disjoint, STATE_SORT_MARGIN),
        vec![0, 4, 2, 1, 3, 5],
        "conflict-free run must group states and chain matching pipeline modes"
    );
}

#[test]
fn frustum_culling_matches_unculled_pixels_and_handles_edge_cases() {
    let renderer = gpu_renderer();
    let white = [255u8; 4];
    let blue = [80u8, 130, 240, 255];
    let green = [60u8, 220, 90, 255];

    // 0: strictly on-screen centre quad
    let onscreen = quad(-0.3, -0.3, 0.3, 0.3, 0.4, [0.9, 0.2, 0.2]);
    // 1..6: strictly off-screen across all 6 frustum planes (L, R, B, T, Near, Far)
    let off_left = quad(-3.0, -0.2, -1.5, 0.2, 0.5, [1., 1., 0.]);
    let off_right = quad(1.5, -0.2, 3.0, 0.2, 0.5, [1., 0., 1.]);
    let off_bottom = quad(-0.2, -3.0, 0.2, -1.5, 0.5, [0., 1., 1.]);
    let off_top = quad(-0.2, 1.5, 0.2, 3.0, 0.5, [0.5, 0.5, 1.]);
    let off_near = quad(-0.4, -0.4, 0.4, 0.4, -0.5, [1., 0.5, 0.]);
    let off_far = quad(-0.4, -0.4, 0.4, 0.4, 1.5, [0., 0.5, 1.]);
    // 7: touching exact viewport edge (x = 1.0, must NEVER be clipped)
    let edge_right = quad(0.95, -0.4, 1.2, 0.4, 0.3, [0.2, 0.9, 0.4]);
    // 8: touching exact near plane (z = 0.0, must NEVER be clipped)
    let edge_near = quad(-0.9, -0.9, -0.5, -0.5, 0.0, [0.4, 0.4, 0.95]);
    // 9: huge triangle whose 3 vertices are all far outside the frustum,
    // yet spans across the viewport!
    let huge_tri = vec![
        [-1000.0, -1000.0, 0.7, 0.2, 0.3, 0.4, 0.0, 0.0],
        [1000.0, -1000.0, 0.7, 0.2, 0.3, 0.4, 1.0, 0.0],
        [0.0, 1000.0, 0.7, 0.2, 0.3, 0.4, 0.5, 1.0],
    ];
    // 10: dynamic draw that starts off-screen, then moves on-screen and back off-screen.
    let dynamic_off = quad(4.0, 4.0, 4.5, 4.5, 0.2, [0.95, 0.95, 0.2]);
    let dynamic_on = quad(-0.2, 0.5, 0.2, 0.85, 0.2, [0.95, 0.95, 0.2]);
    // 11: non-finite vertex (world_aabb must be None -> never falsely culled).
    let nonfinite = vec![
        [f32::NAN, 0.0, 0.5, 1., 1., 1., 0., 0.],
        [0.1, 0.0, 0.5, 1., 1., 1., 1., 0.],
        [0.0, 0.1, 0.5, 1., 1., 1., 0., 1.],
    ];

    let draws = vec![
        textured(&onscreen, &white, SurfaceMode::StaticOpaque),
        textured(&off_left, &blue, SurfaceMode::StaticOpaque),
        textured(&off_right, &green, SurfaceMode::StaticOpaque),
        textured(&off_bottom, &white, SurfaceMode::StaticLit),
        textured(&off_top, &blue, SurfaceMode::StaticLit),
        textured(&off_near, &green, SurfaceMode::StaticOpaque),
        textured(&off_far, &white, SurfaceMode::StaticOpaque),
        textured(&edge_right, &green, SurfaceMode::StaticOpaque),
        textured(&edge_near, &blue, SurfaceMode::StaticOpaque),
        textured(&huge_tri, &white, SurfaceMode::StaticOpaque),
        textured(&dynamic_off, &white, SurfaceMode::StaticLit),
        textured(&nonfinite, &white, SurfaceMode::StaticLit),
    ];

    let mut scene = renderer.prepare_city(&draws, IDENTITY, None).unwrap();

    // 1. Identity camera: 7 off-screen draws culled, pixels bit-identical.
    renderer.set_frustum_cull(false);
    let unculled = render_readback(&renderer, &scene, 64);
    let stats_off = renderer.last_submit_stats();
    assert_eq!(stats_off.culled_draws, 0);

    renderer.set_frustum_cull(true);
    let culled = render_readback(&renderer, &scene, 64);
    let stats_on = renderer.last_submit_stats();
    assert_eq!(culled, unculled, "frustum culling must be bit-identical");
    assert_eq!(
        stats_on.culled_draws, 7,
        "all 6 out-of-frustum planes + offscreen dynamic draw must be culled"
    );
    assert!(
        stats_on.submitted_vertices < stats_off.submitted_vertices,
        "culled submission must submit fewer vertices"
    );

    // 2. Dynamic draw moves on-screen: world_aabb updates and it renders.
    let dyn_draw_on = textured(&dynamic_on, &white, SurfaceMode::StaticLit);
    renderer
        .update_dynamic_vertices(&mut scene, 10, &dyn_draw_on)
        .unwrap();
    renderer.set_frustum_cull(false);
    let unculled_dyn = render_readback(&renderer, &scene, 64);
    renderer.set_frustum_cull(true);
    let culled_dyn = render_readback(&renderer, &scene, 64);
    let stats_dyn = renderer.last_submit_stats();
    assert_eq!(
        culled_dyn, unculled_dyn,
        "dynamic draw moved on-screen must match unculled pixels"
    );
    assert_eq!(stats_dyn.culled_draws, 6);
    assert_ne!(
        culled_dyn, culled,
        "moving dynamic draw on-screen must change rendered pixels"
    );

    // 3. Camera pans right by +2.0: `off_right` enters view, `onscreen` exits.
    let shifted = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -2.0, 0., 0., 1.,
    ];
    let cameras = vec![shifted; draws.len()];
    renderer.update_cameras(&scene, &cameras, None).unwrap();
    renderer.set_frustum_cull(false);
    let unculled_pan = render_readback(&renderer, &scene, 64);
    renderer.set_frustum_cull(true);
    let culled_pan = render_readback(&renderer, &scene, 64);
    assert_eq!(
        culled_pan, unculled_pan,
        "panned camera must match unculled pixels bit-for-bit"
    );
}

#[test]
fn prepare_city_retaining_handles_insert_remove_and_light_table() {
    let renderer = gpu_renderer();
    let white = [255u8; 4];
    let red = [230u8, 60, 60, 255];
    let blue = [60u8, 120, 230, 255];
    let green = [60u8, 210, 90, 255];

    let q0 = quad(-0.9, -0.9, -0.5, -0.5, 0.5, [1., 1., 1.]);
    let q1 = quad(-0.4, -0.4, 0.0, 0.0, 0.4, [1., 1., 1.]);
    let q2 = quad(0.1, 0.1, 0.5, 0.5, 0.3, [1., 1., 1.]);
    let q3 = quad(0.55, 0.55, 0.9, 0.9, 0.2, [1., 1., 1.]);
    let q_ins = quad(-0.8, 0.4, -0.4, 0.8, 0.35, [0.9, 0.8, 0.2]);
    let q1_grown = {
        let mut v = quad(-0.4, -0.4, 0.0, 0.0, 0.4, [0.4, 0.9, 0.9]);
        v.extend(quad(-0.35, -0.35, -0.05, -0.05, 0.38, [0.9, 0.4, 0.9]));
        v
    };
    let lk1 = vec![1u32; q0.len()];
    let lk2 = vec![2u32; q3.len()];
    let empty: Vec<[f32; 8]> = Vec::new();

    let mut d0 = textured(&q0, &white, SurfaceMode::StaticOpaque);
    d0.light_keys = Some(&lk1);
    let mut d3 = textured(&q3, &blue, SurfaceMode::StaticOpaque);
    d3.light_keys = Some(&lk2);

    let before = vec![
        d0,
        textured(&q1, &red, SurfaceMode::StaticOpaque),
        textured(&empty, &green, SurfaceMode::StaticLit),
        textured(&q2, &green, SurfaceMode::StaticLit),
        d3,
    ];
    let table_v1 = [
        [[0.; 3]; 2],
        [[0.9, 0.3, 0.2], [0.05, 0.05, 0.05]],
        [[0.2, 0.4, 0.95], [0.1, 0.1, 0.1]],
    ];
    let table_v2 = [
        [[0.; 3]; 2],
        [[0.3, 0.9, 0.4], [0.0, 0.0, 0.0]],
        [[0.95, 0.7, 0.2], [0.05, 0.05, 0.05]],
    ];

    let mut prev = renderer.prepare_city(&before, IDENTITY, None).unwrap();
    assert!(renderer.sync_light_table(&mut prev, &table_v1, 1).unwrap());

    // Step A: insert a draw in the middle, grow q1 in place, materialize empty draw.
    let after_insert = vec![
        d0,
        textured(&q1_grown, &red, SurfaceMode::StaticOpaque),
        textured(&q_ins, &green, SurfaceMode::StaticLit),
        textured(&q_ins, &white, SurfaceMode::StaticOpaque),
        textured(&q2, &green, SurfaceMode::StaticLit),
        d3,
    ];
    let mut ret_ins = renderer
        .prepare_retaining(&after_insert, IDENTITY, None, &prev, &before, &[])
        .unwrap()
        .expect("city prepare_retaining must handle draw insertion");
    // Unchanged draws 0 and tail draw d3 kept their original GPU buffers & bind groups.
    assert_eq!(ret_ins.draws[0].vertices, prev.draws[0].vertices);
    assert_eq!(ret_ins.draws[5].vertices, prev.draws[4].vertices);
    assert_eq!(ret_ins.draws[5].bind_group(), prev.draws[4].bind_group());
    // Same light table generation: no re-upload.
    assert!(
        !renderer
            .sync_light_table(&mut ret_ins, &table_v1, 1)
            .unwrap()
    );

    let mut fresh_ins = renderer
        .prepare_city(&after_insert, IDENTITY, None)
        .unwrap();
    renderer
        .sync_light_table(&mut fresh_ins, &table_v1, 1)
        .unwrap();
    assert_eq!(
        renderer.fingerprint(&ret_ins).unwrap(),
        renderer.fingerprint(&fresh_ins).unwrap(),
        "insert fingerprint must match fresh prepare_city"
    );
    assert_eq!(
        render_readback(&renderer, &ret_ins, 64),
        render_readback(&renderer, &fresh_ins, 64),
        "insert pixels must match fresh prepare_city"
    );

    // Step B: remove two draws from the middle, bump light table generation.
    let after_remove = vec![d0, textured(&q2, &green, SurfaceMode::StaticLit), d3];
    let mut ret_rem = renderer
        .prepare_retaining(&after_remove, IDENTITY, None, &ret_ins, &after_insert, &[])
        .unwrap()
        .expect("city prepare_retaining must handle draw removal");
    assert_eq!(ret_rem.draws[0].vertices, prev.draws[0].vertices);
    assert_eq!(ret_rem.draws[2].vertices, prev.draws[4].vertices);
    assert!(
        renderer
            .sync_light_table(&mut ret_rem, &table_v2, 2)
            .unwrap()
    );

    let mut fresh_rem = renderer
        .prepare_city(&after_remove, IDENTITY, None)
        .unwrap();
    renderer
        .sync_light_table(&mut fresh_rem, &table_v2, 2)
        .unwrap();
    assert_eq!(
        renderer.fingerprint(&ret_rem).unwrap(),
        renderer.fingerprint(&fresh_rem).unwrap(),
        "remove fingerprint must match fresh prepare_city"
    );
    assert_eq!(
        render_readback(&renderer, &ret_rem, 64),
        render_readback(&renderer, &fresh_rem, 64),
        "remove pixels must match fresh prepare_city"
    );
}
