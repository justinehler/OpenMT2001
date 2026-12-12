//! `OPENMT2001_PROFILE_PACE` adds FRAMEDIST and PHASES after FRAME/PRESENT/MENU.
//! Draw samples span Intro::draw; n counts successful presents. Intervals are
//! measured immediately after successive queue.present calls (not scanout).
//! Host samples span each worker Host::frame, including due logic ticks; this
//! runs concurrently with drawing and is not part of the draw-time sum.
//! Scene is draw CPU preparation (city/menu/UI geometry, hourly lighting and
//! materials, buffer uploads and worker-reply handling), excluding the measured
//! encode/submit/acquire/present spans. Encode spans scene/UI, dynamic copies,
//! optional resolve/FXAA and surface blit through encoder.finish; submit spans
//! only queue.submit. Acquire spans get_current_texture, including failed attempts. Present spans
//! pre_present_notify + queue.present. Missing phases print '-'. GPU completion
//! remains in the existing PRESENT line; these phases measure CPU wall time.
//! In particular acquire/present include surface pacing and GPU backpressure,
//! not GPU execution time. Host samples have their own denominator: a worker
//! may run zero or several Host::frame calls during one draw. Reports detach
//! the interval under the lock, then sort and log without blocking that worker.
//! FRAMECOST retains the last 240 draw-start-to-draw-start frames. Simulation
//! is the sum of worker calls completed in each interval (concurrent with draw).
//! Rest includes event-loop pacing and work outside Intro::draw.
use std::{
    collections::VecDeque,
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
    /// Queue submissions per draw (one encoder each).
    submits: Vec<u32>,
    presents: usize,
}
impl Window {
    fn accumulate(&mut self, mut frame: Frame, elapsed: Duration) {
        let other: Duration = frame.phases.iter().flatten().copied().sum();
        frame.phases[Phase::Scene as usize] = Some(elapsed.saturating_sub(other));
        self.draws.push(elapsed);
        self.submits.push(frame.submits);
        self.presents += usize::from(frame.presented);
        if let Some(interval) = frame.interval {
            self.intervals.push(interval);
        }
        for (samples, elapsed) in self.phases.iter_mut().zip(frame.phases) {
            if let Some(elapsed) = elapsed {
                samples.push(elapsed);
            }
        }
    }
}
#[derive(Clone, Copy)]
struct Frame {
    started: Instant,
    phases: [Option<Duration>; PHASES],
    submits: u32,
    presented: bool,
    interval: Option<Duration>,
}
#[derive(Default)]
struct State {
    windows: [Window; 2],
    frame: Option<Frame>,
    last_present: Option<Instant>,
    pending: Option<(Frame, Duration)>,
    host_elapsed: Duration,
    costs: Costs,
}
impl State {
    fn finish_pending(&mut self, now: Instant) {
        if let Some((frame, draw)) = self.pending.take() {
            self.costs.push(CostFrame::new(
                frame,
                draw,
                now.saturating_duration_since(frame.started),
                self.host_elapsed,
            ));
        }
        self.host_elapsed = Duration::ZERO;
    }
}
#[derive(Clone, Default)]
pub struct Profile(Arc<Mutex<State>>);

impl Profile {
    pub fn from_env() -> Option<Self> {
        static PROFILE: OnceLock<Option<Profile>> = OnceLock::new();
        PROFILE
            .get_or_init(|| Self::enabled(std::env::var_os("OPENMT2001_PROFILE_PACE").is_some()))
            .clone()
    }

    fn enabled(enabled: bool) -> Option<Self> {
        enabled.then(Self::default)
    }

    pub fn begin_frame(&self) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let now = Instant::now();
        state.finish_pending(now);
        state.frame = Some(Frame {
            started: now,
            phases: [None; PHASES],
            submits: 0,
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
        state.pending = Some((frame, elapsed));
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
                frame.submits += 1;
            }
        })
    }

    pub fn report(&self) {
        let (mut windows, costs) = {
            let Ok(mut state) = self.0.lock() else {
                return;
            };
            (std::mem::take(&mut state.windows), state.costs.clone())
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
            let submits = &window.submits;
            if !submits.is_empty() {
                eprintln!(
                    "SUBMITS {label} per_draw mean={:.2} p95={} max={}",
                    submits.iter().map(|&n| f64::from(n)).sum::<f64>() / submits.len() as f64,
                    {
                        let mut sorted = submits.clone();
                        sorted.sort_unstable();
                        sorted[(sorted.len() * 95).div_ceil(100) - 1]
                    },
                    submits.iter().max().copied().unwrap_or(0),
                );
            }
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
        }
        costs.report();
    }

    /// Flush the final, possibly partial, frame on normal or error exit.
    pub fn finish(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.finish_pending(Instant::now());
        }
        self.report();
    }
}

pub struct HostSample<'a>(&'a Profile, Instant);
impl Drop for HostSample<'_> {
    fn drop(&mut self) {
        let elapsed = self.1.elapsed();
        if let Ok(mut state) = self.0.0.lock() {
            state.windows[1].phases[Phase::Host as usize].push(elapsed);
            state.host_elapsed += elapsed;
        }
    }
}

const COST_WINDOW: usize = 240;
const COST_NAMES: [&str; 9] = [
    "simulation",
    "scene",
    "encode",
    "submit",
    "acquire",
    "present",
    "rest",
    "draw",
    "frame",
];
#[derive(Clone)]
struct CostFrame {
    times: [Duration; COST_NAMES.len()],
    presented: bool,
}
impl CostFrame {
    fn new(frame: Frame, draw: Duration, interval: Duration, host: Duration) -> Self {
        let mut times = [Duration::ZERO; COST_NAMES.len()];
        for (time, phase) in times[..PHASES].iter_mut().zip(frame.phases) {
            *time = phase.unwrap_or_default();
        }
        let render: Duration = times[2..PHASES].iter().copied().sum();
        times[0] = host;
        times[1] = draw.saturating_sub(render);
        times[6] = interval.saturating_sub(draw);
        times[7] = draw;
        times[8] = interval;
        Self {
            times,
            presented: frame.presented,
        }
    }
}
#[derive(Clone, Default)]
struct Costs(VecDeque<CostFrame>);
impl Costs {
    fn push(&mut self, frame: CostFrame) {
        if self.0.capacity() == 0 {
            self.0.reserve(COST_WINDOW);
        }
        if self.0.len() == COST_WINDOW {
            self.0.pop_front();
        }
        self.0.push_back(frame);
    }

    fn fps(&self) -> f64 {
        let seconds: f64 = self
            .0
            .iter()
            .map(|frame| frame.times[8].as_secs_f64())
            .sum();
        if seconds == 0. {
            0.
        } else {
            self.0.iter().filter(|frame| frame.presented).count() as f64 / seconds
        }
    }

    fn report(&self) {
        if self.0.is_empty() {
            return;
        }
        let fields: Vec<_> = COST_NAMES
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let mut samples: Vec<_> = self.0.iter().map(|frame| frame.times[index]).collect();
                let d = Distribution::new(&mut samples);
                format!(
                    "{name}={:.2}/{:.2}/{:.2}/{:.2}/{:.2}ms",
                    d.mean, d.p50, d.p95, d.p99, d.max
                )
            })
            .collect();
        eprintln!(
            "FRAMECOST n={} fps={:.1} {}",
            self.0.len(),
            self.fps(),
            fields.join(" ")
        );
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

    fn invented_frame(presented: bool) -> Frame {
        Frame {
            started: Instant::now(),
            phases: [
                None,
                None,
                Some(Duration::from_millis(3)),
                Some(Duration::from_millis(2)),
                Some(Duration::from_millis(4)),
                Some(Duration::from_millis(1)),
            ],
            submits: 0,
            presented,
            interval: None,
        }
    }

    #[test]
    fn rolling_costs_sum_render_costs_but_keep_concurrent_simulation_separate() {
        let ms = Duration::from_millis;
        let frame = CostFrame::new(invented_frame(true), ms(16), ms(20), ms(7));
        assert_eq!(
            frame.times,
            [
                ms(7),
                ms(6),
                ms(3),
                ms(2),
                ms(4),
                ms(1),
                ms(4),
                ms(16),
                ms(20)
            ]
        );
        assert_eq!(frame.times[1..=6].iter().copied().sum::<Duration>(), ms(20));
        let mut costs = Costs::default();
        costs.push(frame);
        costs.push(CostFrame::new(
            invented_frame(false),
            ms(16),
            ms(30),
            Duration::ZERO,
        ));
        assert_eq!(costs.fps(), 20.);
        assert_eq!(Costs::default().fps(), 0.);
    }

    #[test]
    fn rolling_window_wrap_keeps_only_the_newest_frames_and_exact_statistics() {
        let mut costs = Costs::default();
        assert_eq!(costs.0.capacity(), 0);
        for value in 1..=COST_WINDOW + 3 {
            costs.push(CostFrame::new(
                invented_frame(true),
                Duration::ZERO,
                Duration::from_millis(value as u64),
                Duration::ZERO,
            ));
        }
        assert_eq!(costs.0.len(), COST_WINDOW);
        assert_eq!(costs.0.front().unwrap().times[8], Duration::from_millis(4));
        assert_eq!(costs.0.back().unwrap().times[8], Duration::from_millis(243));
        let mut samples: Vec<_> = costs.0.iter().map(|frame| frame.times[8]).collect();
        let d = Distribution::new(&mut samples);
        assert_eq!(
            (d.mean, d.p50, d.p95, d.p99, d.max),
            (123.5, 123., 231., 241., 243.)
        );
        let capacity = costs.0.capacity();
        costs.push(CostFrame::new(
            invented_frame(false),
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        ));
        assert_eq!(costs.0.capacity(), capacity);
    }

    #[test]
    fn frame_boundary_accumulates_worker_calls_including_zero_tick_frames() {
        let mut state = State::default();
        let ms = Duration::from_millis;
        let frame = invented_frame(true);
        state.pending = Some((frame, ms(16)));
        state.host_elapsed += ms(2);
        state.host_elapsed += ms(5);
        state.finish_pending(frame.started + ms(20));
        assert_eq!(state.costs.0[0].times[0], ms(7));
        assert_eq!(state.host_elapsed, Duration::ZERO);
        state.pending = Some((frame, ms(16)));
        state.finish_pending(frame.started + ms(25));
        assert_eq!(state.costs.0[1].times[0], Duration::ZERO);
        state.finish_pending(frame.started + ms(30));
        assert_eq!(state.costs.0.len(), 2);
    }

    #[test]
    fn exit_flushes_the_last_frame_and_reports_keep_the_rolling_history() {
        let profile = Profile::default();
        profile.begin_frame();
        profile.end_frame(true);
        profile.finish();
        {
            let state = profile.0.lock().unwrap();
            assert!(state.pending.is_none());
            assert_eq!(state.costs.0.len(), 1);
            assert!(state.costs.0[0].times[8] >= state.costs.0[0].times[7]);
        }
        profile.finish();
        assert_eq!(profile.0.lock().unwrap().costs.0.len(), 1);
    }

    #[test]
    fn disabled_profile_has_no_allocated_state_or_sampling_work() {
        // enabled(false) returns None before constructing the Arc, mutex, rings
        // or clocks. The real loop uses these same lazy Option guards.
        let profile = Profile::enabled(false);
        assert!(profile.is_none());
        let sample = profile
            .as_ref()
            .map(|_| -> Instant { panic!("disabled clock read") });
        assert!(sample.is_none());
        if let Some(profile) = profile {
            profile.begin_frame();
            panic!("disabled profiler ran");
        }
    }

    #[test]
    fn accumulator_keeps_draw_costs_disjoint_and_host_samples_independent() {
        let profile = Profile::default();
        let ms = Duration::from_millis;
        let frame = |presented, interval| Frame {
            started: Instant::now(),
            phases: [
                None,
                None,
                Some(ms(3)),
                Some(ms(2)),
                Some(ms(4)),
                Some(ms(1)),
            ],
            submits: 0,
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
