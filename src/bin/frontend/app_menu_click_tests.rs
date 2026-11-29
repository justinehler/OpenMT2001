use super::*;

#[test]
fn queued_menu_clicks_use_unique_admission_and_readmit_after_completion() {
    let audio = crate::audio_bus::focus::SharedAudio::new(75, 100);
    let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
    mixer.add(rodio::source::Zero::new(1, 22_050));
    let samples = vec![0.25; 281];
    // App drains output-startup cues together, before the mixer advances.
    let first = menu_light_click(&audio, &mixer, &samples).unwrap();
    for _ in 0..8 {
        assert!(menu_light_click(&audio, &mixer, &samples).is_none());
    }
    let pcm: Vec<_> = output.by_ref().take(4096).collect();
    assert!(pcm.iter().any(|sample| *sample == 0.25));
    assert!(pcm.iter().all(|sample| *sample <= 0.25));
    assert!(first.empty());
    let second = menu_light_click(&audio, &mixer, &samples).unwrap();
    second.stop();
    assert!(menu_light_click(&audio, &mixer, &samples).is_some());
}

#[test]
fn menu_click_shares_city_sample_identity_and_current_preference() {
    let audio = crate::audio_bus::focus::SharedAudio::new(75, 25);
    let (mixer, _output) = rodio::mixer::mixer(1, 22_050);
    let samples = vec![0.5; 1024];
    let menu = menu_light_click(&audio, &mixer, &samples).unwrap();
    assert!(menu.volume() > 0.01 && menu.volume() < 0.1);
    assert!(
        audio
            .effect(
                &mixer,
                crate::audio_bus::effects::Request {
                    name: "spot_any_ui_lightclick.wav",
                    streamed: false,
                    looping: false,
                    unique: true,
                },
                &samples,
                1.,
            )
            .is_none()
    );
    menu.stop();
    audio.set_effects(0);
    assert_eq!(
        menu_light_click(&audio, &mixer, &samples).unwrap().volume(),
        0.
    );
}
