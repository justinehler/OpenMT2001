//! Opt-in Smooth Animations: a visual-only sub-tick clock plus the pose math that
//! lets the 25 Hz city animations (pedestrians, selection corners, the ownership
//! arrow, trains and aircraft) move at the display rate.
//!
//! Nothing here reads or writes simulation state. The clock only watches the
//! freshest observed logic tick and the wall time at which it changed, and the
//! blend helpers only mix two already-published poses. With the setting off the
//! clock never leaves its idle state and every consumer keeps its exact
//! whole-tick behaviour, so the Original preset stays bit-identical.
use std::time::{Duration, Instant};

/// The logic timer fires every 40 ms (25 Hz) at every game speed. Faster speeds
/// run more ticks per firing, not more firings, so wall time per snapshot stays
/// constant while the tick counter advances in bigger bursts.
pub const LOGIC_PERIOD: Duration = Duration::from_millis(40);
/// Largest forward tick advance still treated as ordinary play. Anything bigger
/// (a load, a rewind, a counter wrap) restarts the clock instead of gliding.
pub const MAX_CONTINUOUS_SPAN: u32 = 64;
/// A resident never walks further than this per logic tick; a larger jump is a
/// teleport (entering or leaving a building, a respawn) and snaps.
pub const RESIDENT_STEP_PER_TICK: f32 = 3.;
/// Same guard for trains, aircraft and boats, which move faster than residents.
pub const TRANSPORT_STEP_PER_TICK: f32 = 12.;
/// Largest per-tick change of any rotation-matrix element before a transport
/// pose is treated as a different object and snaps instead of blending.
pub const TRANSPORT_TURN_PER_TICK: f32 = 0.35;

/// What one frame of the sub-tick clock says about the actor layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Fraction of the way from the previous snapshot to the current one.
    pub alpha: f32,
    /// True when `alpha` differs from the previous frame's, so the actor draws
    /// need rebuilding. A paused world holds `alpha` and reports `false`.
    pub changed: bool,
}

/// Visual-only fractional tick clock. See the module documentation.
#[derive(Debug, Default)]
pub struct Smooth {
    enabled: bool,
    tick: Option<u32>,
    previous: u32,
    /// Estimated start of the current snapshot interval.
    origin: Option<Instant>,
    paused: bool,
    /// Fraction latched when play stopped, held until it resumes.
    frozen: f32,
    reported: Option<u32>,
}

impl Smooth {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Turning the mode off (or back on) restarts the clock from scratch.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            *self = Self {
                enabled,
                ..Self::default()
            };
        }
    }

    /// Ticks the current snapshot is ahead of the previous one (zero until a
    /// second tick has been observed).
    pub fn span(&self) -> u32 {
        self.tick.map_or(0, |tick| tick.wrapping_sub(self.previous))
    }

    fn raw_alpha(&self, now: Instant) -> f32 {
        let Some(origin) = self.origin else {
            return 1.;
        };
        if self.span() == 0 {
            return 1.;
        }
        let elapsed = now.saturating_duration_since(origin);
        (elapsed.as_secs_f32() / LOGIC_PERIOD.as_secs_f32()).clamp(0., 1.)
    }

    /// Sub-tick fraction at `now`: clamped to `0..=1`, frozen while paused.
    pub fn alpha(&self, now: Instant) -> f32 {
        if !self.enabled {
            return 1.;
        }
        if self.paused {
            return self.frozen;
        }
        self.raw_alpha(now)
    }

    /// A snapshot (or logic tick) `tick` was observed at `now`. Observing the
    /// tick already held changes nothing, so several layers may report the same
    /// snapshot. Ignored while the mode is off.
    pub fn observe(&mut self, tick: u32, now: Instant) {
        if !self.enabled {
            return;
        }
        match self.tick {
            None => self.restart(tick, now),
            Some(last) if last == tick => {}
            Some(last) => {
                let advance = tick.wrapping_sub(last) as i32;
                if self.paused || advance <= 0 || advance as u32 > MAX_CONTINUOUS_SPAN {
                    self.restart(tick, now);
                } else {
                    self.previous = last;
                    self.tick = Some(tick);
                    // Keep the snapshot comb continuous across arrivals, but
                    // never claim a snapshot started after it arrived or more
                    // than one period before: that absorbs frame-rate jitter
                    // (60 Hz frames see 40 ms ticks at 33/50 ms spacing).
                    let origin = self.origin.unwrap_or(now) + LOGIC_PERIOD;
                    let earliest = now.checked_sub(LOGIC_PERIOD).unwrap_or(now);
                    self.origin = Some(origin.clamp(earliest, now));
                }
            }
        }
    }

    /// Advance the clock once per frame. `running` is false while the world is
    /// paused or not live. Returns `None` when the mode is off.
    pub fn frame(&mut self, running: bool, now: Instant) -> Option<Frame> {
        if !self.enabled {
            return None;
        }
        match (self.paused, !running) {
            (false, true) => {
                self.frozen = self.raw_alpha(now);
                self.paused = true;
            }
            (true, false) => {
                // Resume exactly where the pause stopped so nothing jumps.
                self.paused = false;
                let held = LOGIC_PERIOD.mul_f32(self.frozen);
                self.origin = Some(now.checked_sub(held).unwrap_or(now));
            }
            _ => {}
        }
        let alpha = self.alpha(now);
        let bits = alpha.to_bits();
        let changed = self.reported != Some(bits);
        self.reported = Some(bits);
        Some(Frame { alpha, changed })
    }

    /// `observe` then `frame`, for a clock fed straight from the logic tick.
    pub fn track(&mut self, tick: u32, running: bool, now: Instant) -> Option<Frame> {
        self.observe(tick, now);
        self.frame(running, now)
    }

    fn restart(&mut self, tick: u32, now: Instant) {
        self.tick = Some(tick);
        self.previous = tick;
        self.origin = Some(now);
        self.frozen = if self.paused { 1. } else { 0. };
    }

    /// Continuous animation tick for the 32-frame pulses: the previous snapshot's
    /// tick advanced by `alpha` of the ticks the current snapshot is ahead. Equal
    /// to `fallback` (the whole logic tick) whenever the mode is off, idle, or the
    /// clock has not yet seen `fallback`.
    pub fn pulse_tick(&self, fallback: u32, now: Instant) -> f64 {
        match self.tick {
            Some(tick) if self.enabled && tick == fallback && self.span() > 0 => {
                f64::from(self.previous) + f64::from(self.alpha(now)) * f64::from(self.span())
            }
            _ => f64::from(fallback),
        }
    }
}

/// `from` to `to` by `t`, exact at both ends (a whole-tick clock reproduces the
/// published value bit for bit).
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    if t <= 0. {
        from
    } else if t >= 1. {
        to
    } else {
        from * (1. - t) + to * t
    }
}

/// Signed shortest turn in degrees from `from` to `to`, in `-180..=180`.
pub fn shortest_turn(from: f32, to: f32) -> f32 {
    let turn = (to - from) % 360.;
    if turn > 180. {
        turn - 360.
    } else if turn < -180. {
        turn + 360.
    } else {
        turn
    }
}

/// Blend two angles in degrees along the shortest arc, exact at both ends.
pub fn lerp_angle(from: f32, to: f32, t: f32) -> f32 {
    if t <= 0. {
        from
    } else if t >= 1. {
        to
    } else {
        from + shortest_turn(from, to) * t
    }
}

/// Whether two positions are close enough to be one continuous step of an
/// actor that moves at most `step_per_tick` world units per logic tick.
pub fn is_continuous_step(from: [f32; 3], to: [f32; 3], span: u32, step_per_tick: f32) -> bool {
    let limit = step_per_tick * span.max(1) as f32;
    let squared: f32 = (0..3).map(|axis| (to[axis] - from[axis]).powi(2)).sum();
    squared.is_finite() && squared <= limit * limit
}

/// An actor layer whose draws can blend its previous and current snapshot poses
/// (the resident and the train/aircraft/boat layers).
pub trait Blended {
    /// Logic tick the layer's snapshot was taken at.
    fn tick(&self) -> u32;
    /// Keep `previous`'s poses to blend from; see the layer's own documentation.
    fn retain_motion(&mut self, previous: &Self);
    /// Set the blend fraction; true when the draws must be rebuilt.
    fn set_blend(&mut self, alpha: f32) -> bool;
    /// Drop retained motion; true when the draws showed a blend.
    fn clear_motion(&mut self) -> bool;
}

/// A replacement layer `next` is about to take over from `previous`. While the
/// mode is on, pair their poses, tell `clock` about the new snapshot and start
/// the blend at the clock's current fraction, so the very first draw of `next`
/// continues from `previous` instead of snapping to the exact snapshot. With
/// the mode off, or no layer to replace, nothing changes.
///
/// Every layer needs a clock of its own: a clock restarts its fraction at zero
/// whenever it sees a newer tick, and a layer that has not yet received that
/// tick would be pulled back to its previous snapshot.
pub fn carry_motion<L: Blended>(
    next: &mut L,
    previous: Option<&L>,
    clock: &mut Smooth,
    now: Instant,
) {
    let Some(previous) = previous else {
        return;
    };
    if !clock.enabled() {
        return;
    }
    next.retain_motion(previous);
    clock.observe(next.tick(), now);
    next.set_blend(clock.alpha(now));
}

/// Advance `layer`'s own `clock` one frame and apply its fraction. Returns
/// whether the layer's draws must be rebuilt. Turned off, the exact snapshot is
/// shown again.
pub fn blend_frame<L: Blended>(
    layer: Option<&mut L>,
    clock: &mut Smooth,
    running: bool,
    now: Instant,
) -> bool {
    match clock.frame(running, now) {
        Some(frame) => layer.is_some_and(|layer| layer.set_blend(frame.alpha)),
        None => layer.is_some_and(Blended::clear_motion),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(base: Instant, millis: u64) -> Instant {
        base + Duration::from_millis(millis)
    }

    fn enabled_clock() -> (Smooth, Instant) {
        let mut clock = Smooth::default();
        clock.set_enabled(true);
        (clock, Instant::now())
    }

    #[test]
    fn disabled_clock_stays_idle_and_reports_whole_ticks() {
        let mut clock = Smooth::default();
        let base = Instant::now();
        assert_eq!(clock.track(100, true, base), None);
        assert_eq!(clock.track(101, true, ms(base, 40)), None);
        assert_eq!(clock.alpha(ms(base, 20)), 1.);
        assert_eq!(clock.span(), 0);
        assert_eq!(clock.pulse_tick(101, ms(base, 20)), 101.);
    }

    #[test]
    fn alpha_rises_across_one_logic_period_and_clamps() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, true, ms(base, 40));
        let at = |millis: u64| clock.alpha(ms(base, 40 + millis));
        assert_eq!(at(0), 0.);
        assert!((at(20) - 0.5).abs() < 1e-6);
        assert!((at(10) - 0.25).abs() < 1e-6);
        assert_eq!(at(40), 1.);
        assert_eq!(at(400), 1.);
        // Before the first interval has anything to blend, show the snapshot.
        let (mut fresh, base) = enabled_clock();
        let frame = fresh.track(7, true, base).unwrap();
        assert_eq!(frame.alpha, 1.);
    }

    #[test]
    fn faster_game_speed_widens_the_tick_span_not_the_wall_period() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        // 4x: four ticks run in one 40 ms firing.
        clock.track(104, true, ms(base, 40));
        assert_eq!(clock.span(), 4);
        assert!((clock.alpha(ms(base, 60)) - 0.5).abs() < 1e-6);
        // The pulse clock moves four whole ticks across that same period.
        assert_eq!(clock.pulse_tick(104, ms(base, 40)), 100.);
        assert!((clock.pulse_tick(104, ms(base, 60)) - 102.).abs() < 1e-9);
        assert_eq!(clock.pulse_tick(104, ms(base, 80)), 104.);
        // 16x turbo: sixteen ticks per firing.
        clock.track(120, true, ms(base, 80));
        assert_eq!(clock.span(), 16);
    }

    #[test]
    fn paused_world_freezes_alpha_and_resumes_without_a_jump() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, true, ms(base, 40));
        // Pause 10 ms into the interval (alpha 0.25).
        let paused = clock.track(101, false, ms(base, 50)).unwrap();
        assert!((paused.alpha - 0.25).abs() < 1e-6);
        // However long it stays paused, alpha holds and nothing rebuilds.
        let held = clock.track(101, false, ms(base, 5_000)).unwrap();
        assert_eq!(held.alpha, paused.alpha);
        assert!(!held.changed);
        assert_eq!(clock.alpha(ms(base, 9_000)), paused.alpha);
        // Resuming continues from the same fraction, then advances normally.
        let resumed = clock.track(101, true, ms(base, 6_000)).unwrap();
        assert!((resumed.alpha - 0.25).abs() < 1e-6);
        assert!((clock.alpha(ms(base, 6_020)) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn a_tick_advancing_while_paused_shows_that_snapshot_unblended() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, false, ms(base, 20));
        let frame = clock.track(103, false, ms(base, 30)).unwrap();
        assert_eq!(clock.span(), 0);
        assert_eq!(frame.alpha, 1.);
    }

    #[test]
    fn jumps_and_rewinds_restart_instead_of_gliding() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, true, ms(base, 40));
        assert_eq!(clock.span(), 1);
        // A load or rewind restarts at the new tick with nothing to blend.
        clock.track(40, true, ms(base, 80));
        assert_eq!(clock.span(), 0);
        assert_eq!(clock.alpha(ms(base, 90)), 1.);
        // So does an implausibly large forward jump.
        clock.track(40 + MAX_CONTINUOUS_SPAN + 1, true, ms(base, 120));
        assert_eq!(clock.span(), 0);
        // The u32 counter wrapping forward is still an ordinary one-tick step.
        let (mut wrap, base) = enabled_clock();
        wrap.track(u32::MAX, true, base);
        wrap.track(0, true, ms(base, 40));
        assert_eq!(wrap.span(), 1);
    }

    #[test]
    fn frame_rate_jitter_never_moves_the_blend_backwards() {
        // A 60 Hz display sees the 40 ms firings at alternating 33/50 ms spacing.
        let (mut clock, base) = enabled_clock();
        let mut tick = 100;
        let mut sees_tick_at = 0.;
        clock.track(tick, true, base);
        let mut last_position = 0.;
        let mut regressions = 0;
        let mut stalls = 0;
        for frame in 1..=240u64 {
            let now = ms(base, frame * 100 / 6);
            let fired = (frame * 100 / 6) as f64 / 40.;
            if fired.floor() > sees_tick_at {
                sees_tick_at = fired.floor();
                tick += 1;
            }
            let state = clock.track(tick, true, now).unwrap();
            // Position along the chain of snapshots (previous + alpha).
            let position = f64::from(tick - 1) + f64::from(state.alpha);
            if position + 1e-6 < last_position {
                regressions += 1;
            }
            if (position - last_position).abs() < 1e-9 {
                stalls += 1;
            }
            last_position = position;
        }
        assert_eq!(regressions, 0, "blend position moved backwards");
        // 240 frames over 4 s; saturation stalls stay a small minority.
        assert!(stalls < 60, "too many stalled frames: {stalls}");
    }

    #[test]
    fn alpha_changes_every_frame_while_running_and_not_while_idle() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, true, ms(base, 40));
        let a = clock.track(101, true, ms(base, 50)).unwrap();
        let b = clock.track(101, true, ms(base, 67)).unwrap();
        assert!(a.changed && b.changed && b.alpha > a.alpha);
        let saturated = clock.track(101, true, ms(base, 200)).unwrap();
        let again = clock.track(101, true, ms(base, 217)).unwrap();
        assert_eq!(saturated.alpha, 1.);
        assert!(!again.changed);
    }

    #[test]
    fn toggling_the_mode_resets_state() {
        let (mut clock, base) = enabled_clock();
        clock.track(100, true, base);
        clock.track(101, true, ms(base, 40));
        clock.set_enabled(false);
        assert_eq!(clock.span(), 0);
        assert!(clock.track(102, true, ms(base, 80)).is_none());
        clock.set_enabled(true);
        assert_eq!(clock.span(), 0);
    }

    #[test]
    fn blends_are_exact_at_both_ends_and_linear_between() {
        assert_eq!(lerp(0.1, 0.7, 0.), 0.1);
        assert_eq!(lerp(0.1, 0.7, 1.), 0.7);
        assert!((lerp(2., 4., 0.25) - 2.5).abs() < 1e-6);
        assert_eq!(lerp_angle(350., 10., 0.), 350.);
        assert_eq!(lerp_angle(350., 10., 1.), 10.);
        // Across the 0/360 seam the short way round is 20 degrees, not 340.
        assert!((lerp_angle(350., 10., 0.5) - 360.).abs() < 1e-4);
        assert!((lerp_angle(-170., 170., 0.5) - -180.).abs() < 1e-4);
        assert!((lerp_angle(90., 180., 0.5) - 135.).abs() < 1e-4);
        assert!((shortest_turn(10., 350.) - -20.).abs() < 1e-4);
    }

    /// A one-dimensional stand-in for an actor layer: the snapshot of tick `n`
    /// sits at position `n`, so a smooth layer moves one unit per tick.
    struct Stub {
        tick: u32,
        prior: Option<f32>,
        blend: f32,
    }

    impl Stub {
        fn at(tick: u32) -> Self {
            Self {
                tick,
                prior: None,
                blend: 1.,
            }
        }

        fn drawn(&self) -> f32 {
            let to = self.tick as f32;
            self.prior.map_or(to, |from| lerp(from, to, self.blend))
        }
    }

    impl Blended for Stub {
        fn tick(&self) -> u32 {
            self.tick
        }

        fn retain_motion(&mut self, previous: &Self) {
            let span = self.tick.wrapping_sub(previous.tick) as i32;
            let continuous = span > 0 && span as u32 <= MAX_CONTINUOUS_SPAN;
            self.prior = continuous.then_some(previous.tick as f32);
            self.blend = 1.;
        }

        fn set_blend(&mut self, alpha: f32) -> bool {
            if self.prior.is_none() {
                return false;
            }
            let alpha = alpha.clamp(0., 1.);
            let changed = self.blend.to_bits() != alpha.to_bits();
            self.blend = alpha;
            changed
        }

        fn clear_motion(&mut self) -> bool {
            let blended = self.prior.take().is_some() && self.blend < 1.;
            self.blend = 1.;
            blended
        }
    }

    /// Run 1.2 s of a 60 Hz display. The resident reply for each logic tick
    /// lands one frame before the transport reply for the same tick, and the
    /// transport worker skips ticks 7 and 15 entirely. Returns the position the
    /// transport layer is drawn at on every frame.
    fn transport_positions(shared_clock: bool) -> Vec<f32> {
        let base = Instant::now();
        let mut clocks = [Smooth::default(), Smooth::default()];
        for clock in &mut clocks {
            clock.set_enabled(true);
        }
        let (people_clock, transport_clock) = (0, if shared_clock { 0 } else { 1 });
        let mut people = Stub::at(0);
        let mut transport = Stub::at(0);
        clocks[people_clock].observe(0, base);
        clocks[transport_clock].observe(0, base);
        let mut transport_due = None;
        let mut positions = Vec::new();
        for frame in 1..=72u64 {
            let millis = frame * 100 / 6;
            let now = ms(base, millis);
            if let Some(tick) = transport_due.take()
                && ![7, 15].contains(&tick)
            {
                let mut next = Stub::at(tick);
                carry_motion(
                    &mut next,
                    Some(&transport),
                    &mut clocks[transport_clock],
                    now,
                );
                transport = next;
            }
            let newest = ((millis.saturating_sub(5)) / 40) as u32;
            if newest > people.tick {
                let mut next = Stub::at(newest);
                carry_motion(&mut next, Some(&people), &mut clocks[people_clock], now);
                people = next;
                transport_due = Some(newest);
            }
            blend_frame(Some(&mut people), &mut clocks[people_clock], true, now);
            blend_frame(
                Some(&mut transport),
                &mut clocks[transport_clock],
                true,
                now,
            );
            positions.push(transport.drawn());
        }
        positions
    }

    #[test]
    fn a_clock_per_layer_keeps_transport_moving_forward_when_residents_land_first() {
        let positions = transport_positions(false);
        for pair in positions.windows(2) {
            assert!(
                pair[1] >= pair[0] - 1e-5,
                "transport flicked backwards: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        // It keeps advancing (60 Hz frames spaced 50 ms between replies sit on
        // the end of their interval for a frame), and the skipped ticks do not
        // leave it stuck.
        let moving = positions
            .windows(2)
            .filter(|pair| pair[1] > pair[0] + 1e-6)
            .count();
        assert!(moving >= 40, "only {moving} of 71 frames moved");
        assert!(*positions.last().unwrap() >= 25.);
    }

    #[test]
    fn one_shared_clock_pulls_the_other_layer_back_to_its_previous_snapshot() {
        // The same schedule through a single clock: the resident reply restarts
        // the fraction before the transport reply has landed.
        let positions = transport_positions(true);
        let worst = positions
            .windows(2)
            .map(|pair| pair[0] - pair[1])
            .fold(0., f32::max);
        assert!(
            worst > 0.5,
            "expected a visible backwards step, got {worst}"
        );
    }

    #[test]
    fn carry_motion_continues_from_the_replaced_layer_and_is_inert_when_off() {
        let (mut clock, base) = enabled_clock();
        clock.observe(10, base);
        let before = Stub::at(10);
        // The replacement arrives on schedule, one tick later.
        let mut next = Stub::at(11);
        carry_motion(&mut next, Some(&before), &mut clock, ms(base, 40));
        assert_eq!(next.drawn(), 10.);
        assert_eq!(clock.span(), 1);
        // Half a period on, the same layer is half way between the snapshots.
        blend_frame(Some(&mut next), &mut clock, true, ms(base, 60));
        assert!((next.drawn() - 10.5).abs() < 1e-5);
        // Nothing to replace: nothing to carry, and the clock stays untouched.
        let (mut idle, base) = enabled_clock();
        let mut first = Stub::at(5);
        carry_motion(&mut first, None, &mut idle, base);
        assert_eq!(first.drawn(), 5.);
        assert_eq!(idle.span(), 0);

        // Off (the Original preset): exact snapshot, clock never leaves idle.
        let mut off = Smooth::default();
        let mut plain = Stub::at(11);
        carry_motion(&mut plain, Some(&Stub::at(10)), &mut off, base);
        assert!(plain.prior.is_none());
        assert_eq!(plain.drawn(), 11.);
        assert!(!blend_frame(Some(&mut plain), &mut off, true, base));
        assert_eq!(off.span(), 0);
    }

    #[test]
    fn blend_frame_turns_a_live_blend_back_into_the_exact_snapshot() {
        let (mut clock, base) = enabled_clock();
        clock.observe(10, base);
        let mut layer = Stub::at(11);
        carry_motion(&mut layer, Some(&Stub::at(10)), &mut clock, ms(base, 40));
        assert!(blend_frame(
            Some(&mut layer),
            &mut clock,
            true,
            ms(base, 50)
        ));
        assert!(layer.drawn() < 11.);
        clock.set_enabled(false);
        assert!(blend_frame(
            Some(&mut layer),
            &mut clock,
            true,
            ms(base, 60)
        ));
        assert_eq!(layer.drawn(), 11.);
        assert!(!blend_frame(
            Some(&mut layer),
            &mut clock,
            true,
            ms(base, 70)
        ));
        // A missing layer never asks for a rebuild.
        assert!(!blend_frame::<Stub>(None, &mut clock, true, ms(base, 80)));
    }

    #[test]
    fn continuous_step_scales_with_the_ticks_between_snapshots() {
        let origin = [0.; 3];
        assert!(is_continuous_step(origin, [2., 0., 0.], 1, 3.));
        assert!(!is_continuous_step(origin, [20., 0., 0.], 1, 3.));
        // The same displacement is plausible over many ticks (4x speed).
        assert!(is_continuous_step(origin, [10., 0., 0.], 4, 3.));
        // A zero span (no tick information) is judged as one tick.
        assert!(!is_continuous_step(origin, [4., 0., 0.], 0, 3.));
        assert!(!is_continuous_step(origin, [f32::NAN, 0., 0.], 1, 3.));
    }
}
