#[test]
fn construction_frames_keep_cached_admission_and_fallback_level() {
    for spatial in [false, true] {
        for cached_distance in [200., 260.] {
            let (mut player, _, _) = owner();
            player.assets.spatial_enabled = spatial;
            let mut city = city_inputs(101);
            city.source_camera = [0., 40., 0.];
            city.construction = [[None; 2]; 4];
            insert_construction_source(
                &mut city.construction,
                2,
                [cached_distance, 40., 0.],
                city.source_camera,
            )
            .unwrap();
            player.apply(Operation::City(Box::new(city.clone())));
            // First draw already uses a different camera than the producer.
            // Cross the 250 boundary in both directions without a new tick.
            for camera_x in [20., -60., 0.] {
                let camera = [camera_x, 40., 0.];
                player.set_listener(camera, [camera_x, 40., 1.]);
                player.service_frame(camera);
                if cached_distance > 250. {
                    assert!(player.construction[4].is_none());
                } else {
                    let voice = player.construction[4].as_ref().unwrap();
                    let level = if spatial {
                        70
                    } else {
                        construction_fallback_level(cached_distance)
                    };
                    assert_eq!(voice.volume(), player.audio.source_gain(level));
                    if spatial && camera_x == -60. {
                        assert_eq!(voice.spatial_gains(), [0.; 2]);
                    }
                }
                assert_eq!(
                    player.city.as_ref().unwrap().construction,
                    city.construction
                );
            }
            // A producer update, rather than camera movement alone, changes admission.
            city.tick += 1;
            city.construction[2][0].as_mut().unwrap().distance =
                if cached_distance > 250. { 200. } else { 260. };
            player.apply(Operation::City(Box::new(city)));
            player.service_frame([0., 40., 0.]);
            if cached_distance > 250. {
                assert!(player.construction[4].is_some());
            } else {
                assert_eq!(player.construction[4].as_ref().unwrap().volume(), 0.);
            }
        }
    }
}

#[test]
fn construction_two_to_one_keeps_second_spatial_cell_until_zero_count() {
    let (mut player, _) = spatial_owner();
    let mut groups = [[None; 2]; 4];
    for x in [100., 160.] {
        insert_construction_source(&mut groups, 2, [x, 0., 0.], [0.; 3]).unwrap();
    }
    player.apply(Operation::Construction(groups));
    let second = player.construction[5].as_ref().unwrap().clone();
    let second_gains = second.spatial_gains();
    second.set_volume(0.123);
    groups[2][1] = None;
    groups[2][0].as_mut().unwrap().position = [-40., 0., 0.];
    player.apply(Operation::Construction(groups));
    let retained = player.construction[5].as_ref().unwrap();
    assert!(std::ptr::eq::<rodio::Sink>(&**retained, &*second));
    assert_eq!(retained.volume(), 0.123);
    assert_eq!(retained.spatial_gains(), second_gains);
    assert!(!second.empty());
    player.apply(Operation::Construction([[None; 2]; 4]));
    assert!(player.construction.iter().all(Option::is_none));
    assert!(second.empty());
}

#[test]
fn block_frames_use_producer_admission_and_fresh_fallback_volume() {
    for spatial in [false, true] {
        let (mut player, _, _) = owner();
        player.assets.spatial_enabled = spatial;
        let mut city = city_inputs(101);
        city.categories[2][4] = 1;
        city.categories[2][0xe0..0xe4].copy_from_slice(&310f32.to_le_bytes());
        city.categories[2][0xe4..0xe8].copy_from_slice(&0f32.to_le_bytes());
        city.source_camera = [0., 40., 0.];
        city.construction = [[None; 2]; 4];
        player.apply(Operation::City(Box::new(city.clone())));
        player.service_frame([20., 40., 0.]);
        assert_eq!(
            player.block_controller.as_ref().unwrap().sources[2].distance,
            310.
        );
        assert!(
            player.block_sinks[2].is_none(),
            "fresh distance 290 cannot admit"
        );
        city.tick += 1;
        city.source_camera = [20., 40., 0.];
        player.apply(Operation::City(Box::new(city.clone())));
        player.service_frame([20., 40., 0.]);
        let source = player.block_controller.as_ref().unwrap().sources[2];
        assert_eq!(source.distance, 290.);
        let voice = player.block_sinks[2].as_ref().unwrap().clone();
        let near_level = voice.volume();
        player.service_frame([-100., 40., 0.]);
        assert!(std::ptr::eq::<rodio::Sink>(
            &**player.block_sinks[2].as_ref().unwrap(),
            &*voice
        ));
        assert_eq!(player.block_controller.as_ref().unwrap().sources[2], source);
        if spatial {
            assert_eq!(voice.volume(), near_level);
        } else {
            assert_eq!(
                voice.volume(),
                player.audio.source_gain(source.level([-100., 40., 0.]))
            );
            assert!(
                voice.volume() < near_level,
                "fallback gain follows current camera"
            );
        }
        city.tick += 1;
        city.source_camera = [-100., 40., 0.];
        player.apply(Operation::City(Box::new(city)));
        player.service_frame([-100., 40., 0.]);
        assert!(player.block_sinks[2].is_none());
    }
}
