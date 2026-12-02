//! CPU-only retirement/reattachment. No device, window or decoder is opened.
use super::*;
use crate::audio_bus::effects::Request;
use rodio::Source;

fn loop_request(name: &str, streamed: bool) -> Request<'_> {
    Request {
        name,
        streamed,
        looping: true,
        unique: true,
    }
}
fn road(player: &mut crate::transport_audio::Player) {
    player.apply(crate::transport_audio::Operation::RoadProximity {
        reciprocal_sum: 0.1,
        nearest: [[101f32.to_bits(), 0, 0]; 3],
    });
}
fn audible(output: &mut rodio::mixer::MixerSource) -> bool {
    output
        .by_ref()
        .take(8192)
        .skip(4096)
        .any(|sample| sample != 0.)
}

#[test]
#[ignore = "requires original city/scripts/audio assets; CPU-only two-city retirement"]
fn options_quit_no_preserves_city_yes_releases_voices_before_next_city() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CITY_AUDIO_RETIREMENT");
            let root = scratch.0.clone();
            let inputs = camera_producer_live_tests::inputs(root.clone());
            let (_, mut session) = inputs
                .fresh_preview(
                    camera_producer_live_tests::setup(&inputs),
                    fresh_city_camera().0,
                    &mut SnapshotCache::default(),
                )
                .unwrap();
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            let board = inputs.styled_board(&image).unwrap();
            let file = openmt2001::build_file::BuildFile::parse(&inputs.build_file).unwrap();
            let assets = crate::fresh_city::CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let mut host = crate::live_host::Host::new([0.; 3]);
            host.begin_presentation(&session).unwrap();
            let (mut view, process) = process_review_tests::audio_view(root.clone());
            let audio = process.borrow().audio.clone();
            let (mut player, _, mut output) = crate::transport_audio::test_owner();
            // Same bind as receive_loading: process allocator, per-city output.
            player.bind_audio(audio.clone());
            view.transport_audio_player = player;
            road(&mut view.transport_audio_player);
            assert!(audible(&mut output));
            let (mixer, mut music_output) = rodio::mixer::mixer(1, 22_050);
            mixer.add(rodio::source::Zero::new(1, 22_050));
            let music_owner = crate::audio_bus::focus::MusicOwner::new();
            let music = audio
                .music_sink(&mixer, music_owner.token().unwrap())
                .unwrap();
            music
                .append(
                    rodio::buffer::SamplesBuffer::new(1, 22_050, vec![0.125; 64]).repeat_infinite(),
                )
                .unwrap();
            let streamed = audio
                .effect(
                    &mixer,
                    loop_request("city-stream.wav", true),
                    &[0.5; 64],
                    1.,
                )
                .unwrap();
            let options = crate::game_options::Assets::test_menu();
            host.options(&mut session.world.pause, &mut session.hooks.timers, true)
                .unwrap();
            view.game_options.open(true);
            let mut inspection = Some(view);
            for button in [1, 0] {
                let view = inspection.as_mut().unwrap();
                assert_eq!(
                    view.game_options.mouse(&options, Some([65., 5.]), true),
                    None
                );
                assert_eq!(
                    view.game_options.mouse(&options, Some([65., 5.]), false),
                    Some(crate::game_options::Button::Quit)
                );
                view.game_options.quit_prompt.dialog_button(button);
                let reply = view
                    .game_options
                    .quit_prompt
                    .take_dialog_replies()
                    .remove(0);
                assert_eq!(
                    reply.callback,
                    openmt2001::human_dialog::quit::CITY_CALLBACK
                );
                host.human_dialog_reply(&mut session, &assets, reply)
                    .unwrap();
                view.game_options.quit_prompt.finish_dismiss(vec![]);
                let status = host.status(&session);
                if matches!(
                    status.result_review,
                    Some(crate::live_host::ResultReview::Menu(_))
                ) {
                    // draw_result's Menu route reaches this same final retirement
                    // step after cancelling camera/refresh work in retire_inspection.
                    drop(take_retired_inspection(&mut inspection));
                }
                if button == 1 {
                    assert!(inspection.is_some());
                    assert!(!streamed.empty());
                    assert!(audible(&mut output));
                } else {
                    assert!(inspection.is_none());
                }
            }
            assert!(!music.empty() && !music.is_paused());
            assert!(audible(&mut music_output));
            // Repeated attachment uses exactly the same process allocator, while
            // each city has a fresh output bus. Both traffic and other loops admit.
            for _ in 0..1 {
                let (mut next, _, mut next_output) = crate::transport_audio::test_owner();
                next.bind_audio(audio.clone());
                road(&mut next);
                assert!(
                    audible(&mut next_output),
                    "next city's traffic was suppressed"
                );
                assert!(streamed.empty(), "retired city retained its streamed voice");
                let voice = audio
                    .effect(
                        &mixer,
                        loop_request("city-stream.wav", true),
                        &[0.5; 64],
                        1.,
                    )
                    .unwrap();
                let (mut view, _) = process_review_tests::audio_view(root.clone());
                view.transport_audio_player = next;
                let mut inspection = Some(view);
                drop(take_retired_inspection(&mut inspection));
                assert!(voice.empty());
            }
            drop(session);
            fs::remove_dir_all(root).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn repeated_city_audio_retirement_releases_cached_and_streamed_loops_keeps_music() {
    let audio = crate::audio_bus::focus::SharedAudio::new(75, 100);
    let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
    mixer.add(rodio::source::Zero::new(1, 22_050));
    let owner = crate::audio_bus::focus::MusicOwner::new();
    let music = audio.music_sink(&mixer, owner.token().unwrap()).unwrap();
    music
        .append(rodio::buffer::SamplesBuffer::new(1, 22_050, vec![0.125; 64]).repeat_infinite())
        .unwrap();
    let gain = music.volume();
    for _ in 0..4 {
        let (mut player, _, mut city_output) = crate::transport_audio::test_owner();
        player.bind_audio(audio.clone());
        road(&mut player);
        assert!(audible(&mut city_output), "new city's traffic must admit");
        let cached = audio
            .effect(
                &mixer,
                loop_request("city-cached.wav", false),
                &[0.5; 64],
                1.,
            )
            .unwrap();
        let streamed = audio
            .effect(
                &mixer,
                loop_request("city-stream.wav", true),
                &[0.5; 64],
                1.,
            )
            .unwrap();
        // Drop the device-side output first, as a failed/disconnected backend
        // can do. Retirement must not require another mixer poll to free cells.
        drop(city_output);
        retire_city_audio(&mut player);
        assert!(cached.empty() && streamed.empty());
        assert!(!music.empty() && !music.is_paused());
        assert_eq!(music.volume(), gain);
        assert_eq!(audio.music_level(), 75);
        drop(player);
        let samples: Vec<_> = output.by_ref().take(8192).collect();
        assert!(samples[4096..].iter().all(|sample| *sample == 0.125 * gain));
    }
}
