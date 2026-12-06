//! A prepared scene keeps all its vertices in one buffer and resolves each
//! image once. Neither may change a pixel: every test renders the same draws
//! through the shared and the separate paths and compares the bytes.
use super::texture_override_tests::capture;
use super::*;

const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

/// Triangles tiled over the clip square, `count` vertices each, in a colour
/// derived from `seed`. Depth differs by seed so overlaps resolve the same way.
fn triangles(seed: u32, count: usize) -> Vec<[f32; 8]> {
    let colour = [
        (seed % 3) as f32 / 2.,
        ((seed / 3) % 3) as f32 / 2.,
        ((seed / 9) % 3) as f32 / 2.,
    ];
    let x = (seed % 4) as f32 * 0.5 - 1.;
    let y = ((seed / 4) % 4) as f32 * 0.5 - 1.;
    let z = 0.2 + (seed % 5) as f32 * 0.1;
    (0..count)
        .map(|i| {
            let corner = [[0., 0.], [0.9, 0.], [0., 0.9]][i % 3];
            let shift = (i / 3) as f32 * 0.05;
            [
                x + corner[0] * 0.5 + shift,
                y + corner[1] * 0.5,
                z,
                colour[0],
                colour[1],
                colour[2],
                corner[0],
                corner[1],
            ]
        })
        .collect()
}

fn draw<'a>(vertices: &'a [[f32; 8]], rgba: &'a [u8], width: u32) -> TexturedDraw<'a> {
    TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        mode: SurfaceMode::Diagnostic,
        width,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    }
}

#[test]
#[ignore = "requires GPU"]
fn shared_vertex_buffer_and_image_lookup_leave_every_pixel_unchanged() {
    let renderer = renderer();
    let white = [255u8; 4];
    let tinted = [200, 120, 255, 255, 40, 255, 90, 255];
    let counts = [3usize, 6, 0, 9, 3, 12, 3, 0, 6];
    let sets: Vec<_> = counts
        .iter()
        .enumerate()
        .map(|(i, &count)| triangles(i as u32 * 7 + 1, count))
        .collect();
    let draws: Vec<_> = sets
        .iter()
        .enumerate()
        .map(|(i, vertices)| {
            // Some draws share one image slice, others have their own.
            if i % 3 == 1 {
                draw(vertices, &tinted, 2)
            } else {
                draw(vertices, &white, 1)
            }
        })
        .collect();
    let shared = renderer
        .prepare_scene(&draws, IDENTITY, None, true)
        .unwrap();
    let separate = renderer
        .prepare_scene(&draws, IDENTITY, None, false)
        .unwrap();
    assert!(
        shared
            .draws
            .windows(2)
            .all(|pair| pair[0].vertices == pair[1].vertices),
        "the shared path must use one buffer"
    );
    assert!(
        separate
            .draws
            .windows(2)
            .all(|pair| pair[0].vertices != pair[1].vertices),
        "the separate path must use one buffer per draw"
    );
    let before = capture(&renderer, &separate);
    assert_eq!(capture(&renderer, &shared), before);
    assert!(
        before.chunks(4).any(|pixel| pixel != &before[..4]),
        "the scene must draw something"
    );
}

#[test]
#[ignore = "requires GPU"]
fn retained_updates_after_a_shared_prepare_match_separate_buffers() {
    let renderer = renderer();
    let white = [255u8; 4];
    let sets: Vec<_> = (0..6)
        .map(|i| triangles(i * 5 + 2, 3 + 3 * (i as usize % 3)))
        .collect();
    let draws: Vec<_> = sets
        .iter()
        .map(|vertices| draw(vertices, &white, 1))
        .collect();
    let mut shared = renderer
        .prepare_scene(&draws, IDENTITY, None, true)
        .unwrap();
    let mut separate = renderer
        .prepare_scene(&draws, IDENTITY, None, false)
        .unwrap();

    let grown = triangles(31, 15);
    let shrunk = triangles(40, 3);
    let moved = triangles(11, 6);
    let empty: Vec<[f32; 8]> = Vec::new();
    let batch = [
        (1usize, draw(&grown, &white, 1)),
        (2, draw(&shrunk, &white, 1)),
        (3, draw(&empty, &white, 1)),
    ];
    for scene in [&mut shared, &mut separate] {
        renderer
            .update_dynamic_vertices_batch(scene, &batch)
            .unwrap();
    }
    assert_eq!(capture(&renderer, &shared), capture(&renderer, &separate));

    for scene in [&mut shared, &mut separate] {
        renderer
            .update_dynamic_vertices(scene, 4, &draw(&moved, &white, 1))
            .unwrap();
        renderer
            .update_dynamic_surface(scene, 0, &draw(&grown, &white, 1), IDENTITY, None)
            .unwrap();
        // A neighbour of the grown draws is written again after them.
        renderer
            .update_dynamic_vertices(scene, 5, &draw(&moved, &white, 1))
            .unwrap();
    }
    assert_eq!(capture(&renderer, &shared), capture(&renderer, &separate));
    assert_eq!(shared.draws[0].count, 15);
    assert_eq!(shared.draws[3].count, 0);
}

#[test]
#[ignore = "requires GPU"]
fn one_image_slice_is_one_texture_and_distinct_pixels_stay_distinct() {
    let renderer = renderer();
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 255, 255];
    let vertices = triangles(3, 3);
    let draws = [
        draw(&vertices, &red, 1),
        draw(&vertices, &red, 1),
        draw(&vertices, &blue, 1),
    ];
    let scene = renderer
        .prepare_scene(&draws, IDENTITY, None, true)
        .unwrap();
    assert_eq!(scene.draws[0].texture, scene.draws[1].texture);
    assert_ne!(scene.draws[0].texture, scene.draws[2].texture);
    assert!(
        renderer.image_lookups.borrow().is_none(),
        "lookups end with prepare"
    );
}
