use super::*;
use crate::audio_bus::{effects::Request as VoiceRequest, focus::SharedAudio};
use openmt2001::gameplay_values::audio::{
    CACHED_SAMPLE_PRELOAD_ORDINALS, CACHED_SAMPLE_RESOURCE_LIMIT,
};

fn fill_remaining(audio: &SharedAudio, occupied: usize) {
    let (mixer, _output) = rodio::mixer::mixer(1, 22_050);
    let pcm = vec![0.375; 4096];
    for index in occupied..CACHED_SAMPLE_RESOURCE_LIMIT {
        let name = format!("authored-new-sample-{index}.wav");
        assert!(
            audio
                .effect(
                    &mixer,
                    VoiceRequest {
                        name: &name,
                        streamed: false,
                        looping: false,
                        unique: false
                    },
                    &pcm,
                    0.7
                )
                .is_some()
        );
    }
    assert!(
        audio
            .effect(
                &mixer,
                VoiceRequest {
                    name: "authored-overflow.wav",
                    streamed: false,
                    looping: false,
                    unique: false
                },
                &pcm,
                0.7
            )
            .is_none()
    );
}
#[test]
fn city_activation_preloads_resources_without_voices_and_reset_releases_groups() {
    let (mut player, audio, _output) = test_owner();
    player.assets.preload_names = (0..CACHED_SAMPLE_PRELOAD_ORDINALS.len())
        .map(|index| format!("authored-preload-{index}.wav"))
        .collect();
    player.activate_city();
    // Reacquiring the same resource while a group remains free adds no entry.
    player.activate_city();
    let (mixer, _voice_output) = rodio::mixer::mixer(1, 22_050);
    let pcm = vec![0.375; 4096];
    assert!(
        audio
            .effect(
                &mixer,
                VoiceRequest {
                    name: "authored-preload-0.wav",
                    streamed: false,
                    looping: false,
                    unique: true
                },
                &pcm,
                0.7
            )
            .is_some(),
        "preload must not start a voice"
    );
    fill_remaining(&audio, player.assets.preload_names.len());
    player.apply(Operation::Reset);
    assert!(
        audio
            .effect(
                &mixer,
                VoiceRequest {
                    name: "authored-after-reset.wav",
                    streamed: false,
                    looping: false,
                    unique: true
                },
                &pcm,
                0.7
            )
            .is_some()
    );
}
#[test]
#[ignore = "requires supplied executables and installed PCM; CPU resource admission only"]
fn original_preload_bindings_and_city_activation_reserve_successful_resources() {
    for key in ["EXE", "EXE_13", "EXE_12", "EXE_10"] {
        let bytes = std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let names = image
            .game_data()
            .unwrap()
            .get(openmt2001::game_data::front_end::PRELOAD_EFFECT_NAMES)
            .unwrap();
        assert_eq!(names.0.len(), CACHED_SAMPLE_PRELOAD_ORDINALS.len(), "{key}");
        assert_eq!(
            names
                .0
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            names.0.len()
        );
    }
    let bytes = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let installer = openmt2001::fixtures::path("INSTALLER");
    let directory = installer.content_join("Standard/sound/high");
    let bindings = image
        .game_data()
        .unwrap()
        .get(openmt2001::game_data::front_end::PRELOAD_EFFECT_NAMES)
        .unwrap();
    // This supplied installer omits an optional aircraft sample. Native
    // preload attempts do not reserve a resource when its file is missing.
    let available = bindings
        .0
        .iter()
        .filter(|name| original_case_path(&directory.content_join(name.replace('\\', "/"))).is_ok())
        .count();
    assert!(available > 0);
    let assets = Assets::load(&image, &installer).unwrap();
    assert_eq!(assets.preload_names.len(), available);
    let audio = SharedAudio::new(67, 83);
    let mut player = Player::new(assets);
    player.bind_audio(audio.clone());
    player.activate_city();
    fill_remaining(&audio, available);
}
