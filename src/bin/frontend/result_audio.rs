//! The final 48b490 outcome call selects a result song after constructing
//! the result scene. Music addresses are pointers to v1.4 mc.exe strings.
use openmt2001::content_path::ContentPath as _;
use openmt2001::pe::PeImage;
use rodio::Source;
use std::{path::Path, process::Command};

pub struct Assets {
    winner: Vec<f32>,
    loser: Vec<f32>,
}

/// `address` is the 1.4 identity the outcome call passes for its song.
fn filename<'a>(image: &'a PeImage<'_>, address: u32) -> Result<&'a str, String> {
    let expected = match address {
        0x541d0c => "music_winner.wma",
        0x541cdc => "music_loser.wma",
        _ => return Err(format!("unsupported result music address {address:08x}")),
    };
    image
        .game_data()?
        .get(openmt2001::game_data::front_end::RESULT_MUSIC_NAMES)
        .map_err(|error| error.to_string())?
        .require(expected)
}

fn decode(ffmpeg: &Path, path: &Path) -> Result<Vec<f32>, String> {
    let path = crate::transport_audio::original_case_path(path)?;
    let mut command = Command::new(ffmpeg);
    command
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(&path)
        .args(["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le", "pipe:1"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = openmt2001::media_decoder::capture(
        &mut command,
        std::time::Duration::from_secs(15),
        128 * 1024 * 1024,
    )?;
    if output.is_empty() || output.len() % 8 != 0 {
        return Err("Incomplete decoded music samples".into());
    }
    Ok(output
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect())
}

impl Assets {
    pub fn load(image: &PeImage<'_>, installer: &Path, ffmpeg: &Path) -> Result<Self, String> {
        let directory = installer.content_join("Standard/sound/music");
        let report = openmt2001::executable::notice::Report::current();
        Ok(Self {
            winner: openmt2001::media_decoder::optional_audio(
                &report,
                decode(ffmpeg, &directory.content_join(filename(image, 0x541d0c)?)),
            ),
            loser: openmt2001::media_decoder::optional_audio(
                &report,
                decode(ffmpeg, &directory.content_join(filename(image, 0x541cdc)?)),
            ),
        })
    }

    fn samples(&self, address: u32) -> Result<&[f32], String> {
        match address {
            0x541d0c => Ok(&self.winner),
            0x541cdc => Ok(&self.loser),
            _ => Err(format!("unsupported result music address {address:08x}")),
        }
    }

    /// Complete focus adapter route. The process keeps `audio` across views;
    /// the city music Bus keeps its stream and result ownership keeps the song.
    pub fn play_with_audio(
        &self,
        address: u32,
        bus: &mut crate::audio_bus::Bus,
        audio: &crate::audio_bus::focus::SharedAudio,
    ) -> Result<Playback, String> {
        let mut playback = Playback {
            pending: Some(self.samples(address)?.to_vec()),
            music: None,
            audio: audio.clone(),
        };
        playback.poll(bus)?;
        Ok(playback)
    }
}

pub struct Playback {
    pending: Option<Vec<f32>>,
    music: Option<crate::audio_bus::focus::Music>,
    audio: crate::audio_bus::focus::SharedAudio,
}

impl Playback {
    /// Match gameplay's readiness gate: retain the first request while opening,
    /// then consume it once, including silently after failure or the Bus timeout.
    pub fn poll(&mut self, bus: &mut crate::audio_bus::Bus) -> Result<(), String> {
        if self.pending.is_none() || bus.output_pending() {
            return Ok(());
        }
        if let Some(samples) = self.pending.take() {
            if !samples.is_empty()
                && let Some(mixer) = bus.combined_mixer()
            {
                // SharedAudio already applies the music gain. Bypass the Bus
                // master just as era music does, so it is not applied twice.
                self.music = Some(connect_managed(&samples, mixer, &self.audio)?);
            } else {
                eprintln!("result audio device unavailable; playing result silently");
            }
        }
        Ok(())
    }
}

fn connect_managed(
    samples: &[f32],
    mixer: &rodio::mixer::Mixer,
    audio: &crate::audio_bus::focus::SharedAudio,
) -> Result<crate::audio_bus::focus::Music, String> {
    let owner = crate::audio_bus::focus::MusicOwner::new();
    let sink = audio.music_sink(mixer, owner.token()?)?;
    sink.append(rodio::buffer::SamplesBuffer::new(2, 44100, samples.to_vec()).repeat_infinite())?;
    Ok(sink)
}

#[cfg(test)]
mod output_tests {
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
            winner: vec![0.5; 32768],
            loser: vec![0.25; 32768],
        }
    }

    fn wait_for_output(bus: &mut Bus) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while bus.output_pending() {
            assert!(Instant::now() < deadline, "fake output did not complete");
            std::thread::yield_now();
        }
    }

    #[test]
    fn result_attachment_does_not_wait_and_plays_once_when_probe_completes() {
        for (address, expected) in [(0x541d0c, 0.017336843), (0x541cdc, 0.008668421)] {
            let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
            output.add(rodio::source::Zero::new(2, 44100));
            let (started_tx, started_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let mut bus = Bus::new();
            // Managed result gain must bypass even a muted Bus master.
            bus.set_music_level(0);
            bus.probe_test_output(2, 44100, move || {
                started_tx.send(()).unwrap();
                // A timeout also bounds a regression that waits on this opener.
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                Some(output)
            });
            started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let audio = SharedAudio::new(75, 100);
            let start = Instant::now();
            let mut playback = assets().play_with_audio(address, &mut bus, &audio).unwrap();
            assert!(start.elapsed() < Duration::from_secs(1));
            assert!(playback.pending.is_some());
            assert!(playback.music.is_none());
            assert!(rendered.by_ref().take(4096).all(|sample| sample == 0.));
            // Settings changed during the probe apply before the first sample.
            audio.set_music(25);
            release_tx.send(()).unwrap();
            wait_for_output(&mut bus);
            playback.poll(&mut bus).unwrap();
            let song = playback.music.as_ref().unwrap();
            let identity = std::ptr::from_ref(&**song);
            assert_eq!(song.len(), 1);
            assert!(playback.pending.is_none());
            for _ in 0..10 {
                playback.poll(&mut bus).unwrap();
            }
            assert_eq!(
                std::ptr::from_ref(&**playback.music.as_ref().unwrap()),
                identity
            );
            assert_eq!(playback.music.as_ref().unwrap().len(), 1);
            let pcm: Vec<_> = rendered.by_ref().take(4096).collect();
            assert_eq!(pcm.len(), 4096);
            assert!(
                pcm.iter()
                    .all(|sample| *sample == 0. || (*sample - expected).abs() < 1e-6)
            );
            assert!(
                pcm[2048..]
                    .iter()
                    .all(|sample| (*sample - expected).abs() < 1e-6)
            );
        }
    }

    #[test]
    fn failed_result_output_is_remembered_across_requests() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let count = attempts.clone();
        let mut bus = Bus::new();
        bus.probe_test_output(2, 44100, move || {
            count.fetch_add(1, Ordering::SeqCst);
            None
        });
        wait_for_output(&mut bus);
        let audio = SharedAudio::new(100, 100);
        for address in [0x541d0c, 0x541cdc] {
            let mut playback = assets().play_with_audio(address, &mut bus, &audio).unwrap();
            assert!(playback.pending.is_none());
            assert!(playback.music.is_none());
            playback.poll(&mut bus).unwrap();
            let count = attempts.clone();
            bus.probe_test_output(2, 44100, move || {
                count.fetch_add(1, Ordering::SeqCst);
                None
            });
        }
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn result_song_dropped_at_bus_timeout_stays_silent_when_device_opens_late() {
        let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
        output.add(rodio::source::Zero::new(2, 44100));
        let (release_tx, release_rx) = mpsc::channel();
        let mut bus = Bus::new();
        bus.probe_test_output(2, 44100, move || {
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Some(output)
        });
        let audio = SharedAudio::new(100, 100);
        let mut playback = assets()
            .play_with_audio(0x541d0c, &mut bus, &audio)
            .unwrap();
        assert!(playback.pending.is_some());
        bus.expire_test_output();
        playback.poll(&mut bus).unwrap();
        assert!(playback.pending.is_none());
        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while bus.combined_mixer().is_none() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        playback.poll(&mut bus).unwrap();
        assert!(playback.music.is_none());
        assert!(rendered.by_ref().take(8192).all(|sample| sample == 0.));
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use crate::audio_bus::focus::{Action, Guards, SharedAudio};
    #[test]
    fn result_music_uses_same_retained_focus_state_and_does_not_restart_or_revive() {
        let guards = Guards {
            active: true,
            sound_enabled: true,
            music_enabled: true,
        };
        for sample in [0.5, 0.25] {
            let audio = SharedAudio::new(75, 25);
            audio.apply(Action::Suspend, guards);
            let (mixer, mut output) = rodio::mixer::mixer(2, 44100);
            mixer.add(rodio::source::Zero::new(2, 44100));
            // A distinct opening catches a restart on resume even if the
            // same Sink and queue are retained. All PCM here is invented.
            let mut samples = vec![sample; 262144];
            samples[..4096].fill(-sample);
            let song = connect_managed(&samples, &mixer, &audio).unwrap();
            assert!(audio.music_paused());
            assert_eq!(audio.music_level(), 0);
            assert_eq!(song.source_level(), 0);
            assert_eq!(song.volume(), 0.);
            assert!(!song.is_paused(), "newly loaded members run while muted");
            let first: Vec<_> = output.by_ref().take(8192).collect();
            assert_eq!(first.len(), 8192);
            assert!(first.iter().all(|sample| *sample == 0.));
            let suspended_position = song.get_pos();
            assert!(suspended_position > std::time::Duration::ZERO);
            let identity = &*song as *const rodio::Sink;
            audio.apply(Action::Resume, guards);
            assert_eq!(song.get_pos(), suspended_position, "resume must not seek");
            assert_eq!(song.source_level(), 75);
            assert!(!song.is_paused());
            let expected = if sample == 0.5 {
                0.192_517_41
            } else {
                0.09625871
            };
            let resumed: Vec<_> = output.by_ref().take(8192).collect();
            assert!(
                resumed
                    .iter()
                    .all(|sample| *sample == 0. || (*sample - expected).abs() < 1e-6)
            );
            assert!(
                resumed[4096..]
                    .iter()
                    .all(|sample| (*sample - expected).abs() < 1e-6)
            );
            assert_eq!(&*song as *const rodio::Sink, identity);
            assert_eq!(song.len(), 1);
            let position = song.get_pos();
            assert!(position > suspended_position);
            audio.apply(Action::Suspend, guards);
            assert!(song.is_paused(), "retained members still pause");
            let paused: Vec<_> = output.by_ref().take(8192).collect();
            assert!(paused[4096..].iter().all(|sample| *sample == 0.));
            let paused_position = song.get_pos();
            assert!(paused_position >= position);
            assert!(output.by_ref().take(8192).all(|sample| sample == 0.));
            assert_eq!(song.get_pos(), paused_position);
            song.stop();
            assert!(output.by_ref().take(8192).all(|sample| sample == 0.));
            assert!(song.empty());
            audio.apply(Action::Resume, guards);
            assert!(output.by_ref().take(8192).all(|sample| sample == 0.));
            assert!(song.empty(), "resume must not revive a stopped member");
            drop(song);
            audio.apply(Action::Resume, guards);
            let retired: Vec<_> = output.by_ref().take(8192).collect();
            assert!(retired[4096..].iter().all(|sample| *sample == 0.));
        }
    }
}

// Share the native nominal music transfer with the era music master.
pub fn set_level(sink: &rodio::Sink, music_level: u8) {
    sink.set_volume(crate::music_gain::amplitude(music_level));
}

#[cfg(test)]
fn connect(samples: &[f32], mixer: &rodio::mixer::Mixer, music_level: u8) -> rodio::Sink {
    let sink = rodio::Sink::connect_new(mixer);
    set_level(&sink, music_level);
    // 4ad670 supplies repeat=1 for both final result songs. Keep the one
    // decoded source and Sink alive until their existing owner stops or drops.
    sink.append(rodio::buffer::SamplesBuffer::new(2, 44100, samples.to_vec()).repeat_infinite());
    sink
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_result_music_pointers_and_files() {
        let Some(exe) = openmt2001::fixtures::optional("EXE") else {
            return;
        };
        let Some(suncols) = openmt2001::fixtures::optional("SUNCOLS") else {
            return;
        };
        let exe = std::fs::read(exe).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let standard = Path::new(&suncols).parent().unwrap();
        for address in [0x541d0c, 0x541cdc] {
            let name = filename(&image, address).unwrap();
            assert!(standard.join("sound/music").join(name).is_file());
        }
        assert!(filename(&image, 0x542c20).is_err());
        let installer = standard.parent().unwrap();
        let ffmpeg = openmt2001::fixtures::ffmpeg();
        let assets = Assets::load(&image, installer, &ffmpeg).unwrap();
        let seconds = |samples: &[f32]| samples.len() as f64 / (44100. * 2.);
        assert!(
            (17.0..19.0).contains(&seconds(&assets.winner)),
            "winner: {}",
            seconds(&assets.winner)
        );
        assert!(
            (11.0..13.0).contains(&seconds(&assets.loser)),
            "loser: {}",
            seconds(&assets.loser)
        );
    }
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn both_results_apply_native_gain_before_first_queued_sample() {
        let assets = Assets {
            winner: vec![0.5; 32768],
            loser: vec![0.25; 32768],
        };
        // Original music25 -> -2920, music50 -> -1787 hundredths dB.
        // These fixed PCM expectations come from those commands and the
        // synthetic source amplitudes, not from production gain helpers.
        for (address, level, expected) in [
            (0x541d0c, 25, 0.017336843),
            (0x541cdc, 25, 0.008668421),
            (0x541d0c, 50, 0.0638955),
            (0x541cdc, 50, 0.03194775),
        ] {
            let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
            let sink = connect(assets.samples(address).unwrap(), &output, level);
            let first: Vec<_> = rendered.by_ref().take(4096).collect();
            assert_eq!(first.len(), 4096);
            assert!(
                first
                    .iter()
                    .all(|sample| *sample == 0. || (*sample - expected).abs() < 1e-6)
            );
            assert!(
                first[2048..]
                    .iter()
                    .all(|sample| (*sample - expected).abs() < 1e-6)
            );
            assert!(!sink.empty());
        }
    }

    #[test]
    fn muted_result_is_silent_from_first_sample_for_both_songs() {
        let assets = Assets {
            winner: vec![0.5; 32768],
            loser: vec![0.25; 32768],
        };
        for address in [0x541d0c, 0x541cdc] {
            let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
            let sink = connect(assets.samples(address).unwrap(), &output, 0);
            let first: Vec<_> = rendered.by_ref().take(4096).collect();
            assert_eq!(first.len(), 4096);
            assert!(first.iter().all(|sample| *sample == 0.));
            assert!(!sink.empty(), "muting preserves the selected stream");
        }
        assert!(assets.samples(0x542c20).is_err());
    }

    #[test]
    fn live_result_gain_changes_output_on_the_same_sink() {
        let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
        let sink = connect(&vec![0.5; 32768], &output, 100);
        let first: Vec<_> = rendered.by_ref().take(4096).collect();
        assert_eq!(first.len(), 4096);
        // rodio's connected Mixer can prebuffer silence while its queue is
        // still empty. Require bounded startup and the actual subsequent gain.
        assert!(
            first
                .iter()
                .all(|sample| *sample == 0. || (*sample - 0.5).abs() < 1e-6)
        );
        assert!(
            first[2048..]
                .iter()
                .all(|sample| (*sample - 0.5).abs() < 1e-6)
        );
        let first_position = sink.get_pos();
        set_level(&sink, 0);
        let muted: Vec<_> = rendered.by_ref().take(4096).collect();
        assert_eq!(muted.len(), 4096);
        assert!(muted[2048..].iter().all(|sample| *sample == 0.));
        assert!(
            sink.get_pos() > first_position,
            "muting advances the same queued source"
        );
        let muted_position = sink.get_pos();
        set_level(&sink, 25);
        let quieter: Vec<_> = rendered.by_ref().take(4096).collect();
        assert_eq!(quieter.len(), 4096);
        // Original g25 -> command -2920 -> nominal gain 0.034673685.
        assert!(
            quieter[2048..]
                .iter()
                .all(|sample| (*sample - 0.017336843).abs() < 1e-7)
        );
        assert!(
            sink.get_pos() > muted_position,
            "changing gain preserves forward playback"
        );
        let quieter_position = sink.get_pos();
        set_level(&sink, 50);
        let middle: Vec<_> = rendered.by_ref().take(4096).collect();
        assert_eq!(middle.len(), 4096);
        assert!(
            middle[2048..]
                .iter()
                .all(|sample| (*sample - 0.0638955).abs() < 1e-6)
        );
        assert!(
            sink.get_pos() > quieter_position,
            "interior gain changes preserve forward playback"
        );
        set_level(&sink, 255);
        let clamped: Vec<_> = rendered.by_ref().take(4096).collect();
        assert_eq!(clamped.len(), 4096);
        assert!(
            clamped[2048..]
                .iter()
                .all(|sample| (*sample - 0.5).abs() < 1e-6)
        );
        sink.stop();
        let stopped: Vec<_> = rendered.by_ref().take(4096).collect();
        assert!(
            stopped[stopped.len().min(2048)..]
                .iter()
                .all(|sample| *sample == 0.)
        );
    }
}

#[cfg(test)]
mod repeat_tests {
    use super::*;

    // Each song is 512 stereo frames (1024 interleaved samples), with a
    // different second half. These sources end several times within each
    // fixed observation window. The loser fixture is half the winner.
    const SONG_SAMPLES: usize = 1024;
    const WINDOW: usize = 4096;
    const SETTLED: usize = 2048;

    fn assets() -> Assets {
        Assets {
            winner: [[0.5, -0.25].repeat(256), [-0.125, 0.375].repeat(256)].concat(),
            loser: [[0.25, -0.125].repeat(256), [-0.0625, 0.1875].repeat(256)].concat(),
        }
    }

    fn close(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 1e-6
    }

    fn assert_phase(pcm: &[f32], halves: [[f32; 2]; 2], phase: usize) {
        for (index, actual) in pcm.iter().enumerate() {
            let position = (phase + index) % SONG_SAMPLES;
            let expected = halves[position / (SONG_SAMPLES / 2)][position % 2];
            assert!(
                close(*actual, expected),
                "sample {index}, phase {phase}: {actual} != {expected}"
            );
        }
    }

    // Find the second-half -> first-half stereo boundary within one fixed
    // period; then validate EVERY sample of this already-settled window.
    // This admits rodio's initial queue metadata conversion without choosing
    // a phase from production gain/source helpers or accepting filler silence.
    fn assert_repeat(pcm: &[f32], halves: [[f32; 2]; 2], after_boundary: usize) -> usize {
        let boundary = (2..=SONG_SAMPLES)
            .step_by(2)
            .find(|&index| {
                pcm[index - 2..index]
                    .iter()
                    .zip(halves[1])
                    .all(|(a, b)| close(*a, b))
                    && pcm[index..index + 2]
                        .iter()
                        .zip(halves[0])
                        .all(|(a, b)| close(*a, b))
            })
            .expect("nonzero stereo song must wrap within one source length");
        assert!(pcm.len() >= boundary + after_boundary);
        let phase = (SONG_SAMPLES - boundary % SONG_SAMPLES) % SONG_SAMPLES;
        assert_phase(pcm, halves, phase);
        (phase + pcm.len()) % SONG_SAMPLES
    }

    fn take(rendered: &mut rodio::mixer::MixerSource, count: usize) -> Vec<f32> {
        let pcm: Vec<_> = rendered.by_ref().take(count).collect();
        assert_eq!(
            pcm.len(),
            count,
            "the retained playing queue must stay live"
        );
        pcm
    }

    #[test]
    fn both_result_songs_repeat_with_live_gain_on_one_sink_until_stop() {
        let assets = assets();
        // Literal expected PCM: g25 -> -2920 hundredths dB, nominal gain
        // 0.034673685; no call to the production gain function for the oracle.
        for (address, full, quiet) in [
            (
                0x541d0c,
                [[0.5, -0.25], [-0.125, 0.375]],
                [[0.017336843, -0.008668421], [-0.0043342105, 0.013002632]],
            ),
            (
                0x541cdc,
                [[0.25, -0.125], [-0.0625, 0.1875]],
                [[0.008668421, -0.0043342105], [-0.0021671053, 0.006501316]],
            ),
        ] {
            let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
            let sink = connect(assets.samples(address).unwrap(), &output, 25);
            let owner = std::ptr::from_ref(&sink);
            assert!(close(sink.volume(), 0.034673685));
            assert_eq!(sink.len(), 1);
            let startup = take(&mut rendered, WINDOW);
            let peak = quiet
                .iter()
                .flatten()
                .copied()
                .map(f32::abs)
                .fold(0.0_f32, f32::max);
            assert!(
                startup
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= peak + 1e-6),
                "gain must apply before append, including the interpolated metadata prefix"
            );
            // Three periods allow one period to locate a boundary and at
            // least two complete source traversals after it. Finite append
            // or keep-alive silence cannot satisfy the literal PCM oracle.
            let repeated = take(&mut rendered, 3 * SONG_SAMPLES);
            let phase = assert_repeat(&repeated, quiet, 2 * SONG_SAMPLES);
            assert_eq!(sink.len(), 1, "repetition is one queued source");
            let position = sink.get_pos();
            set_level(&sink, 0);
            assert_eq!(std::ptr::from_ref(&sink), owner);
            assert_eq!(sink.get_pos(), position, "setting gain must not seek");
            assert_eq!(sink.len(), 1);
            let muted = take(&mut rendered, WINDOW);
            assert!(muted[SETTLED..].iter().all(|sample| *sample == 0.));
            assert!(
                sink.get_pos() > position,
                "muted repeated source still advances"
            );
            let position = sink.get_pos();
            set_level(&sink, 100);
            assert_eq!(std::ptr::from_ref(&sink), owner);
            assert_eq!(sink.get_pos(), position);
            assert_eq!(sink.len(), 1);
            let restored = take(&mut rendered, WINDOW);
            // WINDOW and SETTLED are whole source periods: preserving the
            // established phase catches restarting at a volume change.
            assert_phase(&restored[SETTLED..], full, phase);
            assert!(sink.get_pos() > position);
            assert_eq!(sink.len(), 1);
            sink.stop();
            let stopped = take(&mut rendered, WINDOW);
            assert!(stopped[SETTLED..].iter().all(|sample| *sample == 0.));
            assert!(sink.empty());
            assert_eq!(sink.len(), 0);
            drop(sink);
            assert!(
                rendered.by_ref().take(WINDOW).count() < WINDOW,
                "dropping the stopped owner must terminate its mixer queue"
            );
            assert_eq!(rendered.next(), None);
        }
    }

    #[test]
    fn both_result_songs_repeat_while_initially_muted_and_drop_terminates() {
        let assets = assets();
        for (address, full) in [
            (0x541d0c, [[0.5, -0.25], [-0.125, 0.375]]),
            (0x541cdc, [[0.25, -0.125], [-0.0625, 0.1875]]),
        ] {
            let (output, mut rendered) = rodio::mixer::mixer(2, 44100);
            let sink = connect(assets.samples(address).unwrap(), &output, 0);
            assert_eq!(sink.volume(), 0.);
            let first = take(&mut rendered, WINDOW);
            assert!(first.iter().all(|sample| *sample == 0.));
            let position = sink.get_pos();
            let beyond_ends = take(&mut rendered, 3 * SONG_SAMPLES);
            assert!(beyond_ends.iter().all(|sample| *sample == 0.));
            assert_eq!(sink.len(), 1);
            assert!(sink.get_pos() > position);
            let position = sink.get_pos();
            set_level(&sink, 100);
            assert_eq!(sink.get_pos(), position);
            let restored = take(&mut rendered, WINDOW);
            assert_repeat(&restored[SETTLED..], full, SONG_SAMPLES);
            assert_eq!(sink.len(), 1);
            assert!(sink.get_pos() > position);
            // Drop an actively repeating owner, without calling stop first.
            drop(sink);
            let tail: Vec<_> = rendered.by_ref().take(WINDOW).collect();
            assert!(
                tail.len() < WINDOW,
                "active owner drop must settle within the fixed window"
            );
            assert!(
                tail[tail.len().min(SETTLED)..]
                    .iter()
                    .all(|sample| *sample == 0.)
            );
            assert_eq!(
                rendered.next(),
                None,
                "no orphan repeat or silence queue survives"
            );
        }
    }

    #[test]
    fn unsupported_result_address_is_rejected_before_opening_output() {
        let assets = assets();
        let mut bus = crate::audio_bus::Bus::new();
        let audio = crate::audio_bus::focus::SharedAudio::new(100, 100);
        match assets.play_with_audio(0x542c20, &mut bus, &audio) {
            Err(error) => assert_eq!(error, "unsupported result music address 00542c20"),
            Ok(_) => panic!("intro address must not be accepted as a result song"),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn composition_result_pcm(
    mixer: &rodio::mixer::Mixer,
    audio: &crate::audio_bus::focus::SharedAudio,
) -> crate::audio_bus::focus::Music {
    // The same managed attachment used by play_with_audio, with controlled
    //decoded PCM and neutral output so composition tests never open a device.
    connect_managed(&[0.5; 64], mixer, audio).unwrap()
}
