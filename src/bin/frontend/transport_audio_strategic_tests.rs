use super::*;

fn seed_construction(player: &mut Player) -> [[Option<ConstructionSource>; 2]; 4] {
    let source = Some(ConstructionSource {
        distance: 40.,
        position: [0., 0., 40.],
    });
    // Fallback visits only its first admitted source. Seed the second cell
    // first so both playback paths exercise every retained handle.
    player.apply(Operation::Construction([[None, source]; 4]));
    let groups = [[source; 2]; 4];
    player.apply(Operation::Construction(groups));
    assert!(player.construction.iter().all(Option::is_some));
    groups
}

fn assert_strategic_retention(
    player: &mut Player,
    output: &mut rodio::mixer::MixerSource,
    mode: u32,
) {
    let groups = seed_construction(player);
    let voices = player.construction.clone().map(Option::unwrap);
    output.by_ref().take(4096).for_each(drop);
    let positions = voices.each_ref().map(|voice| voice.get_pos());
    let gains = voices.each_ref().map(|voice| voice.volume());
    let spatial_gains = voices.each_ref().map(|voice| voice.spatial_gains());
    let mut city = test_city_inputs(100);
    city.reciprocal_sum = 0.;
    city.categories = [[0; 0x17c]; 52];
    // No live source remains: a suppressed frame must leave the hammer
    // untouched rather than present even an empty hammer list.
    city.construction = [[None; 2]; 4];
    player.apply(Operation::City(Box::new(city)));
    player.set_interface_mode(mode);
    for _ in 0..3 {
        player.service_frame([0.; 3]);
        output.by_ref().take(4096).for_each(drop);
        assert!(player.construction[..6].iter().all(Option::is_none));
        assert!(voices[..6].iter().all(|voice| voice.empty()));
        for index in 6..8 {
            let voice = player.construction[index].as_ref().unwrap();
            assert!(std::ptr::eq(&**voice, &*voices[index]));
            assert!(!voice.empty());
            assert_eq!(voice.volume(), gains[index]);
            assert_eq!(voice.spatial_gains(), spatial_gains[index]);
            assert!(voice.get_pos() > positions[index]);
        }
    }
    // Return through the frame consumer: all groups resume presentation,
    // reusing both hammer voices instead of restarting or duplicating them.
    player.city.as_mut().unwrap().construction = groups;
    player.set_interface_mode(0);
    for _ in 0..3 {
        player.service_frame([0.; 3]);
        output.by_ref().take(4096).for_each(drop);
        for pair in player.construction[..6].as_chunks::<2>().0 {
            assert!(pair[0].is_some());
            assert_eq!(pair[1].is_some(), player.assets.spatial_enabled);
        }
        for (index, original) in voices.iter().enumerate().skip(6) {
            let voice = player.construction[index].as_ref().unwrap();
            assert!(std::ptr::eq(&**voice, &**original));
            assert!(!voice.empty());
            assert!(voice.get_pos() > positions[index]);
        }
    }
}

#[test]
fn strategic_frames_retain_hammer_pair_and_resume_without_restarting() {
    for spatial in [false, true] {
        for mode in [1, 3] {
            let (mut player, _, mut output) = test_owner();
            player.assets.spatial_enabled = spatial;
            assert_strategic_retention(&mut player, &mut output, mode);
        }
    }
}

#[test]
fn strategic_hammer_output_does_not_double_on_return() {
    for spatial in [false, true] {
        for mode in [1, 3] {
            let (mut player, _, mut output) = test_owner();
            player.assets.spatial_enabled = spatial;
            // Isolate the hammer PCM from the retained minimum-level road
            // bed and any block ambience presented in normal view.
            player.assets.road_ambient.fill(0.);
            player.assets.block_factory.fill(0.);
            player.assets.block_school.fill(0.);
            player.assets.block_park_one.fill(0.);
            player.assets.block_park_two.fill(0.);
            player.assets.block_owl.fill(0.);
            let mut city = test_city_inputs(100);
            city.reciprocal_sum = 0.;
            city.categories = [[0; 0x17c]; 52];
            city.construction = [[None; 2]; 4];
            city.construction[3][0] = Some(ConstructionSource {
                distance: 40.,
                position: [0., 0., 40.],
            });
            player.apply(Operation::City(Box::new(city)));
            player.service_frame([0.; 3]);
            let expected = player.construction[6].as_ref().unwrap().volume() * 0.5;
            for mode in [0, mode, mode, 0, 0] {
                player.set_interface_mode(mode);
                player.service_frame([0.; 3]);
                let samples: Vec<_> = output.by_ref().take(4096).collect();
                assert_eq!(samples.len(), 4096);
                assert!(
                    samples[2048..]
                        .iter()
                        .all(|sample| (*sample - expected).abs() < 1e-6),
                    "spatial={spatial}, mode={mode}: expected {expected}, got {:?}",
                    &samples[2048..2052]
                );
            }
        }
    }
}

#[test]
fn full_preparation_and_suppressed_routes_still_clear_all_construction_pairs() {
    for spatial in [false, true] {
        for mode in [1, 3] {
            for operation in [
                Operation::Reset,
                Operation::Route(RouteSound {
                    id: 8,
                    distance: 0.,
                    arguments: [0; 2],
                }),
            ] {
                let (mut player, _, mut output) = test_owner();
                player.assets.spatial_enabled = spatial;
                seed_construction(&mut player);
                let voices = player.construction.clone().map(Option::unwrap);
                player.set_interface_mode(mode);
                player.apply(operation);
                output.by_ref().take(4096).for_each(drop);
                assert!(player.construction.iter().all(Option::is_none));
                assert!(voices.iter().all(|voice| voice.empty()));
            }
        }
    }
}

#[test]
#[ignore = "requires original executable and installer sound assets"]
fn original_assets_strategic_frames_retain_hammer_pair() {
    let executable = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&executable).unwrap();
    let assets = Assets::load(&image, &openmt2001::fixtures::path("INSTALLER")).unwrap();
    for spatial in [false, true] {
        for mode in [1, 3] {
            let (mut player, _, mut output) = test_owner();
            player.assets = assets.clone();
            player.assets.spatial_enabled = spatial;
            assert_strategic_retention(&mut player, &mut output, mode);
        }
    }
}
