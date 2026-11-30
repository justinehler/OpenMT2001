use super::*;

fn assets() -> Assets {
    let samples = vec![0.5; 65_536];
    Assets {
        weapon: samples.clone(),
        spell: samples.clone(),
        auction_murmur: samples.clone(),
        positive_pluck: samples.clone(),
        negative_boing: samples.clone(),
        firework_launch1: samples.clone(),
        firework_launch2: samples.clone(),
        firework_echo_crackle: samples.clone(),
        firework_echo_single: samples.clone(),
        firework_whistle: samples.clone(),
        auction_voices: vec![[samples.clone(), samples.clone(), samples.clone()]; 10],
        auction_voice_names: synthetic_voice_names(),
        auction_applause: samples.clone(),
        buy: samples.clone(),
        sell: samples.clone(),
        ui_light_click: samples,
        script_directory: PathBuf::new(),
    }
}

#[test]
fn auction_entry_clears_effects_and_city_owners_before_murmur_but_retains_music() {
    let (mut transport, audio, mut city_output) = crate::transport_audio::test_owner();
    audio.set_effects(100);
    transport.apply(crate::transport_audio::Operation::City(Box::new(
        crate::transport_audio::test_city_inputs(101),
    )));
    transport.service_frame([0., 40., -300.]);
    assert!(transport.city.is_some());
    assert!(transport.coast.is_some());
    let coast = transport.coast.as_ref().unwrap().clone();
    assert!(city_output.by_ref().take(4096).any(|sample| sample > 0.));

    let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
    mixer.add(rodio::source::Zero::new(1, 22_050));
    let mut player = Player::new(assets());
    player.assets.auction_murmur = vec![0.125; 64];
    player.bind_audio(audio.clone());
    player.bus.connect_test_output(&mixer, 1, 22_050);
    let music_owner = crate::audio_bus::focus::MusicOwner::new();
    let music = audio
        .music_sink(&mixer, music_owner.token().unwrap())
        .unwrap();
    music
        .append(rodio::buffer::SamplesBuffer::new(1, 22_050, vec![0.03125; 64]).repeat_infinite())
        .unwrap();
    let music_gain = music.volume();
    let cached = audio
        .effect(
            &mixer,
            VoiceRequest {
                name: "prior-cached.wav",
                streamed: false,
                looping: true,
                unique: false,
            },
            &[0.5; 64],
            1.,
        )
        .unwrap();
    let streamed = audio
        .effect(
            &mixer,
            VoiceRequest {
                name: "prior-stream.wav",
                streamed: true,
                looping: true,
                unique: false,
            },
            &[0.5; 64],
            1.,
        )
        .unwrap();
    player.apply(Operation::UiLightClick).unwrap();

    let handle = player.enter_auction(&mut transport).unwrap();
    assert_ne!(handle, 0);
    assert!(cached.empty() && streamed.empty() && coast.empty());
    assert!(transport.city.is_none() && transport.coast.is_none());
    assert!(transport.construction.iter().all(Option::is_none));
    assert!(transport.block_sinks.iter().all(Option::is_none));
    assert!(player.ui_click_cues.is_empty());
    assert!(!player.ambient.as_ref().unwrap().1.empty());
    assert!(!music.empty() && !music.is_paused());
    assert_eq!(music.volume(), music_gain);
    assert_eq!(audio.music_level(), 75);
    let pcm: Vec<_> = output.by_ref().take(4096).collect();
    assert!(
        pcm[2048..]
            .iter()
            .all(|sample| *sample == 0.125 + 0.03125 * music_gain)
    );

    // A restored activation uses the same entry and can replace stale state.
    let old_murmur = player.ambient.as_ref().unwrap().1.clone();
    let restored = player.enter_auction(&mut transport).unwrap();
    assert_ne!(restored, handle);
    assert!(old_murmur.empty());
    assert!(!player.ambient.as_ref().unwrap().1.empty());
    // Closure still prepares before releasing the controller's retained handle.
    player.apply(Operation::Reset).unwrap();
    player
        .apply(Operation::AuctionAmbientRelease(restored))
        .unwrap();
    assert!(player.ambient.is_none());
    let pcm: Vec<_> = output.by_ref().take(4096).collect();
    assert!(
        pcm[2048..]
            .iter()
            .all(|sample| *sample == 0.03125 * music_gain)
    );
}
