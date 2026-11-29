use super::super::fireworks::Cue;
use super::*;
use crate::audio_bus::{Bus, focus::SharedAudio};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn assets() -> Assets {
    Assets {
        winner: vec![0.5; 8192],
        loser: vec![0.25; 8192],
    }
}

fn finish_probe(bus: &mut Bus) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while bus.output_pending() {
        assert!(Instant::now() < deadline, "fake opener did not finish");
        std::thread::yield_now();
    }
}

#[test]
fn blocked_result_attachment_returns_promptly_then_plays_queued_cues_in_order() {
    let assets = assets();
    let audio = SharedAudio::new(75, 25);
    let mut bus = Bus::new();
    // The result uses the neutral output, independent of the effects master.
    bus.set_level(0);
    let (mixer, mut output) = rodio::mixer::mixer(2, 44100);
    mixer.add(rodio::source::Zero::new(2, 44100));
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (started_tx, started_rx) = mpsc::channel();
    bus.start_test_output(
        move || {
            started_tx.send(()).unwrap();
            release_rx.recv().ok()?;
            Some((mixer, ()))
        },
        2,
        44100,
    );
    started_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    // These are the attachment and service used by Intro's result draw. No
    // window, event loop, fixture or real audio device is involved.
    let started = Instant::now();
    let mut attachment = Attachment::new(0x541d0c);
    attachment.queue(Cue::Launch2);
    for _ in 0..100 {
        assert!(
            attachment
                .service(&assets, &mut bus, &audio)
                .unwrap()
                .is_empty()
        );
    }
    attachment.queue(Cue::EchoSingle);
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(attachment.pending_music, Some(0x541d0c));
    assert_eq!(attachment.cues, [Cue::Launch2, Cue::EchoSingle]);
    assert!(attachment.music.is_none());

    release_tx.send(()).unwrap();
    finish_probe(&mut bus);
    assert_eq!(
        attachment.service(&assets, &mut bus, &audio).unwrap(),
        [Cue::Launch2, Cue::EchoSingle]
    );
    let music = attachment.music.as_ref().unwrap();
    assert_eq!(
        music.get_pos(),
        Duration::ZERO,
        "overdue song starts at its beginning"
    );
    assert_eq!(music.len(), 1);
    assert_eq!(music.volume(), crate::music_gain::amplitude(75));
    let identity = &**music as *const rodio::Sink;
    let expected = 0.5 * crate::music_gain::amplitude(75);
    let rendered: Vec<_> = output.by_ref().take(8192).collect();
    assert!(
        rendered
            .iter()
            .any(|sample| (*sample - expected).abs() < 1e-6)
    );
    assert!(
        attachment
            .service(&assets, &mut bus, &audio)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        &**attachment.music.as_ref().unwrap() as *const rodio::Sink,
        identity
    );
}

#[test]
fn failed_result_output_is_remembered_across_draws_and_attachments() {
    let assets = assets();
    let audio = SharedAudio::new(75, 25);
    let mut bus = Bus::new();
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    bus.start_test_output(
        move || {
            count.fetch_add(1, Ordering::SeqCst);
            release_rx.recv().ok()?;
            None::<(rodio::mixer::Mixer, ())>
        },
        2,
        44100,
    );
    let mut attachment = Attachment::new(0x541cdc);
    attachment.queue(Cue::Launch1);
    assert!(
        attachment
            .service(&assets, &mut bus, &audio)
            .unwrap()
            .is_empty()
    );
    assert_eq!(attachment.cues, [Cue::Launch1]);
    release_tx.send(()).unwrap();
    finish_probe(&mut bus);
    for address in [0x541cdc, 0x541d0c] {
        attachment = Attachment::new(address);
        for _ in 0..100 {
            attachment.queue(Cue::Launch1);
            assert!(
                attachment
                    .service(&assets, &mut bus, &audio)
                    .unwrap()
                    .is_empty()
            );
            assert!(attachment.pending_music.is_none());
            assert!(attachment.cues.is_empty());
            assert!(attachment.music.is_none());
        }
    }
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}

#[test]
fn expired_result_cues_are_discarded_and_late_output_does_not_restart_song() {
    let assets = assets();
    let audio = SharedAudio::new(75, 25);
    let mut bus = Bus::new();
    let (mixer, _output) = rodio::mixer::mixer(2, 44100);
    let (release_tx, release_rx) = mpsc::channel::<()>();
    bus.start_test_output(
        move || {
            release_rx.recv().ok()?;
            Some((mixer, ()))
        },
        2,
        44100,
    );
    let mut attachment = Attachment::new(0x541d0c);
    attachment.queue(Cue::Launch2);
    assert!(
        attachment
            .service(&assets, &mut bus, &audio)
            .unwrap()
            .is_empty()
    );
    bus.expire_test_output();
    assert!(
        attachment
            .service(&assets, &mut bus, &audio)
            .unwrap()
            .is_empty()
    );
    assert!(attachment.pending_music.is_none());
    assert!(attachment.cues.is_empty());

    release_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while bus.combined_mixer().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    attachment.queue(Cue::EchoCrackle);
    assert_eq!(
        attachment.service(&assets, &mut bus, &audio).unwrap(),
        [Cue::EchoCrackle]
    );
    assert!(attachment.music.is_none(), "expired song must stay silent");
}
