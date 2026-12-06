//! Native stall diagnostics. Registration/reporting may allocate; progress only
//! reads the monotonic clock and stores atomics in a thread-local registration.
use std::{
    cell::RefCell,
    fmt::Write,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// A static call site is its own stage identifier. The atomic pointer avoids a
/// runtime label registry or string allocation on rendering/simulation paths.
pub struct Site {
    pub label: &'static str,
    pub file: &'static str,
    pub line: u32,
}
static IDLE: Site = Site {
    label: "registered",
    file: "",
    line: 0,
};
struct Thread {
    name: String,
    site: AtomicPtr<Site>,
    progress: AtomicU64,
    live: AtomicBool,
    monitored: bool,
}
impl Thread {
    fn new(name: String, now: u64) -> Self {
        Self {
            name,
            site: AtomicPtr::new(&IDLE as *const Site as *mut Site),
            progress: AtomicU64::new(now),
            live: AtomicBool::new(true),
            monitored: true,
        }
    }
    fn publish(&self, site: &'static Site, now: u64) {
        self.site
            .store(site as *const Site as *mut Site, Ordering::Relaxed);
        self.progress.store(now, Ordering::Release);
    }
}
thread_local! { static CURRENT: RefCell<Option<Arc<Thread>>> = const { RefCell::new(None) }; }
struct State {
    epoch: Instant,
    threads: Mutex<Vec<Weak<Thread>>>,
    session: AtomicBool,
    starting: AtomicBool,
    running: AtomicBool,
    paused: AtomicBool,
    hidden: AtomicBool,
    zero_size: AtomicBool,
    unfocused: AtomicBool,
    dialog: AtomicBool,
    tick: AtomicU32,
    speed: AtomicU32,
    hud: AtomicBool,
    focus_pending: AtomicU64,
}
impl State {
    fn new() -> Self {
        Self {
            epoch: Instant::now(),
            threads: Mutex::new(Vec::new()),
            session: AtomicBool::new(false),
            starting: AtomicBool::new(false),
            running: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            hidden: AtomicBool::new(false),
            zero_size: AtomicBool::new(false),
            unfocused: AtomicBool::new(false),
            dialog: AtomicBool::new(false),
            tick: AtomicU32::new(0),
            speed: AtomicU32::new(0),
            hud: AtomicBool::new(false),
            focus_pending: AtomicU64::new(0),
        }
    }
    fn now(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
    fn expected(&self) -> bool {
        self.session.load(Ordering::Relaxed)
            && (self.starting.load(Ordering::Relaxed) || self.running.load(Ordering::Relaxed))
            && !self.paused.load(Ordering::Relaxed)
            && !self.hidden.load(Ordering::Relaxed)
            && !self.zero_size.load(Ordering::Relaxed)
            && !self.unfocused.load(Ordering::Relaxed)
            && !self.dialog.load(Ordering::Relaxed)
    }
    fn threads(&self) -> Vec<Arc<Thread>> {
        let mut threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
        let live = threads
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|t| t.live.load(Ordering::Acquire))
            .collect();
        threads.retain(|t| t.strong_count() != 0);
        live
    }
    fn report(&self, threads: &[Arc<Thread>], now: u64) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "[stall] session={} starting={} running={} paused={} occluded={} zero_size={} unfocused={} dialog={} tick={} speed={} first_money_hud_delivered={} focus_pending={} startup_channel_pending=unavailable(std::mpsc)",
            self.session.load(Ordering::Relaxed),
            self.starting.load(Ordering::Relaxed),
            self.running.load(Ordering::Relaxed),
            self.paused.load(Ordering::Relaxed),
            self.hidden.load(Ordering::Relaxed),
            self.zero_size.load(Ordering::Relaxed),
            self.unfocused.load(Ordering::Relaxed),
            self.dialog.load(Ordering::Relaxed),
            self.tick.load(Ordering::Relaxed),
            self.speed.load(Ordering::Relaxed),
            self.hud.load(Ordering::Relaxed),
            self.focus_pending.load(Ordering::Relaxed)
        );
        for thread in threads {
            let last = thread.progress.load(Ordering::Acquire);
            let site = thread.site.load(Ordering::Relaxed);
            // Only &'static Site pointers are ever published, including IDLE.
            let site = unsafe { &*site };
            let _ = writeln!(
                out,
                "[stall] thread={} stage={} at {}:{} age={:.3}s monitored={}",
                thread.name,
                site.label,
                site.file,
                site.line,
                now.saturating_sub(last) as f64 / 1000.0,
                thread.monitored
            );
        }
        out
    }
}
static STATE: OnceLock<State> = OnceLock::new();
fn state() -> &'static State {
    STATE.get_or_init(State::new)
}

/// Holds the registration for precisely the thread's useful lifetime. Retired
/// city workers never trigger reports in a replacement session.
pub struct Registration;
pub fn register(name: impl Into<String>) -> Registration {
    register_thread(name.into(), true)
}
/// An expected lifetime wait appears in reports but cannot itself trigger one.
/// The supervisor joins the session thread only when that session retires.
pub fn register_waiter(name: impl Into<String>) -> Registration {
    register_thread(name.into(), false)
}
fn register_thread(name: String, monitored: bool) -> Registration {
    let state = state();
    let mut thread = Thread::new(name, state.now());
    thread.monitored = monitored;
    let thread = Arc::new(thread);
    state
        .threads
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Arc::downgrade(&thread));
    CURRENT.with(|current| {
        assert!(
            current.borrow().is_none(),
            "one stall registration per thread"
        );
        *current.borrow_mut() = Some(thread);
    });
    Registration
}
impl Drop for Registration {
    fn drop(&mut self) {
        CURRENT.with(|current| {
            if let Some(thread) = current.borrow_mut().take() {
                thread.live.store(false, Ordering::Release);
            }
        });
    }
}

/// Scoped labels restore the caller's stage and heartbeat after a wait returns.
pub struct Stage {
    previous: Option<&'static Site>,
}
pub fn enter(site: &'static Site) -> Stage {
    let previous = CURRENT.with(|current| {
        current.borrow().as_ref().map(|thread| {
            let old = thread.site.load(Ordering::Relaxed);
            thread.publish(site, state().now());
            // As in report(), all stored sites have static lifetime.
            unsafe { &*old }
        })
    });
    Stage { previous }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(site) = self.previous {
            CURRENT.with(|current| {
                if let Some(thread) = current.borrow().as_ref() {
                    thread.publish(site, state().now());
                }
            });
        }
    }
}
#[macro_export]
macro_rules! stall_stage {
    ($label:expr) => {{
        static SITE: $crate::stall::Site = $crate::stall::Site {
            label: $label,
            file: file!(),
            line: line!(),
        };
        $crate::stall::enter(&SITE)
    }};
}

#[derive(Default)]
struct Watch {
    last_report: Option<u64>,
    active_since: Option<u64>,
}
impl Watch {
    fn poll(&mut self, state: &State, now: u64) -> Option<String> {
        if !state.expected() {
            self.active_since = None;
            self.last_report = None;
            return None;
        }
        // Give all threads a fresh five seconds on resume; don't report old
        // timestamps from an intentional pause/menu/minimization.
        let since = *self.active_since.get_or_insert(now);
        if now.saturating_sub(since) <= 5_000 {
            return None;
        }
        let threads = state.threads();
        let stalled = threads
            .iter()
            .any(|t| t.monitored && now.saturating_sub(t.progress.load(Ordering::Acquire)) > 5_000);
        if !stalled {
            self.last_report = None;
            return None;
        }
        if self
            .last_report
            .is_some_and(|last| now.saturating_sub(last) < 30_000)
        {
            return None;
        }
        self.last_report = Some(now);
        Some(state.report(&threads, now))
    }
}

pub struct Watchdog {
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
/// The reporter never needs a game mutex, GPU, channel reply, or UI callback.
pub fn start() -> std::io::Result<Watchdog> {
    let state = state();
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let worker = std::thread::Builder::new()
        .name("stall-watchdog".into())
        .spawn(move || {
            let mut watch = Watch::default();
            while !stopping.load(Ordering::Relaxed) {
                if let Some(report) = watch.poll(state, state.now()) {
                    eprint!("{report}");
                }
                std::thread::park_timeout(Duration::from_millis(250));
            }
        })?;
    Ok(Watchdog {
        stop,
        worker: Some(worker),
    })
}
impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}
pub fn begin_session() {
    let s = state();
    s.session.store(true, Ordering::Relaxed);
    s.starting.store(true, Ordering::Relaxed);
    s.running.store(false, Ordering::Relaxed);
    s.paused.store(false, Ordering::Relaxed);
    s.dialog.store(false, Ordering::Relaxed);
    s.hud.store(false, Ordering::Relaxed);
    s.tick.store(0, Ordering::Relaxed);
    s.speed.store(0, Ordering::Relaxed);
}
pub fn end_session() {
    state().session.store(false, Ordering::Relaxed);
}
pub fn simulation(tick: u32, speed: u32, running: bool, paused: bool) {
    let s = state();
    s.starting.store(false, Ordering::Relaxed);
    s.tick.store(tick, Ordering::Relaxed);
    s.speed.store(speed, Ordering::Relaxed);
    s.paused.store(paused, Ordering::Relaxed);
    s.running.store(running, Ordering::Relaxed);
}
pub fn hud_delivered() {
    state().hud.store(true, Ordering::Relaxed);
}
pub fn dialog(open: bool) {
    state().dialog.store(open, Ordering::Relaxed);
}
pub fn hidden(hidden: bool) {
    state().hidden.store(hidden, Ordering::Relaxed);
}
pub fn zero_size(zero_size: bool) {
    state().zero_size.store(zero_size, Ordering::Relaxed);
}
pub fn focused(focused: bool) {
    state().unfocused.store(!focused, Ordering::Relaxed);
}
pub fn focus_pending(count: u64) {
    state().focus_pending.store(count, Ordering::Relaxed);
}

/// Instrument std channels without changing buffering, blocking or ownership.
/// Caller locations distinguish each startup/reply channel in a report.
pub trait SenderExt<T> {
    fn stall_send(
        &self,
        value: T,
        site: &'static Site,
    ) -> Result<(), std::sync::mpsc::SendError<T>>;
}
impl<T> SenderExt<T> for std::sync::mpsc::Sender<T> {
    fn stall_send(
        &self,
        value: T,
        site: &'static Site,
    ) -> Result<(), std::sync::mpsc::SendError<T>> {
        let _stage = enter(site);
        self.send(value)
    }
}
pub trait ReceiverExt<T> {
    fn stall_recv(&self, site: &'static Site) -> Result<T, std::sync::mpsc::RecvError>;
    fn stall_recv_timeout(
        &self,
        timeout: Duration,
        site: &'static Site,
    ) -> Result<T, std::sync::mpsc::RecvTimeoutError>;
}
impl<T> ReceiverExt<T> for std::sync::mpsc::Receiver<T> {
    fn stall_recv(&self, site: &'static Site) -> Result<T, std::sync::mpsc::RecvError> {
        let _stage = enter(site);
        self.recv()
    }
    fn stall_recv_timeout(
        &self,
        timeout: Duration,
        site: &'static Site,
    ) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
        let _stage = enter(site);
        self.recv_timeout(timeout)
    }
}
#[macro_export]
macro_rules! stall_site {
    ($label:expr) => {{
        static SITE: $crate::stall::Site = $crate::stall::Site {
            label: $label,
            file: file!(),
            line: line!(),
        };
        &SITE
    }};
}

/// An I/O failure that names the file it concerned. It keeps the original
/// error kind, so callers that test for `NotFound` still see it, but its
/// message reads `<path>: <cause>`: a bare "No such file or directory" tells
/// the player nothing about what is missing.
#[derive(Debug)]
struct NamedFile {
    path: std::path::PathBuf,
    source: std::io::Error,
}
impl std::fmt::Display for NamedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}
impl std::error::Error for NamedFile {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
/// Attach the file to an I/O error, once: an error that already names a file
/// is returned as it is.
pub fn name_file(path: &std::path::Path, error: std::io::Error) -> std::io::Error {
    if error.get_ref().is_some_and(|inner| inner.is::<NamedFile>()) {
        return error;
    }
    std::io::Error::new(
        error.kind(),
        NamedFile {
            path: path.to_path_buf(),
            source: error,
        },
    )
}

/// Reads a whole file. The error names `path`.
pub fn read(path: impl AsRef<std::path::Path>, site: &'static Site) -> std::io::Result<Vec<u8>> {
    let _stage = enter(site);
    let path = path.as_ref();
    std::fs::read(path).map_err(|error| name_file(path, error))
}
/// Reads a whole text file. The error names `path`.
pub fn read_to_string(
    path: impl AsRef<std::path::Path>,
    site: &'static Site,
) -> std::io::Result<String> {
    let _stage = enter(site);
    let path = path.as_ref();
    std::fs::read_to_string(path).map_err(|error| name_file(path, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    static WAIT: Site = Site {
        label: "focus prefix reply recv",
        file: "synthetic",
        line: 42,
    };
    fn fixture() -> (State, Arc<Thread>) {
        let s = State::new();
        s.session.store(true, Ordering::Relaxed);
        s.running.store(true, Ordering::Relaxed);
        let t = Arc::new(Thread::new("city-simulation".into(), 0));
        t.publish(&WAIT, 0);
        s.threads.lock().unwrap().push(Arc::downgrade(&t));
        (s, t)
    }
    #[test]
    fn stopped_heartbeat_names_thread_stage_and_throttles() {
        let (s, _t) = fixture();
        let mut w = Watch::default();
        assert!(w.poll(&s, 0).is_none());
        let report = w.poll(&s, 5_001).unwrap();
        assert!(report.contains(
            "thread=city-simulation stage=focus prefix reply recv at synthetic:42 age=5.001s"
        ));
        assert!(report.contains("tick=0 speed=0 first_money_hud_delivered=false"));
        assert!(report.lines().all(|line| line.starts_with("[stall]")));
        assert!(w.poll(&s, 35_000).is_none());
        assert!(w.poll(&s, 35_001).is_some());
    }
    #[test]
    fn advancing_heartbeats_are_silent() {
        let (s, t) = fixture();
        let mut w = Watch::default();
        for now in (0..60_000).step_by(250) {
            t.publish(&WAIT, now);
            assert!(w.poll(&s, now).is_none());
        }
    }
    #[test]
    fn pauses_menus_hidden_and_dialogs_are_silent_and_resume_has_grace() {
        let (s, _t) = fixture();
        for gate in [&s.paused, &s.hidden, &s.zero_size, &s.unfocused, &s.dialog] {
            let mut w = Watch::default();
            assert!(w.poll(&s, 0).is_none());
            gate.store(true, Ordering::Relaxed);
            assert!(w.poll(&s, 60_000).is_none());
            gate.store(false, Ordering::Relaxed);
            assert!(w.poll(&s, 60_001).is_none());
            assert!(w.poll(&s, 65_002).is_some());
        }
        s.session.store(false, Ordering::Relaxed);
        assert!(Watch::default().poll(&s, 100_000).is_none());
        s.session.store(true, Ordering::Relaxed);
        s.running.store(false, Ordering::Relaxed);
        assert!(Watch::default().poll(&s, 100_000).is_none());
    }
    #[test]
    fn real_channel_wait_publishes_stage_then_retires_registration() {
        use std::sync::mpsc;
        let (ready, announced) = mpsc::channel();
        let (release, waiting) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _registration = register("parked-test-worker");
            CURRENT.with(|current| {
                ready
                    .send(current.borrow().as_ref().unwrap().clone())
                    .unwrap()
            });
            waiting.stall_recv(&WAIT).unwrap();
        });
        let thread = announced.recv_timeout(Duration::from_secs(1)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !std::ptr::eq(thread.site.load(Ordering::Relaxed), &WAIT) {
            assert!(Instant::now() < deadline, "worker did not enter recv");
            std::thread::yield_now();
        }
        let (s, _other) = fixture();
        s.threads.lock().unwrap().push(Arc::downgrade(&thread));
        let mut watch = Watch::default();
        assert!(watch.poll(&s, 0).is_none());
        let now = thread.progress.load(Ordering::Acquire) + 5_001;
        let report = watch.poll(&s, now).unwrap();
        assert!(report.contains("thread=parked-test-worker stage=focus prefix reply recv"));
        release.send(()).unwrap();
        worker.join().unwrap();
        assert!(!thread.live.load(Ordering::Acquire));
    }
    #[test]
    fn expected_join_wait_is_listed_but_does_not_trigger_a_stall() {
        let (s, original) = fixture();
        drop(original);
        let mut waiter = Thread::new("joiner".into(), 0);
        waiter.monitored = false;
        let thread = Arc::new(waiter);
        s.threads.lock().unwrap().push(Arc::downgrade(&thread));
        let mut watch = Watch::default();
        assert!(watch.poll(&s, 0).is_none());
        assert!(watch.poll(&s, 60_000).is_none());
        assert!(s.report(&[thread], 60_000).contains("monitored=false"));
    }
    #[test]
    fn retired_threads_are_not_monitored() {
        let (s, t) = fixture();
        let mut w = Watch::default();
        w.poll(&s, 0);
        t.live.store(false, Ordering::Release);
        assert!(w.poll(&s, 10_000).is_none());
    }
    #[test]
    fn read_errors_name_the_file_and_keep_their_kind() {
        let directory = std::env::temp_dir().join(format!("stall-read-{}", std::process::id()));
        let missing = directory.join("absent.prm");
        for error in [
            read(&missing, crate::stall_site!("test read")).unwrap_err(),
            read_to_string(&missing, crate::stall_site!("test read")).unwrap_err(),
        ] {
            assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
            let text = error.to_string();
            assert!(text.starts_with(&missing.display().to_string()), "{text}");
            assert!(
                text.contains("No such file") || text.contains("cannot find"),
                "{text}"
            );
            // Naming it again changes nothing.
            assert_eq!(name_file(&missing, error).to_string(), text);
        }
    }
}
