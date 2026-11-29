use super::*;

fn route(player: &mut Player, id: u32, distance: f32) {
    player.apply(Operation::Route(RouteSound {
        id,
        distance,
        arguments: [1f32.to_bits(), 0],
    }));
}

fn crane(player: &mut Player, call: EnvironmentCall, distance: f32) {
    player.apply(Operation::Environment {
        call,
        distance,
        position: [distance, 0., 0.],
    });
}

fn window(output: &mut rodio::mixer::MixerSource, expected: f32) {
    let samples: Vec<_> = output.by_ref().take(4096).collect();
    assert_eq!(samples.len(), 4096);
    assert!(
        samples[2048..]
            .iter()
            .all(|sample| (*sample - expected).abs() < 1e-6)
    );
}

fn identity(handle: &Handle) -> *const rodio::Sink {
    &**handle
}

#[test]
fn later_aircraft_creates_silent_then_updates_and_far_call_releases_both() {
    let (mut player, audio, mut output) = test_owner();
    audio.set_effects(100);
    route(&mut player, 3, 100.);
    let later = player.later_aircraft.as_ref().unwrap().clone();
    window(&mut output, 0.);
    route(&mut player, 3, 100.);
    // Independent source level 47, command -1912 at p100, half-scale PCM.
    window(&mut output, 0.05533119);
    assert_eq!(
        identity(player.later_aircraft.as_ref().unwrap()),
        identity(&later)
    );
    route(&mut player, 0, 100.);
    let early = player.near_aircraft.as_ref().unwrap().clone();
    assert_ne!(identity(&early), identity(&later));
    route(&mut player, 3, 501.);
    assert!(player.later_aircraft.is_none());
    assert!(player.near_aircraft.is_none());
    assert!(early.empty() && later.empty());
    window(&mut output, 0.);
    // Explicit release permits an immediate unique request before a mixer poll.
    route(&mut player, 3, 100.);
    assert!(player.later_aircraft.is_some());
    player.apply(Operation::Reset);
    assert!(player.later_aircraft.is_none());
}

#[test]
fn aircraft_keeps_signed_level_at_500_and_releases_only_above() {
    for id in [0, 3] {
        let (mut player, audio, mut output) = test_owner();
        audio.set_effects(100);
        route(&mut player, id, 100.);
        let voice = if id == 0 {
            &player.near_aircraft
        } else {
            &player.later_aircraft
        }
        .as_ref()
        .unwrap()
        .clone();
        route(&mut player, id, 500.);
        assert!(!voice.empty());
        // Signed source -2 maps to command -4432, with no source-level clamp.
        assert!((voice.volume() - 0.006_081_35).abs() < 1e-8);
        window(&mut output, 0.003040675);
        route(&mut player, id, 500.01);
        assert!(voice.empty());
        assert!(player.near_aircraft.is_none() && player.later_aircraft.is_none());
        window(&mut output, 0.);
    }
}

#[test]
fn aircraft_dispatch_cues_also_clear_both_loops_when_far() {
    for id in [1, 4, 5] {
        let (mut player, _, _) = test_owner();
        route(&mut player, 0, 100.);
        route(&mut player, 3, 100.);
        route(&mut player, id, 500.);
        assert!(player.near_aircraft.is_some() && player.later_aircraft.is_some());
        route(&mut player, id, 501.);
        assert!(player.near_aircraft.is_none() && player.later_aircraft.is_none());
    }
}

#[test]
fn suppressed_route_releases_transport_and_mutes_retained_toot_before_dispatch() {
    // Even an otherwise ignored route ID must run the suppression branch.
    for mode in [1, 3] {
        for rejected_id in [0, 3, 7, 8, 99] {
            let (mut player, _, mut output) = test_owner();
            player.apply(Operation::RoadProximity {
                reciprocal_sum: 0.1,
                nearest: [[10f32.to_bits(), 0, 1f32.to_bits()]; 3],
            });
            player.apply(Operation::ResidentCrowd(40.));
            player.apply(Operation::Coast { camera_z: -300. });
            route(&mut player, 0, 100.);
            route(&mut player, 3, 100.);
            route(&mut player, 7, 100.);
            route(&mut player, 8, 100.);
            let voices: Vec<_> = player
                .road_motors
                .iter()
                .chain([
                    &player.near_aircraft,
                    &player.later_aircraft,
                    &player.train_motion,
                    &player.resident_crowd,
                    &player.coast,
                ])
                .map(|handle| handle.as_ref().unwrap().clone())
                .collect();
            let road = player.road_ambient.as_ref().unwrap().clone();
            let toot = player.train_toot.as_ref().unwrap().clone();
            let samples: Vec<_> = output.by_ref().take(4096).collect();
            assert!(samples.iter().any(|sample| *sample > 0.));
            let position = toot.get_pos();
            player.set_interface_mode(mode);
            route(&mut player, rejected_id, 100.);
            assert!(voices.iter().all(Handle::empty));
            assert!(player.road_motors.iter().all(Option::is_none));
            assert!(player.near_aircraft.is_none() && player.later_aircraft.is_none());
            assert!(player.train_motion.is_none());
            assert!(player.coast.is_none() && player.resident_crowd.is_none());
            assert_eq!(player.road_ambient.is_some(), mode == 3);
            assert_eq!(road.empty(), mode == 1);
            assert_eq!(
                identity(player.train_toot.as_ref().unwrap()),
                identity(&toot)
            );
            assert_eq!(toot.volume(), 0.);
            if mode == 3 {
                road.set_volume(0.);
            }
            window(&mut output, 0.);
            assert!(toot.get_pos() > position);
            player.set_interface_mode(0);
            route(&mut player, 12, 100.);
            assert_eq!(
                identity(player.train_toot.as_ref().unwrap()),
                identity(&toot)
            );
            assert!(toot.volume() > 0.);
        }
    }
}

#[test]
fn fallback_crane_far_refresh_mutes_every_voice_without_restarting_cursors() {
    let (mut player, audio, mut output) = test_owner();
    audio.set_effects(100);
    for id in [27, 28, 29, 31] {
        crane(&mut player, EnvironmentCall::Cue(id), 100.);
    }
    crane(&mut player, EnvironmentCall::Refresh, 100.);
    let voices = [
        &player.crane_start,
        &player.crane_end,
        &player.crane_lift,
        &player.crane_loop,
    ]
    .map(|voice| voice.as_ref().unwrap().clone());
    let samples: Vec<_> = output.by_ref().take(4096).collect();
    assert!(samples.iter().any(|sample| *sample > 0.));
    let positions = voices.each_ref().map(|voice| voice.get_pos());
    crane(&mut player, EnvironmentCall::Refresh, 400.);
    for voice in &voices {
        assert_eq!(voice.volume(), 0.);
        assert!(!voice.empty());
    }
    window(&mut output, 0.);
    crane(&mut player, EnvironmentCall::Refresh, 100.);
    for (index, current) in [
        &player.crane_start,
        &player.crane_end,
        &player.crane_lift,
        &player.crane_loop,
    ]
    .into_iter()
    .enumerate()
    {
        let current = current.as_ref().unwrap();
        assert_eq!(identity(current), identity(&voices[index]));
        assert!(current.get_pos() > positions[index]);
        assert!((current.volume() - 0.26393682).abs() < 1e-7);
    }
}

#[test]
fn crane_cue_at_300_is_admitted_and_far_cues_release_all_except_end() {
    for spatial in [false, true] {
        for far_id in [27, 28, 29, 30, 31, 32] {
            let (mut player, _, _) = test_owner();
            player.assets.spatial_enabled = spatial;
            for id in [27, 28, 29, 31] {
                crane(&mut player, EnvironmentCall::Cue(id), 300.);
            }
            let voices = [&player.crane_start, &player.crane_lift, &player.crane_loop]
                .map(|voice| voice.as_ref().unwrap().clone());
            let end = player.crane_end.as_ref().unwrap().clone();
            crane(&mut player, EnvironmentCall::Cue(far_id), 400.);
            assert!(
                player.crane_start.is_none()
                    && player.crane_lift.is_none()
                    && player.crane_loop.is_none()
            );
            assert!(voices.iter().all(Handle::empty));
            assert_eq!(identity(player.crane_end.as_ref().unwrap()), identity(&end));
            assert!(!end.empty());
        }
    }
}

#[test]
fn missing_later_aircraft_asset_does_not_block_other_routes_or_far_cleanup() {
    let (mut player, _, _) = test_owner();
    player.assets.later_aircraft = None;
    route(&mut player, 3, 100.);
    assert!(player.later_aircraft.is_none());
    route(&mut player, 0, 100.);
    let early = player.near_aircraft.as_ref().unwrap().clone();
    route(&mut player, 7, 100.);
    assert!(player.train_motion.is_some());
    route(&mut player, 3, 501.);
    assert!(early.empty());
    assert!(player.near_aircraft.is_none());
    assert!(player.train_motion.is_some());
}
