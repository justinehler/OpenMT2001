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
fn disabled_shared_effects_select_opaque_facades_across_daylight_changes() {
    let mut scene = super::draw_distance_tests::scene();
    let mut draw = OwnedDraw::texture_page(SurfaceMode::FacadeBlend, 1, 1, Arc::from([73; 4]));
    draw.vertices = vec![[1., 2., 3., 1., 1., 1., 0., 0.]; 3];
    draw.specular = Some(vec![[0.; 3]; 3]);
    draw.secondary = Some(OwnedSecondary {
        uv: vec![[0.; 2]; 3],
        diffuse_alpha: 123,
        width: 1,
        height: 1,
        rgba: Arc::from([89; 4]),
        mipmaps: false,
    });
    scene.draws.push(draw);
    let state = scene.animation.as_mut().unwrap();
    state.facades = vec![(0, vec![([1., 2., 3.], [0.; 2]); 3])];
    state.facade_material = FacadeMaterial::select(0, true, true);
    state.facade_images = Some([31, 97].map(|value| FacadeImage {
        width: 1,
        height: 1,
        rgba: Arc::from([value; 4]),
    }));
    assert!(scene.apply_water_options(false, 2).unwrap().contains(&0));
    assert_eq!(scene.draws[0].mode, SurfaceMode::FacadeOpaque);
    for phase in [8, 21] {
        scene.advance_daylight(phase, 197, camera()).unwrap();
        assert_eq!(scene.draws[0].mode, SurfaceMode::FacadeOpaque);
        scene.reframe(camera()).unwrap();
    }
    let mut replacement = scene.clone();
    replacement.draws[0].mode = SurfaceMode::FacadeBlend;
    replacement.animation.as_mut().unwrap().effects_enabled = true;
    replacement.retain_environment(&scene).unwrap();
    assert_eq!(replacement.draws[0].mode, SurfaceMode::FacadeOpaque);
    assert!(scene.apply_water_options(true, 2).unwrap().contains(&0));
    assert_eq!(scene.draws[0].mode, SurfaceMode::FacadeBlend);
}
