use super::*;

fn synthetic_suncolors() -> crate::lighting::SunColors {
    let mut bytes = vec![0; 18 + 384 * 177 * 4];
    bytes[2] = 2;
    bytes[12..14].copy_from_slice(&384u16.to_le_bytes());
    bytes[14..16].copy_from_slice(&177u16.to_le_bytes());
    bytes[16..18].copy_from_slice(&[32, 8]);
    let daylight = 18 + (177 - 97) * 384 * 4;
    bytes[daylight + 96 * 4] = 64;
    bytes[daylight + 288 * 4] = 192;
    for row in [145, 161] {
        let at = 18 + (177 - row) * 384 * 4;
        for i in 0..384 {
            bytes[at + i * 4] = (32 + i / 3) as u8;
        }
    }
    crate::lighting::SunColors::parse(&bytes).unwrap()
}

fn scene() -> Scene {
    Scene {
        world_size: [1280., 960.],
        draws: Vec::new(),
        camera: [0.; 16],
        fog: None,
        building_count: 0,
        city_structures: Vec::new(),
        category_model_heights: BTreeMap::new(),
        inspection_buildings: Vec::new(),
        inspection_objects: Vec::new(),
        saved_category_owners: None,
        saved_business_catalog: None,
        saved_commodity_rows: None,
        saved_players: Vec::new(),
        vertex_count: 0,
        diagnostics: Vec::new(),
        animation: Some(Animation {
            draw_distance_scale: 1.,
            original_fog: None,
            width: 1280,
            height: 960,
            facades: Vec::new(),
            facade_material: None,
            facade_images: None,
            lighting: Vec::new(),
            water_meshes: Vec::new(),
            water: crate::water::WaterPhase {
                previous_tick: 0,
                phase: 0.,
            },
            multitexture: Phases::fresh(),
            camera: [0.; 3],
            environment_tick: 0,
            sky: None,
            suncolors: Some(Arc::new(synthetic_suncolors())),
            daylight_time: None,
            clouds: None,
        }),
        runtime_patches: None,
        ground_colors: [0; 2],
        street_furniture: Vec::new(),
        street_furniture_era: 0,
        street_furniture_detail: 2,
        halos: None,
        station_details: Vec::new(),
        road_pages: Vec::new(),
        road_era: None,
    }
}

fn camera() -> crate::flyby::CameraSample {
    crate::flyby::CameraSample {
        eye: [0., 10., 0.],
        target: [0., 10., -1.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    }
}

#[test]
fn draw_distance_scale_preserves_projection_and_fog_bits() {
    let sample = camera();
    let mut city = scene();
    city.advance_daylight(6, 197, sample).unwrap();
    city.reframe(sample).unwrap();
    let original_camera = city.camera;
    let original_fog = city.fog.unwrap();
    city.set_draw_distance_scale(1.).unwrap();
    city.reframe(sample).unwrap();
    assert_eq!(
        city.camera.map(f32::to_bits),
        original_camera.map(f32::to_bits)
    );
    let fog = city.fog.unwrap();
    assert_eq!(
        [fog.start, fog.end].map(f32::to_bits),
        [original_fog.start, original_fog.end].map(f32::to_bits)
    );
    assert_eq!(fog.color, original_fog.color);
    for scale in [2., 2., 1.5, 1.] {
        city.set_draw_distance_scale(scale).unwrap();
        city.reframe(sample).unwrap();
        let fog = city.fog.unwrap();
        assert_eq!(
            [fog.start, fog.end].map(f32::to_bits),
            [original_fog.start * scale, original_fog.end * scale].map(f32::to_bits)
        );
        let [near, far] = crate::camera::city_clip(sample.eye[1]).unwrap();
        let projection = crate::camera::projection(
            sample.vertical_fov,
            near,
            far * scale,
            1280,
            960,
            [0., 1., 0., 1.],
        )
        .unwrap();
        let view = crate::camera::view_with_up(sample.eye, sample.target, sample.up);
        let expected =
            (Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&view)).to_cols_array();
        assert_eq!(city.camera.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

#[test]
fn draw_distance_scale_keeps_daylight_fog_proportional() {
    let mut city = scene();
    city.set_draw_distance_scale(2.).unwrap();
    for (phase, counter) in [(0, 0), (6, 197), (12, 400), (23, 1)] {
        city.advance_daylight(phase, counter, camera()).unwrap();
        let original = synthetic_suncolors().sample(phase, counter).unwrap().fog;
        let expected = original.distances().map(|v| (v * 2.).to_bits());
        let fog = city.fog.unwrap();
        assert_eq!([fog.start, fog.end].map(f32::to_bits), expected);
        assert_eq!(fog.color, original.color);
        city.set_draw_distance_scale(1.).unwrap();
        let fog = city.fog.unwrap();
        assert_eq!(
            [fog.start, fog.end].map(f32::to_bits),
            original.distances().map(f32::to_bits)
        );
        city.set_draw_distance_scale(2.).unwrap();
    }
}
