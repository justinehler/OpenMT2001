use super::*;

fn camera() -> crate::flyby::CameraSample {
    crate::flyby::CameraSample {
        eye: [0., 10., 0.],
        target: [0., 10., -1.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    }
}

#[test]
fn disabled_shared_effects_hide_clouds_through_camera_updates() {
    let mut scene = super::draw_distance_tests::scene();
    let page = |mode| {
        let mut draw = OwnedDraw::texture_page(mode, 1, 1, Arc::from([47; 4]));
        draw.vertices = vec![[0.; 8]; 16 * 384];
        draw.specular = None;
        draw
    };
    scene.draws = vec![page(SurfaceMode::Sky), page(SurfaceMode::Clouds)];
    scene.reframe(camera()).unwrap();
    let visible = scene.draws[1].active_vertices.unwrap();
    assert!(visible > 0);
    let changed = scene.apply_water_options(false, 2).unwrap();
    assert!(changed.contains(&1));
    assert_eq!(scene.draws[1].active_vertices, Some(0));
    scene.reframe(camera()).unwrap();
    assert_eq!(scene.draws[1].active_vertices, Some(0));
    let mut replacement = scene.clone();
    replacement.draws[1].active_vertices = Some(visible);
    replacement.animation.as_mut().unwrap().effects_enabled = true;
    replacement.retain_environment(&scene).unwrap();
    assert_eq!(replacement.draws[1].active_vertices, Some(0));
    assert!(scene.apply_water_options(true, 2).unwrap().contains(&1));
    assert_eq!(scene.draws[1].active_vertices, Some(visible));
}
