//! One adjustable master gain above each UI-owned rodio player. Child sinks
//! retain their existing relative/positional gains; the master changes output.
//! Music uses its native nominal transfer. Effects retain the linear mapping
//! until combined preference/source gain and application timing are implemented.
use rodio::{mixer::Mixer, source::Zero};
use std::{
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::{Duration, Instant},
};

const OUTPUT_OPEN_TIMEOUT: Duration = Duration::from_secs(3);

/// Device backends can block while probing or closing an unavailable output.
/// Keep both operations on the worker, including on platforms whose stream
/// handles cannot move between threads. Dropping a bus never joins the worker.
struct OutputProbe<T> {
    ready: Option<Receiver<T>>,
    lifetime: Option<Sender<()>>,
    attempted: bool,
    started: Option<Instant>,
    /// Past the open timeout: cues are no longer held, but a late device still connects.
    expired: bool,
}
impl<T> Default for OutputProbe<T> {
    fn default() -> Self {
        Self {
            ready: None,
            lifetime: None,
            attempted: false,
            started: None,
            expired: false,
        }
    }
}
impl<T> OutputProbe<T> {
    fn pending(&self) -> bool {
        self.ready.is_some() && !self.expired
    }
}
impl<T: Send + 'static> OutputProbe<T> {
    fn start_with<K>(&mut self, open: impl FnOnce() -> Option<(T, K)> + Send + 'static) {
        if !self.attempted {
            // Cache failure for this bus's lifetime, as before. Repeated cues
            // must not create repeated backend probes or blocked workers.
            self.attempted = true;
            let (ready_tx, ready_rx) = mpsc::channel();
            let (lifetime_tx, lifetime_rx) = mpsc::channel::<()>();
            if std::thread::Builder::new()
                .name("audio-output".into())
                .spawn(move || {
                    let opened = {
                        let _diagnostic = openmt2001::stall::register("audio-output/probe");
                        let _stage = openmt2001::stall_stage!("audio output open");
                        open()
                    };
                    if let Some((output, stream)) = opened {
                        if ready_tx.send(output).is_ok() {
                            let _ = lifetime_rx.recv();
                        }
                        drop(stream);
                    }
                })
                .is_ok()
            {
                self.started = Some(Instant::now());
                self.ready = Some(ready_rx);
                self.lifetime = Some(lifetime_tx);
            }
        }
    }
    fn poll_with<K>(
        &mut self,
        open: impl FnOnce() -> Option<(T, K)> + Send + 'static,
    ) -> Option<T> {
        self.start_with(open);
        match self.ready.as_ref()?.try_recv() {
            Ok(output) => {
                self.ready = None;
                Some(output)
            }
            Err(TryRecvError::Empty) => {
                if !self.expired
                    && self
                        .started
                        .is_some_and(|start| start.elapsed() >= OUTPUT_OPEN_TIMEOUT)
                {
                    // A hung backend must not hold simulation audio replies
                    // forever. Keep the probe so a slow device still connects.
                    self.expired = true;
                    eprintln!(
                        "Audio output is slow to open; continuing silently until it is ready"
                    );
                }
                None
            }
            Err(TryRecvError::Disconnected) => {
                self.ready = None;
                self.lifetime = None;
                None
            }
        }
    }
}

struct OpenedOutput {
    mixer: Mixer,
    channels: u16,
    sample_rate: u32,
}

#[path = "spatial_audio.rs"]
pub mod spatial;

#[path = "effect_voices.rs"]
pub mod effects;

#[path = "audio_focus.rs"]
pub mod focus;

#[derive(Default)]
pub struct Bus {
    output: OutputProbe<OpenedOutput>,
    mixer: Option<Mixer>,
    master: Option<rodio::Sink>,
    // Same device mixer, before this Bus's adjustable master. Combined
    // source gains must not pass through the linear effects preference twice.
    combined_output: Option<Mixer>,
    level: u8,
    gain: f32,
    output_channels: u16,
}
impl Bus {
    pub fn new() -> Self {
        Self {
            level: 100,
            gain: 1.,
            ..Self::default()
        }
    }
    pub fn output_channels(&self) -> u16 {
        self.output_channels
    }
    fn connect_to(&mut self, output: &Mixer, channels: u16, sample_rate: u32) {
        self.output_channels = channels;
        let (mixer, source) = rodio::mixer::mixer(channels, sample_rate);
        // A mixer with no source detaches from its parent and would not pick
        // up sounds submitted after the menu closes.
        mixer.add(Zero::new(channels, sample_rate));
        let master = rodio::Sink::connect_new(output);
        master.set_volume(self.gain);
        master.append(source);
        self.combined_output = Some(output.clone());
        self.mixer = Some(mixer);
        self.master = Some(master);
    }
    pub fn mixer(&mut self) -> Option<&Mixer> {
        if self.mixer.is_none()
            && let Some(output) = self.output.poll_with(|| {
                let stream = rodio::OutputStreamBuilder::open_default_stream().ok()?;
                let output = OpenedOutput {
                    mixer: stream.mixer().clone(),
                    channels: stream.config().channel_count(),
                    sample_rate: stream.config().sample_rate(),
                };
                Some((output, stream))
            })
        {
            self.connect_to(&output.mixer, output.channels, output.sample_rate);
        }
        self.mixer.as_ref()
    }
    /// Leave first cues queued while a probe is still running. A completed
    /// failure follows the existing unavailable-output path, without retries.
    pub fn output_pending(&mut self) -> bool {
        self.mixer();
        self.output.pending()
    }
    /// Already-combined children share the existing stream and its cached
    /// failure. The output mixer adds samples at unity; no extra master gain.
    pub fn combined_mixer(&mut self) -> Option<&Mixer> {
        self.mixer()?;
        self.combined_output.as_ref()
    }
    pub fn set_level(&mut self, level: u8) {
        self.level = level.min(100);
        self.gain = f32::from(self.level) / 100.;
        if let Some(master) = &self.master {
            master.set_volume(self.gain);
        }
    }
    pub fn set_music_level(&mut self, level: u8) {
        self.level = level.min(100);
        self.gain = crate::music_gain::amplitude(self.level);
        if let Some(master) = &self.master {
            master.set_volume(self.gain);
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn connect_test_output(&mut self, output: &Mixer, channels: u16, sample_rate: u32) {
        self.connect_to(output, channels, sample_rate);
    }
    /// Exercise the same background probe without touching a host device.
    #[cfg(test)]
    pub(crate) fn probe_test_output(
        &mut self,
        channels: u16,
        sample_rate: u32,
        open: impl FnOnce() -> Option<Mixer> + Send + 'static,
    ) {
        if let Some(output) = self.output.poll_with(move || {
            Some((
                OpenedOutput {
                    mixer: open()?,
                    channels,
                    sample_rate,
                },
                (),
            ))
        }) {
            self.connect_to(&output.mixer, output.channels, output.sample_rate);
        }
    }
    #[cfg(test)]
    pub(crate) fn expire_test_output(&mut self) {
        self.output.started = Some(Instant::now() - OUTPUT_OPEN_TIMEOUT);
    }
    #[cfg(test)]
    pub fn level(&self) -> u8 {
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_output_is_probed_once_across_repeated_cues() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        for completes_before_poll in [true, false] {
            let attempts = Arc::new(AtomicUsize::new(0));
            let count = attempts.clone();
            let (release_tx, release_rx) = mpsc::channel();
            let mut probe = OutputProbe::<()>::default();
            probe.start_with(move || {
                release_rx.recv().unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                None::<((), ())>
            });
            let reopen = || -> Option<((), ())> { panic!("failed output was retried") };
            if completes_before_poll {
                release_tx.send(()).unwrap();
                // Force the worker to finish before the very first receive,
                // including dropping its ready sender. No scheduler luck needed.
                assert!(matches!(
                    probe
                        .ready
                        .as_ref()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                ));
            }
            assert!(probe.poll_with(reopen).is_none());
            if !completes_before_poll {
                assert!(probe.pending());
                release_tx.send(()).unwrap();
            }
            // An early failure was already consumed by poll_with. Otherwise
            // wait for the fake backend to drop its sender; never assume the
            // receiver survives the first poll.
            if let Some(ready) = &probe.ready {
                assert!(matches!(
                    ready.recv_timeout(Duration::from_secs(5)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                ));
            }
            for _ in 0..1000 {
                assert!(probe.poll_with(reopen).is_none());
            }
            assert!(!probe.pending());
            assert!(probe.ready.is_none());
            assert!(probe.lifetime.is_none());
            assert_eq!(attempts.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    fn blocked_output_probe_and_teardown_never_wait_on_cue_thread() {
        use std::time::Duration;
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (closed_tx, closed_rx) = mpsc::channel();
        struct Stream {
            closed: Sender<()>,
            _thread_only: std::rc::Rc<()>,
        }
        impl Drop for Stream {
            fn drop(&mut self) {
                let _ = self.closed.send(());
            }
        }
        let mut probe = OutputProbe::default();
        assert!(
            probe
                .poll_with(move || {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Some((
                        42,
                        Stream {
                            closed: closed_tx,
                            _thread_only: std::rc::Rc::new(()),
                        },
                    ))
                })
                .is_none()
        );
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        for _ in 0..1000 {
            assert!(
                probe
                    .poll_with::<()>(|| panic!("pending output was retried"))
                    .is_none()
            );
        }
        // Even destroying the owner while the backend is stuck cannot join it.
        drop(probe);
        release_tx.send(()).unwrap();
        closed_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    #[test]
    fn late_output_stops_holding_cues_but_still_connects() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let mut probe = OutputProbe::default();
        assert!(
            probe
                .poll_with(move || {
                    release_rx.recv().unwrap();
                    Some((7, ()))
                })
                .is_none()
        );
        assert!(probe.pending());
        probe.started = Instant::now().checked_sub(OUTPUT_OPEN_TIMEOUT);
        assert!(probe.started.is_some());
        let reopen = || -> Option<(i32, ())> { panic!("slow output was reopened") };
        assert!(probe.poll_with(reopen).is_none());
        assert!(!probe.pending(), "an expired probe must not hold cues");
        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(output) = probe.poll_with(reopen) {
                assert_eq!(output, 7);
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(!probe.pending());
        assert!(probe.lifetime.is_some(), "the late stream must stay open");
    }
    #[test]
    fn already_completed_output_connects_before_releasing_first_cue() {
        let (output, mut source) = rodio::mixer::mixer(1, 22_050);
        let (ready_tx, ready_rx) = mpsc::channel();
        let (lifetime_tx, _lifetime_rx) = mpsc::channel();
        assert!(
            ready_tx
                .send(OpenedOutput {
                    mixer: output,
                    channels: 1,
                    sample_rate: 22_050,
                })
                .is_ok()
        );
        // The worker has delivered its mixer before the first poll. Seed the
        // completed channel directly so this order does not depend on timing.
        let mut bus = Bus::new();
        bus.output = OutputProbe {
            ready: Some(ready_rx),
            lifetime: Some(lifetime_tx),
            attempted: true,
            ..OutputProbe::default()
        };
        bus.set_level(25);
        let (cue_tx, cue_rx) = mpsc::channel();
        cue_tx.send(vec![0.5; 128]).unwrap();
        assert!(!bus.output_pending());
        assert!(bus.output.ready.is_none());
        assert!(bus.output.lifetime.is_some());
        assert_eq!(bus.output_channels(), 1);
        let child = rodio::Sink::connect_new(bus.mixer().unwrap());
        child.append(rodio::buffer::SamplesBuffer::new(
            1,
            22_050,
            cue_rx.try_recv().unwrap(),
        ));
        assert!(
            (0..512)
                .filter_map(|_| source.next())
                .any(|sample| sample == 0.125)
        );
        assert!(
            bus.output
                .poll_with::<()>(|| panic!("successful output was retried"))
                .is_none()
        );
    }
    #[test]
    fn successful_probe_retains_first_cue_and_native_mixer_configuration() {
        let (output, mut source) = rodio::mixer::mixer(1, 22_050);
        let (release_tx, release_rx) = mpsc::channel();
        let mut bus = Bus::new();
        bus.set_level(25);
        bus.output.poll_with(move || {
            release_rx.recv().unwrap();
            Some((
                OpenedOutput {
                    mixer: output,
                    channels: 1,
                    sample_rate: 22_050,
                },
                (),
            ))
        });
        let (cue_tx, cue_rx) = mpsc::channel();
        cue_tx.send(vec![0.5; 128]).unwrap();
        // This is the same readiness gate used before the live request drains.
        assert!(bus.output_pending(), "pending cue would be consumed");
        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while bus.output_pending() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(bus.output_channels(), 1);
        let child = rodio::Sink::connect_new(bus.mixer().unwrap());
        child.append(rodio::buffer::SamplesBuffer::new(
            1,
            22_050,
            cue_rx.try_recv().unwrap(),
        ));
        assert_eq!(bus.master.as_ref().unwrap().volume(), 0.25);
        assert!(
            (0..512)
                .filter_map(|_| source.next())
                .any(|sample| sample == 0.125)
        );
    }

    #[test]
    fn hung_probe_becomes_unavailable_without_waiting_or_retrying() {
        let (release_tx, release_rx) = mpsc::channel();
        let (closed_tx, closed_rx) = mpsc::channel();
        let mut probe = OutputProbe::<()>::default();
        probe.poll_with(move || {
            release_rx.recv().unwrap();
            closed_tx.send(()).unwrap();
            None::<((), ())>
        });
        probe.started = Some(Instant::now() - OUTPUT_OPEN_TIMEOUT);
        assert!(probe.poll_with::<()>(|| panic!("probe retried")).is_none());
        assert!(!probe.pending());
        for _ in 0..1000 {
            assert!(
                probe
                    .poll_with::<()>(|| panic!("timed out probe retried"))
                    .is_none()
            );
        }
        release_tx.send(()).unwrap();
        closed_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    #[test]
    fn master_level_changes_without_overwriting_child_positional_gain() {
        let (output, _source) = rodio::mixer::mixer(2, 44_100);
        let mut bus = Bus::new();
        bus.connect_to(&output, 2, 44_100);
        let child = rodio::Sink::connect_new(bus.mixer.as_ref().unwrap());
        child.set_volume(0.37);
        bus.set_level(25);
        assert_eq!(bus.level(), 25);
        assert_eq!(bus.master.as_ref().unwrap().volume(), 0.25);
        assert_eq!(child.volume(), 0.37);
        bus.set_level(0);
        assert_eq!(bus.master.as_ref().unwrap().volume(), 0.);
        bus.set_level(100);
        assert_eq!(bus.master.as_ref().unwrap().volume(), 1.);
    }
    #[test]
    fn child_mixer_accepts_music_after_silent_interval() {
        let (output, mut source) = rodio::mixer::mixer(1, 22_050);
        output.add(Zero::new(1, 22_050));
        let mut bus = Bus::new();
        bus.connect_to(&output, 1, 22_050);
        for _ in 0..512 {
            assert_eq!(source.next(), Some(0.));
        }
        let song = rodio::Sink::connect_new(bus.mixer.as_ref().unwrap());
        song.append(rodio::buffer::SamplesBuffer::new(1, 22_050, vec![0.5; 128]));
        assert!(
            (0..512)
                .filter_map(|_| source.next())
                .any(|sample| sample > 0.1)
        );
    }
}
