//! A retained scene must equal a fresh `prepare` of the same draws: the same
//! GPU contents, read back, and the same pixels.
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
            [
                x + corner[0] * 0.5 + (i / 3) as f32 * 0.05,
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

fn draw<'a>(
    vertices: &'a [[f32; 8]],
    rgba: &'a [u8],
    width: u32,
    mode: SurfaceMode,
) -> TexturedDraw<'a> {
    TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    }
}

fn assert_equals_fresh(
    renderer: &Renderer,
    retained: &PreparedScene,
    draws: &[TexturedDraw<'_>],
    camera: [f32; 16],
    fog: Option<EyeFog>,
) {
    let fresh = renderer.prepare(draws, camera, fog).unwrap();
    assert_eq!(
        renderer.fingerprint(retained).unwrap(),
        renderer.fingerprint(&fresh).unwrap()
    );
    assert_eq!(capture(renderer, retained), capture(renderer, &fresh));
}

#[test]
#[ignore = "requires GPU"]
fn a_retained_scene_equals_a_fresh_prepare() {
    let renderer = renderer();
    let white = [255u8; 4];
    let tinted = [200, 120, 255, 255, 40, 255, 90, 255];
    let other = [10u8, 200, 30, 255];
    let before_sets: Vec<_> = (0..10)
        .map(|i| triangles(i * 7 + 1, 3 * (1 + i as usize % 3)))
        .collect();
    let before: Vec<_> = before_sets
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if i % 3 == 1 {
                draw(v, &tinted, 2, SurfaceMode::Diagnostic)
            } else {
                draw(v, &white, 1, SurfaceMode::Diagnostic)
            }
        })
        .collect();
    let previous = renderer.prepare(&before, IDENTITY, None).unwrap();
    let previous_fingerprint = renderer.fingerprint(&previous).unwrap();

    // The next snapshot: draw 1 and 6 grow, 2 shrinks, 3 empties, 4 gets a
    // different image, 5 changes colour only, the rest are untouched, and the
    // camera moved.
    let mut after_sets = before_sets.clone();
    after_sets[1] = triangles(50, 15);
    after_sets[6] = triangles(51, 12);
    after_sets[2] = triangles(52, 3);
    after_sets[3] = Vec::new();
    for vertex in &mut after_sets[5] {
        vertex[3] = 0.25;
    }
    let mut after: Vec<_> = before
        .iter()
        .zip(&after_sets)
        .map(|(draw, vertices)| TexturedDraw { vertices, ..*draw })
        .collect();
    after[4] = TexturedDraw {
        rgba: &other,
        width: 1,
        ..after[4]
    };
    let camera = [
        0.9, 0., 0., 0., 0., 0.9, 0., 0., 0., 0., 1., 0., 0.05, 0., 0., 1.,
    ];
    let fog = Some(EyeFog {
        color: 0xff204080,
        start: 0.,
        end: 4.,
    });
    let retained = renderer
        .prepare_retaining(&after, camera, fog, &previous, &before, &[])
        .unwrap()
        .expect("same shape");
    assert_equals_fresh(&renderer, &retained, &after, camera, fog);

    // Untouched draws kept their GPU resources; changed images were replaced.
    for index in [0usize, 5, 7, 8, 9] {
        assert_eq!(
            retained.draws[index].bind_group(),
            previous.draws[index].bind_group()
        );
    }
    assert_ne!(
        retained.draws[4].bind_group(),
        previous.draws[4].bind_group()
    );
    assert_ne!(
        previous_fingerprint,
        renderer.fingerprint(&retained).unwrap()
    );
}

#[test]
#[ignore = "requires GPU"]
fn forced_draws_and_unmatched_scenes_are_handled() {
    let renderer = renderer();
    let white = [255u8; 4];
    let sets: Vec<_> = (0..4).map(|i| triangles(i * 5 + 2, 6)).collect();
    let draws: Vec<_> = sets
        .iter()
        .map(|v| draw(v, &white, 1, SurfaceMode::Diagnostic))
        .collect();
    let mut previous = renderer.prepare(&draws, IDENTITY, None).unwrap();
    // A GPU-only change (as a hover tint makes) to draw 2: only forcing the
    // draw puts the scene's own data back.
    let tint = triangles(60, 6);
    renderer
        .update_dynamic_vertices(
            &mut previous,
            2,
            &draw(&tint, &white, 1, SurfaceMode::Diagnostic),
        )
        .unwrap();
    let forced = renderer
        .prepare_retaining(&draws, IDENTITY, None, &previous, &draws, &[2])
        .unwrap()
        .unwrap();
    assert_equals_fresh(&renderer, &forced, &draws, IDENTITY, None);
    assert_ne!(
        forced.draws[2].bind_group(),
        renderer.prepare(&draws, IDENTITY, None).unwrap().draws[2].bind_group()
    );

    // Different length: no match.
    assert!(
        renderer
            .prepare_retaining(&draws[..3], IDENTITY, None, &previous, &draws, &[])
            .unwrap()
            .is_none()
    );
    assert!(
        renderer
            .prepare_retaining(&draws[..3], IDENTITY, None, &previous, &draws[..3], &[])
            .unwrap()
            .is_none()
    );
    // A different material at an index is uploaded again.
    let mut changed = draws.clone();
    changed[1].mode = SurfaceMode::StaticOpaque;
    let retained = renderer
        .prepare_retaining(&changed, IDENTITY, None, &previous, &draws, &[2])
        .unwrap()
        .unwrap();
    assert_equals_fresh(&renderer, &retained, &changed, IDENTITY, None);
}

#[test]
#[ignore = "requires GPU"]
fn changing_a_setting_makes_old_scenes_unmatchable() {
    let mut renderer = renderer();
    let white = [255u8; 4];
    let set = triangles(3, 3);
    let draws = [draw(&set, &white, 1, SurfaceMode::Diagnostic)];
    let previous = renderer.prepare(&draws, IDENTITY, None).unwrap();
    assert!(
        renderer
            .prepare_retaining(&draws, IDENTITY, None, &previous, &draws, &[])
            .unwrap()
            .is_some()
    );
    renderer.set_surface_anisotropy(4);
    assert!(
        renderer
            .prepare_retaining(&draws, IDENTITY, None, &previous, &draws, &[])
            .unwrap()
            .is_none()
    );
}

#[test]
#[ignore = "requires GPU"]
fn a_retained_scene_keeps_its_light_table_until_the_generation_moves() {
    let renderer = renderer();
    let white = [255u8; 4];
    let sets: Vec<_> = (0..3).map(|i| triangles(i * 5 + 2, 6)).collect();
    let draws: Vec<_> = sets
        .iter()
        .map(|v| draw(v, &white, 1, SurfaceMode::Diagnostic))
        .collect();
    let table = [[[0.; 3]; 2], [[0.25; 3], [0.5; 3]], [[0.75; 3], [1.; 3]]];
    let mut previous = renderer.prepare(&draws, IDENTITY, None).unwrap();
    assert!(renderer.sync_light_table(&mut previous, &table, 7).unwrap());
    let mut retained = renderer
        .prepare_retaining(&draws, IDENTITY, None, &previous, &draws, &[])
        .unwrap()
        .expect("same shape");
    // The same buffer and bindings come along; nothing is uploaded again.
    assert_eq!(
        retained.light_table.as_ref().map(|t| &t.buffer),
        previous.light_table.as_ref().map(|t| &t.buffer)
    );
    assert!(!renderer.sync_light_table(&mut retained, &table, 7).unwrap());
    assert!(renderer.sync_light_table(&mut retained, &table, 8).unwrap());
    assert_eq!(retained.light_table.as_ref().map(|t| t.generation), Some(8));
}
