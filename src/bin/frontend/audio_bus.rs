//! One adjustable master gain above each UI-owned rodio player. Child sinks
//! retain their existing relative/positional gains; the master changes output.
//! Music uses its native nominal transfer. Effects retain the linear mapping
//! until combined preference/source gain and application timing are implemented.
use rodio::{mixer::Mixer, source::Zero};
#[cfg(test)]
use std::sync::mpsc::Sender;
use std::{
    any::Any,
    sync::mpsc::{self, Receiver, TryRecvError},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

const OUTPUT_OPEN_TIMEOUT: Duration = Duration::from_secs(3);
/// Buses queue behind each other on the device thread, so the open timeout
/// counts from when this bus's open begins. A queue that has not reached the
/// bus at all by now (an earlier open is hung) stops holding its cues anyway.
const OUTPUT_QUEUE_TIMEOUT: Duration = Duration::from_secs(10);

/// The one thread that opens, uses and closes every host audio stream.
///
/// Buses used to start a thread each, and those threads opened and closed
/// WASAPI streams at the same moment, and exited (running COM's per-thread
/// shutdown) while another bus's thread was in the middle of an open. On
/// Windows that crashed the process inside already unloaded audio DLLs and the
/// COM RPC client (STATUS_ACCESS_VIOLATION, #1449). Here every open and every
/// close runs one after another on a single thread that never exits, so COM
/// stays initialised for the whole process. Each bus still owns its own
/// stream and closes it when it is dropped, so a player who unplugs
/// headphones or switches output gets a fresh stream from the next bus that
/// starts. A backend that hangs on open holds up later opens (those buses go
/// silent after the open timeout), as one hung worker held up its own bus.
mod device_thread {
    use std::{
        any::Any,
        cell::RefCell,
        collections::HashMap,
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
            mpsc::{self, Sender},
        },
    };

    type Job = Box<dyn FnOnce() + Send>;
    enum Command {
        Run(Job),
        Close(u64),
    }

    thread_local! {
        // Streams cannot move between threads on every platform, so they stay
        // where they were opened.
        static STREAMS: RefCell<HashMap<u64, Box<dyn Any>>> = RefCell::new(HashMap::new());
    }

    fn sender() -> Option<&'static Sender<Command>> {
        static SENDER: OnceLock<Option<Sender<Command>>> = OnceLock::new();
        SENDER
            .get_or_init(|| {
                let (commands, receiver) = mpsc::channel::<Command>();
                std::thread::Builder::new()
                    .name("audio-output".into())
                    .spawn(move || {
                        for command in receiver {
                            match command {
                                Command::Run(job) => {
                                    // A failed open must not end the thread
                                    // every later bus depends on.
                                    let _ =
                                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                                }
                                Command::Close(id) => {
                                    let stream = STREAMS.with(|s| s.borrow_mut().remove(&id));
                                    drop(stream);
                                }
                            }
                        }
                    })
                    .ok()
                    .map(|_| commands)
            })
            .as_ref()
    }

    /// Queue `job` on the device thread. False if that thread cannot run.
    pub(super) fn run(job: impl FnOnce() + Send + 'static) -> bool {
        sender().is_some_and(|commands| commands.send(Command::Run(Box::new(job))).is_ok())
    }

    pub(super) fn next_id() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    /// Called from a job: keep `stream` open until its bus closes it.
    pub(super) fn keep(id: u64, stream: Box<dyn Any>) {
        STREAMS.with(|s| s.borrow_mut().insert(id, stream));
    }

    /// Closes the stream with this id on the device thread when dropped.
    pub(super) struct CloseOnDrop(pub(super) u64);
    impl Drop for CloseOnDrop {
        fn drop(&mut self) {
            if let Some(commands) = sender() {
                let _ = commands.send(Command::Close(self.0));
            }
        }
    }
}

/// Device backends can block while probing or closing an unavailable output.
/// Keep both operations off the cue thread, and on the thread that opened the
/// stream, including on platforms whose stream handles cannot move between
/// threads. Dropping a bus never joins the worker.
struct OutputProbe<T> {
    ready: Option<Receiver<T>>,
    /// Dropping this closes the stream: it ends the private worker of
    /// `start_with`, or queues the close on the device thread.
    lifetime: Option<Box<dyn Any + Send>>,
    attempted: bool,
    started: Option<Instant>,
    /// Set by the device thread when this bus's open begins.
    open_began: Option<Arc<OnceLock<Instant>>>,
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
            open_began: None,
            expired: false,
        }
    }
}
impl<T> OutputProbe<T> {
    fn pending(&self) -> bool {
        self.ready.is_some() && !self.expired
    }
    fn open_timed_out(&self) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        match &self.open_began {
            // Queued on the device thread: the open's own clock, or a long
            // wait in the queue behind a hung open.
            Some(began) => {
                began
                    .get()
                    .is_some_and(|began| began.elapsed() >= OUTPUT_OPEN_TIMEOUT)
                    || started.elapsed() >= OUTPUT_QUEUE_TIMEOUT
            }
            None => started.elapsed() >= OUTPUT_OPEN_TIMEOUT,
        }
    }
}
impl<T: Send + 'static> OutputProbe<T> {
    /// Open on a worker of this probe's own: for tests that stand in for a
    /// device. The real host device goes through `start_on_device_thread`.
    #[cfg(test)]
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
                self.lifetime = Some(Box::new(lifetime_tx));
            }
        }
    }
    /// Open on the process-wide device thread, one open or close at a time.
    fn start_on_device_thread<K: 'static>(
        &mut self,
        open: impl FnOnce() -> Option<(T, K)> + Send + 'static,
    ) {
        if !self.attempted {
            self.attempted = true;
            let (ready_tx, ready_rx) = mpsc::channel();
            let id = device_thread::next_id();
            let began = Arc::new(OnceLock::new());
            let job_began = began.clone();
            let queued = device_thread::run(move || {
                let _ = job_began.set(Instant::now());
                let opened = {
                    let _diagnostic = openmt2001::stall::register("audio-output/probe");
                    let _stage = openmt2001::stall_stage!("audio output open");
                    open()
                };
                if let Some((output, stream)) = opened {
                    device_thread::keep(id, Box::new(stream));
                    // A bus dropped meanwhile has its close queued behind us.
                    let _ = ready_tx.send(output);
                }
            });
            if queued {
                self.started = Some(Instant::now());
                self.open_began = Some(began);
                self.ready = Some(ready_rx);
                self.lifetime = Some(Box::new(device_thread::CloseOnDrop(id)));
            }
        }
    }
    #[cfg(test)]
    fn poll_with<K>(
        &mut self,
        open: impl FnOnce() -> Option<(T, K)> + Send + 'static,
    ) -> Option<T> {
        self.start_with(open);
        self.poll()
    }
    fn poll_on_device_thread<K: 'static>(
        &mut self,
        open: impl FnOnce() -> Option<(T, K)> + Send + 'static,
    ) -> Option<T> {
        self.start_on_device_thread(open);
        self.poll()
    }
    fn poll(&mut self) -> Option<T> {
        match self.ready.as_ref()?.try_recv() {
            Ok(output) => {
                self.ready = None;
                Some(output)
            }
            Err(TryRecvError::Empty) => {
                if !self.expired && self.open_timed_out() {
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

/// Engine-owned live audio mixer gains layered cleanly above the original game's
/// Options music/effects sliders. At its default (`100/100/100`, unmuted), every
/// multiplier is exact unity (`1.0`) and bypassed for 100% original parity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioMixer {
    pub master_volume: u8,
    pub music_volume: u8,
    pub sfx_volume: u8,
    pub muted: bool,
}

impl Default for AudioMixer {
    fn default() -> Self {
        Self {
            master_volume: 100,
            music_volume: 100,
            sfx_volume: 100,
            muted: false,
        }
    }
}

impl AudioMixer {
    pub fn from_settings(settings: &crate::render_settings::RenderSettings) -> Self {
        Self {
            master_volume: settings.master_volume.min(100),
            music_volume: settings.music_volume.min(100),
            sfx_volume: settings.sfx_volume.min(100),
            muted: settings.audio_muted,
        }
    }

    pub fn master_gain(self) -> f32 {
        if self.muted {
            0.0
        } else {
            let master = self.master_volume.min(100);
            if master == 100 {
                1.0
            } else {
                f32::from(master) / 100.0
            }
        }
    }

    pub fn music_gain(self) -> f32 {
        if self.muted {
            0.0
        } else {
            let master = self.master_volume.min(100);
            let music = self.music_volume.min(100);
            if master == 100 && music == 100 {
                1.0
            } else {
                (f32::from(master) / 100.0) * (f32::from(music) / 100.0)
            }
        }
    }

    pub fn sfx_gain(self) -> f32 {
        if self.muted {
            0.0
        } else {
            let master = self.master_volume.min(100);
            let sfx = self.sfx_volume.min(100);
            if master == 100 && sfx == 100 {
                1.0
            } else {
                (f32::from(master) / 100.0) * (f32::from(sfx) / 100.0)
            }
        }
    }

    pub fn scale_music(self, base: f32) -> f32 {
        let gain = self.music_gain();
        if gain == 1.0 { base } else { base * gain }
    }

    pub fn scale_sfx(self, base: f32) -> f32 {
        let gain = self.sfx_gain();
        if gain == 1.0 { base } else { base * gain }
    }
}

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
            && let Some(output) = self.output.poll_on_device_thread(|| {
                let mut stream = rodio::OutputStreamBuilder::open_default_stream().ok()?;
                // The device is dropped on purpose when the app exits or the
                // output changes; rodio's "Dropping OutputStream" notice would
                // only fill stderr.
                stream.log_on_drop(false);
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
    fn a_bus_queued_behind_a_slow_open_is_not_timed_out_while_it_waits() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (blocked_tx, blocked_rx) = mpsc::channel();
        let mut slow = OutputProbe::<()>::default();
        slow.start_on_device_thread(move || {
            blocked_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(30));
            Some(((), ()))
        });
        blocked_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let mut behind = OutputProbe::<()>::default();
        behind.start_on_device_thread(|| Some(((), ())));
        // Queued for longer than the open timeout, but its open has not begun.
        behind.started = Instant::now().checked_sub(OUTPUT_OPEN_TIMEOUT * 2);
        assert!(behind.started.is_some());
        assert!(behind.poll().is_none());
        assert!(
            behind.pending(),
            "the queue wait must not count as open time"
        );
        // A queue that never reaches the bus still releases its cues.
        behind.started = Instant::now().checked_sub(OUTPUT_QUEUE_TIMEOUT);
        assert!(behind.poll().is_none());
        assert!(!behind.pending());
        release_tx.send(()).unwrap();
        slow.ready
            .as_ref()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        behind
            .ready
            .as_ref()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .expect("the late open still connects");
    }

    /// Stands in for a stream: records the thread that closes it.
    struct FakeStream(std::sync::mpsc::Sender<std::thread::ThreadId>);
    impl Drop for FakeStream {
        fn drop(&mut self) {
            let _ = self.0.send(std::thread::current().id());
        }
    }

    #[test]
    fn every_open_and_close_runs_alone_on_the_one_device_thread() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let inside = Arc::new(AtomicUsize::new(0));
        let overlaps = Arc::new(AtomicUsize::new(0));
        let (open_threads_tx, open_threads) = mpsc::channel();
        let (close_threads_tx, close_threads) = mpsc::channel();
        let mut probes = Vec::new();
        for _ in 0..8 {
            let mut probe = OutputProbe::<()>::default();
            let (inside, overlaps) = (inside.clone(), overlaps.clone());
            let (open_threads_tx, close_threads_tx) =
                (open_threads_tx.clone(), close_threads_tx.clone());
            probe.start_on_device_thread(move || {
                if inside.fetch_add(1, Ordering::SeqCst) != 0 {
                    overlaps.fetch_add(1, Ordering::SeqCst);
                }
                open_threads_tx.send(std::thread::current().id()).unwrap();
                std::thread::sleep(Duration::from_millis(3));
                inside.fetch_sub(1, Ordering::SeqCst);
                Some(((), FakeStream(close_threads_tx)))
            });
            probes.push(probe);
        }
        for probe in &probes {
            probe
                .ready
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
        }
        // Closing every bus at once queues eight closes behind each other.
        drop(probes);
        drop(close_threads_tx);
        let closed: Vec<_> = close_threads.iter().collect();
        assert_eq!(closed.len(), 8);
        let opened: Vec<_> = open_threads.try_iter().collect();
        assert!(opened.iter().chain(&closed).all(|t| *t == opened[0]));
        assert_eq!(overlaps.load(Ordering::SeqCst), 0, "two opens overlapped");
    }

    #[test]
    fn a_failing_open_does_not_end_the_device_thread() {
        let mut broken = OutputProbe::<()>::default();
        broken.start_on_device_thread(|| -> Option<((), ())> { panic!("simulated open failure") });
        assert!(matches!(
            broken
                .ready
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_secs(10)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        let mut next = OutputProbe::<()>::default();
        next.start_on_device_thread(|| Some(((), ())));
        next.ready
            .as_ref()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .expect("the device thread ended after a failed open");
    }

    /// Opens the real default device from six buses at once, the way the game
    /// does at start-up: each bus opens, plays a short silent buffer and is
    /// dropped at a different moment, so streams are used while others open
    /// and close. A runner without an audio device must report it unavailable
    /// to every bus rather than crash the process.
    #[test]
    fn buses_opening_using_and_closing_the_host_device_together_do_not_crash() {
        if !cfg!(windows) {
            return;
        }
        use rodio::Source;
        let buses: Vec<_> = (0..6u64)
            .map(|index| {
                std::thread::spawn(move || {
                    let mut bus = Bus::new();
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while bus.output_pending() && Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    let available = bus.mixer().is_some();
                    if let Some(mixer) = bus.mixer() {
                        let sink = rodio::Sink::connect_new(mixer);
                        sink.append(Zero::new(2, 44100).take_duration(Duration::from_millis(200)));
                        std::thread::sleep(Duration::from_millis(30 * index));
                        drop(bus);
                        drop(sink);
                    }
                    available
                })
            })
            .collect();
        let results: Vec<bool> = buses.into_iter().map(|b| b.join().unwrap()).collect();
        assert_eq!(results.len(), 6);
    }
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
        let (lifetime_tx, _lifetime_rx) = mpsc::channel::<()>();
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
            lifetime: Some(Box::new(lifetime_tx)),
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

    #[test]
    fn audio_mixer_scales_music_sfx_master_and_mute_with_unity_bypass() {
        let default = AudioMixer::default();
        assert_eq!(default.master_gain(), 1.0);
        assert_eq!(default.music_gain(), 1.0);
        assert_eq!(default.sfx_gain(), 1.0);
        assert_eq!(default.scale_music(0.375), 0.375);
        assert_eq!(default.scale_sfx(0.375), 0.375);

        let mixed = AudioMixer {
            master_volume: 50,
            music_volume: 80,
            sfx_volume: 40,
            muted: false,
        };
        assert!((mixed.master_gain() - 0.5).abs() < 1e-6);
        assert!((mixed.music_gain() - 0.4).abs() < 1e-6);
        assert!((mixed.sfx_gain() - 0.2).abs() < 1e-6);
        assert!((mixed.scale_music(0.5) - 0.2).abs() < 1e-6);
        assert!((mixed.scale_sfx(0.5) - 0.1).abs() < 1e-6);

        // Quick mute zeroes every channel immediately without discarding slider levels.
        let muted = AudioMixer {
            muted: true,
            ..mixed
        };
        assert_eq!(muted.master_gain(), 0.0);
        assert_eq!(muted.music_gain(), 0.0);
        assert_eq!(muted.sfx_gain(), 0.0);
        assert_eq!(muted.scale_music(0.9), 0.0);
        assert_eq!(muted.scale_sfx(0.9), 0.0);

        // Values above 100 clamp cleanly.
        let clamped = AudioMixer {
            master_volume: 200,
            music_volume: 150,
            sfx_volume: 120,
            muted: false,
        };
        assert_eq!(clamped.master_gain(), 1.0);
        assert_eq!(clamped.music_gain(), 1.0);
        assert_eq!(clamped.sfx_gain(), 1.0);
    }

    #[test]
    fn shared_audio_engine_mixer_updates_live_music_and_sfx_immediately() {
        let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
        let audio = focus::SharedAudio::new(100, 100);
        let owner = focus::MusicOwner::new();
        let music = audio.music_sink(&mixer, owner.token().unwrap()).unwrap();
        let sfx = audio
            .effect(
                &mixer,
                effects::Request {
                    name: "test_sfx.wav",
                    streamed: false,
                    looping: true,
                    unique: false,
                },
                &[0.5; 64],
                0.8,
            )
            .unwrap();
        assert_eq!(music.volume(), 1.0);
        assert_eq!(sfx.volume(), 0.8);

        // Live slider changes take effect immediately on active sinks.
        audio.set_engine_mixer(AudioMixer {
            master_volume: 50,
            music_volume: 50,
            sfx_volume: 25,
            muted: false,
        });
        assert!((music.volume() - 0.25).abs() < 1e-6);
        assert!((sfx.volume() - 0.1).abs() < 1e-6);

        // Subsequent per-frame SFX base volume updates preserve the active engine SFX scale.
        sfx.set_volume(0.4);
        assert!((sfx.volume() - 0.05).abs() < 1e-6);

        // Quick mute zeroes both active sinks immediately, and unmuting restores exact gains.
        audio.set_engine_mixer(AudioMixer {
            master_volume: 50,
            music_volume: 50,
            sfx_volume: 25,
            muted: true,
        });
        assert_eq!(music.volume(), 0.0);
        assert_eq!(sfx.volume(), 0.0);

        audio.set_engine_mixer(AudioMixer {
            master_volume: 50,
            music_volume: 50,
            sfx_volume: 25,
            muted: false,
        });
        assert!((music.volume() - 0.25).abs() < 1e-6);
        assert!((sfx.volume() - 0.05).abs() < 1e-6);
    }
}
