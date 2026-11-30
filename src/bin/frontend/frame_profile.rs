//! `OPENMT2001_PROFILE_PACE` adds FRAMEDIST and PHASES after FRAME/PRESENT/MENU.
//! Draw samples span Intro::draw; n counts successful presents. Intervals are
//! measured immediately after successive queue.present calls (not scanout).
//! Host samples span each worker Host::frame, including due logic ticks; this
//! runs concurrently with drawing and is not part of the draw-time sum.
//! Scene is draw CPU preparation (city/menu/UI geometry, hourly lighting and
//! materials, buffer uploads and worker-reply handling), excluding the measured
//! encode/submit/acquire/present spans. Encode spans Renderer::submit and the
//! surface blit through encoder.finish; submit spans only queue.submit. Acquire
//! spans get_current_texture, including failed attempts. Present spans
//! pre_present_notify + queue.present. Missing phases print '-'. GPU completion
//! remains in the existing PRESENT line; these phases measure CPU wall time.
//! In particular acquire/present include surface pacing and GPU backpressure,
//! not GPU execution time. Host samples have their own denominator: a worker
//! may run zero or several Host::frame calls during one draw. Reports detach
//! the interval under the lock, then sort and log without blocking that worker.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Phase {
    Host,
    Scene,
    Encode,
    Submit,
    Acquire,
    Present,
}
const PHASES: usize = 6;

#[derive(Default)]
struct Window {
    draws: Vec<Duration>,
    intervals: Vec<Duration>,
    phases: [Vec<Duration>; PHASES],
    presents: usize,
    scene_stages: BTreeMap<&'static str, Vec<Duration>>,
}
impl Window {
    fn accumulate(&mut self, mut frame: Frame, elapsed: Duration) {
        let other: Duration = frame.phases.iter().flatten().copied().sum();
        frame.phases[Phase::Scene as usize] = Some(elapsed.saturating_sub(other));
        self.draws.push(elapsed);
        self.presents += usize::from(frame.presented);
        if let Some(interval) = frame.interval {
            self.intervals.push(interval);
        }
        for (label, elapsed) in frame.scene_stages {
            self.scene_stages.entry(label).or_default().push(elapsed);
        }
        for (samples, elapsed) in self.phases.iter_mut().zip(frame.phases) {
            if let Some(elapsed) = elapsed {
                samples.push(elapsed);
            }
        }
    }
}
struct Frame {
    scene_stages: BTreeMap<&'static str, Duration>,
    started: Instant,
    phases: [Option<Duration>; PHASES],
    presented: bool,
    interval: Option<Duration>,
}
impl Frame {
    fn record_scene_stage(
        &mut self,
        label: &'static str,
        elapsed: Duration,
        prior_excluded: Duration,
    ) -> Duration {
        let excluded: Duration = self.phases.iter().flatten().copied().sum();
        *self.scene_stages.entry(label).or_default() +=
            elapsed.saturating_sub(excluded.saturating_sub(prior_excluded));
        excluded
    }
}

#[derive(Default)]
struct State {
    windows: [Window; 2],
    frame: Option<Frame>,
    last_present: Option<Instant>,
}
#[derive(Clone, Default)]
pub struct Profile(Arc<Mutex<State>>);

impl Profile {
    pub fn from_env() -> Option<Self> {
        static PROFILE: OnceLock<Option<Profile>> = OnceLock::new();
        PROFILE
            .get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").map(|_| Self::default()))
            .clone()
    }

    pub fn begin_frame(&self) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        state.frame = Some(Frame {
            scene_stages: BTreeMap::new(),
            started: Instant::now(),
            phases: [None; PHASES],
            presented: false,
            interval: None,
        });
    }

    pub fn end_frame(&self, city: bool) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let Some(frame) = state.frame.take() else {
            return;
        };
        let elapsed = frame.started.elapsed();
        // Loading or retiring an inspection can change the path during draw.
        state.windows[usize::from(city)].accumulate(frame, elapsed);
    }

    pub fn record(&self, phase: Phase, elapsed: Duration) {
        if let Ok(mut state) = self.0.lock()
            && let Some(frame) = &mut state.frame
        {
            *frame.phases[phase as usize].get_or_insert(Duration::ZERO) += elapsed;
        }
    }

    pub fn presented(&self, now: Instant) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let last = state.last_present.replace(now);
        if let Some(frame) = &mut state.frame {
            frame.presented = true;
            frame.interval = last.map(|last| now - last);
        }
    }

    pub fn host(&self) -> HostSample<'_> {
        HostSample(self, Instant::now())
    }

    pub fn renderer_hook(&self) -> openmt2001::render::SubmissionProfile {
        let profile = self.clone();
        Arc::new(move |encode, submit| {
            if let Ok(mut state) = profile.0.lock()
                && let Some(frame) = &mut state.frame
            {
                *frame.phases[Phase::Encode as usize].get_or_insert(Duration::ZERO) += encode;
                *frame.phases[Phase::Submit as usize].get_or_insert(Duration::ZERO) += submit;
            }
        })
    }

    pub fn report(&self) {
        let mut windows = {
            let Ok(mut state) = self.0.lock() else {
                return;
            };
            std::mem::take(&mut state.windows)
        };
        for (index, window) in windows.iter_mut().enumerate() {
            if window.draws.is_empty() && window.phases.iter().all(Vec::is_empty) {
                continue;
            }
            let label = if index == 1 { "city" } else { "intro/menu" };
            let draw = Distribution::new(&mut window.draws);
            let interval = Distribution::new(&mut window.intervals);
            eprintln!(
                "FRAMEDIST {label} n={} draw_n={} draw_mean={:.2}ms draw_p50={:.2}ms draw_p95={:.2}ms draw_p99={:.2}ms interval_p50={:.2}ms interval_p95={:.2}ms interval_p99={:.2}ms interval_max={:.2}ms",
                window.presents,
                window.draws.len(),
                draw.mean,
                draw.p50,
                draw.p95,
                draw.p99,
                interval.p50,
                interval.p95,
                interval.p99,
                interval.max,
            );
            let phases: Vec<_> = window
                .phases
                .iter_mut()
                .map(|samples| {
                    if samples.is_empty() {
                        "-".to_owned()
                    } else {
                        let d = Distribution::new(samples);
                        format!("{:.2}/{:.2}/{:.2}ms", d.mean, d.p95, d.p99)
                    }
                })
                .collect();
            eprintln!(
                "PHASES {label} host={} scene={} encode={} submit={} acquire={} present={} host_n={}",
                phases[0],
                phases[1],
                phases[2],
                phases[3],
                phases[4],
                phases[5],
                window.phases[Phase::Host as usize].len(),
            );
            for (stage, samples) in &window.scene_stages {
                let elapsed: Duration = samples.iter().copied().sum();
                eprintln!(
                    "SCENESTAGE {label} stage={stage} draw_n={} observed_n={} mean={:.3}ms",
                    window.draws.len(),
                    samples.len(),
                    elapsed.as_secs_f64() * 1000. / window.draws.len().max(1) as f64
                );
            }
        }
    }
}

/// Consecutive main_* stages partition draw preparation. Nested stage labels
/// diagnose their parent separately; they are not added to the main partition.
/// Renderer encode/submit and surface acquire/present are excluded from every
/// stage, exactly as they are excluded from PHASES scene.
pub struct SceneStages<'a> {
    profile: Option<&'a Profile>,
    label: &'static str,
    started: Option<Instant>,
    excluded: Duration,
}
impl<'a> SceneStages<'a> {
    pub fn new(profile: Option<&'a Profile>, label: &'static str) -> Self {
        let excluded = profile
            .and_then(|profile| profile.0.lock().ok())
            .and_then(|state| {
                state
                    .frame
                    .as_ref()
                    .map(|frame| frame.phases.iter().flatten().copied().sum())
            })
            .unwrap_or_default();
        Self {
            profile,
            label,
            started: profile.map(|_| Instant::now()),
            excluded,
        }
    }
    pub fn next(&mut self, label: &'static str) {
        let (Some(profile), Some(started)) = (self.profile, self.started) else {
            return;
        };
        let now = Instant::now();
        if let Ok(mut state) = profile.0.lock()
            && let Some(frame) = &mut state.frame
        {
            self.excluded = frame.record_scene_stage(
                self.label,
                now.saturating_duration_since(started),
                self.excluded,
            );
        }
        self.started = Some(now);
        self.label = label;
    }
}
impl Drop for SceneStages<'_> {
    fn drop(&mut self) {
        self.next("");
    }
}

pub struct HostSample<'a>(&'a Profile, Instant);
impl Drop for HostSample<'_> {
    fn drop(&mut self) {
        let elapsed = self.1.elapsed();
        if let Ok(mut state) = self.0.0.lock() {
            state.windows[1].phases[Phase::Host as usize].push(elapsed);
        }
    }
}

/// Nearest rank of a sorted sample: ceil(n * percentile / 100), indexed from 1.
fn percentile(sorted: &[Duration], percentile: usize) -> Duration {
    assert!((1..=100).contains(&percentile));
    if sorted.is_empty() {
        Duration::ZERO
    } else {
        sorted[(sorted.len() * percentile).div_ceil(100) - 1]
    }
}
struct Distribution {
    mean: f64,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
}
impl Distribution {
    fn new(samples: &mut [Duration]) -> Self {
        samples.sort_unstable();
        let ms = |duration: Duration| duration.as_secs_f64() * 1000.;
        Self {
            mean: ms(samples.iter().copied().sum()) / samples.len().max(1) as f64,
            p50: ms(percentile(samples, 50)),
            p95: ms(percentile(samples, 95)),
            p99: ms(percentile(samples, 99)),
            max: ms(samples.last().copied().unwrap_or_default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulator_keeps_draw_costs_disjoint_and_host_samples_independent() {
        let profile = Profile::default();
        let ms = Duration::from_millis;
        let frame = |presented, interval| Frame {
            scene_stages: BTreeMap::new(),
            started: Instant::now(),
            phases: [
                None,
                None,
                Some(ms(3)),
                Some(ms(2)),
                Some(ms(4)),
                Some(ms(1)),
            ],
            presented,
            interval,
        };
        {
            let mut state = profile.0.lock().unwrap();
            let city = &mut state.windows[1];
            city.accumulate(frame(true, Some(ms(17))), ms(16));
            city.accumulate(frame(false, None), ms(20));
            // The simulation runs on its own worker, independently of presents.
            city.phases[Phase::Host as usize].extend([ms(2), ms(4), ms(6)]);
            assert_eq!(city.presents, 1);
            assert_eq!(city.draws, [ms(16), ms(20)]);
            assert_eq!(city.intervals, [ms(17)]);
            assert_eq!(city.phases[Phase::Scene as usize], [ms(6), ms(10)]);
            for i in 0..2 {
                let draw_sum: Duration = city.phases[1..].iter().map(|p| p[i]).sum();
                assert_eq!(draw_sum, city.draws[i]);
            }
            assert_eq!(Distribution::new(&mut city.draws).mean, 18.);
            assert_eq!(Distribution::new(&mut city.phases[0]).mean, 4.);
        }
        profile.report();
        // A new interval must not inherit samples or an unfinished draw.
        let state = profile.0.lock().unwrap();
        assert!(state.frame.is_none());
        for window in &state.windows {
            assert!(window.draws.is_empty());
            assert!(window.intervals.is_empty());
            assert!(window.phases.iter().all(Vec::is_empty));
            assert_eq!(window.presents, 0);
        }
    }

    #[test]
    fn scene_stages_exclude_renderer_work_and_keep_nested_labels_separate() {
        let ms = Duration::from_millis;
        let mut frame = Frame {
            scene_stages: BTreeMap::new(),
            started: Instant::now(),
            phases: [
                None,
                None,
                Some(ms(3)),
                Some(ms(2)),
                Some(ms(4)),
                Some(ms(1)),
            ],
            presented: false,
            interval: None,
        };
        assert_eq!(
            frame.record_scene_stage("main_session", ms(25), ms(2)),
            ms(10)
        );
        assert_eq!(frame.scene_stages["main_session"], ms(17));
        assert_eq!(
            frame.record_scene_stage("session_uploads", ms(12), ms(6)),
            ms(10)
        );
        assert_eq!(frame.scene_stages["session_uploads"], ms(8));
        frame.phases[Phase::Encode as usize] = Some(ms(8));
        assert_eq!(frame.record_scene_stage("main_ui", ms(9), ms(10)), ms(15));
        assert_eq!(frame.scene_stages["main_ui"], ms(4));
        let mut window = Window::default();
        window.accumulate(frame, ms(40));
        assert_eq!(window.scene_stages["main_session"], [ms(17)]);
        assert_eq!(window.scene_stages["session_uploads"], [ms(8)]);
        assert_eq!(window.phases[Phase::Scene as usize], [ms(25)]);
    }

    #[test]
    fn nearest_rank_percentiles_cover_empty_single_even_and_tails() {
        assert_eq!(percentile(&[], 99), Duration::ZERO);
        let single = [Duration::from_nanos(7)];
        for p in [1, 50, 95, 99, 100] {
            assert_eq!(percentile(&single, p), single[0]);
        }
        let samples: Vec<_> = (1..=100).map(Duration::from_millis).collect();
        for p in [1, 50, 95, 99, 100] {
            assert_eq!(percentile(&samples, p), Duration::from_millis(p as u64));
        }
        assert_eq!(percentile(&samples[..4], 50), samples[1]);
        assert_eq!(percentile(&samples[..3], 50), samples[1]);
        assert_eq!(percentile(&samples[..3], 95), samples[2]);
    }

    #[test]
    fn phases_sum_per_draw_and_absent_phases_stay_empty() {
        let profile = Profile::default();
        profile.begin_frame();
        profile.record(Phase::Encode, Duration::from_nanos(2));
        profile.record(Phase::Encode, Duration::from_nanos(3));
        let now = Instant::now();
        profile.presented(now);
        profile.end_frame(false);
        {
            let state = profile.0.lock().unwrap();
            let menu = &state.windows[0];
            assert_eq!(
                menu.phases[Phase::Encode as usize],
                [Duration::from_nanos(5)]
            );
            assert!(menu.phases[Phase::Host as usize].is_empty());
            assert!(menu.phases[Phase::Submit as usize].is_empty());
            assert!(menu.intervals.is_empty());
        }
        profile.report();
        profile.begin_frame();
        profile.presented(now + Duration::from_millis(17));
        profile.end_frame(true);
        drop(profile.host());
        let state = profile.0.lock().unwrap();
        let menu = &state.windows[0];
        assert!(menu.draws.is_empty());
        let city = &state.windows[1];
        assert_eq!(city.presents, 1);
        assert_eq!(city.intervals, [Duration::from_millis(17)]);
        assert_eq!(city.phases[Phase::Host as usize].len(), 1);
        assert!(city.phases[Phase::Encode as usize].is_empty());
        assert!(city.phases[Phase::Submit as usize].is_empty());
    }
}
