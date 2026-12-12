//! Opt-in single-player turbo fast-forward speed stepping (`8x` / `16x`),
//! multiplayer lockstep `4x` safety cap, and bounded turbo frame catch-up.
//!
//! Each logic timer firing runs at 25 Hz (every 40 ms) and executes `iterations`
//! deterministic simulation ticks:
//! - `1x` = 25 ticks/s
//! - `2x` = 50 ticks/s
//! - `4x` = 100 ticks/s (original maximum)
//! - `8x` = 200 ticks/s (opt-in single-player turbo)
//! - `16x` = 400 ticks/s (opt-in single-player turbo)

pub const STANDARD_SPEEDS: [u32; 3] = [1, 2, 4];
pub const TURBO_SPEEDS: [u32; 5] = [1, 2, 4, 8, 16];
pub const MAX_MULTIPLAYER_SPEED: u32 = 4;

/// Maximum elapsed host milliseconds dispatched in a single frame while running
/// at turbo speed (`> 4x`), keeping UI input responsive after a slow frame.
pub const MAX_TURBO_CATCHUP_MS: i32 = 80;
/// Maximum deterministic logic ticks dispatched in one host frame at turbo
/// speed (at 25 Hz / 40 ms per logic timer firing: 2 firings * 16x = 32 ticks).
pub const MAX_TURBO_TICKS_PER_FRAME: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Step speed up along the active ladder (`1x -> 2x -> 4x [-> 8x -> 16x]`).
    Faster,
    /// Step speed down along the active ladder (`[16x -> 8x ->] 4x -> 2x -> 1x`).
    Slower,
    /// Quick turbo cycle (`Shift+4`): `4x -> 8x -> 16x -> 4x` (or `<4x -> 8x`).
    CycleTurbo,
    /// Clamp any active turbo multiplier back to the standard `<= 4x` range.
    ClampStandard,
}

/// Compute the next speed multiplier (iterations per 25 Hz logic callback).
///
/// Connected multiplayer sessions are strictly capped at `<= 4x` and ignore
/// turbo stepping for lockstep fairness.
pub fn step(current: u32, action: Action, turbo_enabled: bool, network_enabled: bool) -> u32 {
    if network_enabled {
        return current.clamp(1, MAX_MULTIPLAYER_SPEED);
    }
    match action {
        Action::ClampStandard => current.clamp(1, MAX_MULTIPLAYER_SPEED),
        Action::CycleTurbo => {
            if !turbo_enabled {
                return current.clamp(1, MAX_MULTIPLAYER_SPEED);
            }
            match current {
                8 => 16,
                16 => 4,
                _ => 8,
            }
        }
        Action::Faster => {
            let ladder: &[u32] = if turbo_enabled {
                &TURBO_SPEEDS
            } else {
                &STANDARD_SPEEDS
            };
            ladder
                .iter()
                .copied()
                .find(|&speed| speed > current)
                .unwrap_or(*ladder.last().unwrap())
        }
        Action::Slower => {
            let ladder: &[u32] = if turbo_enabled {
                &TURBO_SPEEDS
            } else {
                &STANDARD_SPEEDS
            };
            ladder
                .iter()
                .rev()
                .copied()
                .find(|&speed| speed < current)
                .unwrap_or(ladder[0])
        }
    }
}

/// Enforce the multiplayer lockstep speed cap (`<= 4x`).
pub fn enforce_multiplayer_cap(iterations: &mut u32, network_enabled: bool) {
    if network_enabled && *iterations > MAX_MULTIPLAYER_SPEED {
        *iterations = MAX_MULTIPLAYER_SPEED;
    }
}

/// Bound host frame catch-up milliseconds when running above standard speed
/// (`> 4x`) so a slow frame cannot queue hundreds of ticks and freeze the UI.
///
/// Standard speeds (`<= 4x`) return `elapsed` unchanged for 100% original parity.
pub fn bound_frame_elapsed(elapsed: i32, iterations: u32) -> i32 {
    if iterations <= MAX_MULTIPLAYER_SPEED || elapsed <= 0 {
        return elapsed;
    }
    let max_firings = (MAX_TURBO_TICKS_PER_FRAME / iterations.max(1)).max(1);
    let max_ms = (max_firings.saturating_mul(40) as i32).min(MAX_TURBO_CATCHUP_MS);
    elapsed.min(max_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turbo_stepping_covers_1x_2x_4x_8x_16x_and_respects_opt_in() {
        // Opt-in turbo disabled (Original default): never exceeds 4x.
        let mut speed = 1;
        for expected in [2, 4, 4] {
            speed = step(speed, Action::Faster, false, false);
            assert_eq!(speed, expected);
        }
        assert_eq!(step(4, Action::CycleTurbo, false, false), 4);
        assert_eq!(step(1, Action::CycleTurbo, false, false), 1);
        for expected in [2, 1, 1] {
            speed = step(speed, Action::Slower, false, false);
            assert_eq!(speed, expected);
        }

        // Opt-in turbo enabled in single-player: steps 1x -> 2x -> 4x -> 8x -> 16x and back.
        let mut speed = 1;
        for expected in [2, 4, 8, 16, 16] {
            speed = step(speed, Action::Faster, true, false);
            assert_eq!(speed, expected);
        }
        for expected in [8, 4, 2, 1, 1] {
            speed = step(speed, Action::Slower, true, false);
            assert_eq!(speed, expected);
        }

        // Shift+4 CycleTurbo: 1x -> 8x -> 16x -> 4x -> 8x.
        assert_eq!(step(1, Action::CycleTurbo, true, false), 8);
        assert_eq!(step(4, Action::CycleTurbo, true, false), 8);
        assert_eq!(step(8, Action::CycleTurbo, true, false), 16);
        assert_eq!(step(16, Action::CycleTurbo, true, false), 4);

        // ClampStandard immediately drops turbo speeds back to <= 4x.
        assert_eq!(step(16, Action::ClampStandard, false, false), 4);
        assert_eq!(step(8, Action::ClampStandard, false, false), 4);
        assert_eq!(step(2, Action::ClampStandard, false, false), 2);
    }

    #[test]
    fn connected_multiplayer_always_caps_speed_to_at_most_4x() {
        for action in [
            Action::Faster,
            Action::Slower,
            Action::CycleTurbo,
            Action::ClampStandard,
        ] {
            assert_eq!(step(1, action, true, true), 1);
            assert_eq!(step(4, action, true, true), 4);
            assert_eq!(step(8, action, true, true), 4);
            assert_eq!(step(16, action, true, true), 4);
        }

        let mut iter = 16;
        enforce_multiplayer_cap(&mut iter, false);
        assert_eq!(iter, 16, "single-player keeps turbo");
        enforce_multiplayer_cap(&mut iter, true);
        assert_eq!(iter, 4, "multiplayer clamps 16x -> 4x");

        let mut standard = 2;
        enforce_multiplayer_cap(&mut standard, true);
        assert_eq!(standard, 2, "multiplayer preserves <= 4x");
    }

    #[test]
    fn frame_time_catchup_bound_preserves_standard_and_caps_turbo() {
        // 1x/2x/4x retain exact original elapsed milliseconds.
        for speed in [1, 2, 4] {
            for elapsed in [-20, 0, 16, 40, 200, 1000] {
                assert_eq!(bound_frame_elapsed(elapsed, speed), elapsed);
            }
        }
        // 8x / 16x keep normal frame intervals untouched and cap large stalls.
        for speed in [8, 16] {
            assert_eq!(bound_frame_elapsed(0, speed), 0);
            assert_eq!(bound_frame_elapsed(16, speed), 16);
            assert_eq!(bound_frame_elapsed(40, speed), 40);
            assert_eq!(bound_frame_elapsed(80, speed), 80);
            assert_eq!(bound_frame_elapsed(500, speed), MAX_TURBO_CATCHUP_MS);
            assert_eq!(bound_frame_elapsed(5_000, speed), MAX_TURBO_CATCHUP_MS);
            // Total ticks dispatched per frame stays bounded by MAX_TURBO_TICKS_PER_FRAME.
            let firings = (bound_frame_elapsed(5_000, speed) / 40) as u32;
            assert!(
                firings * speed <= MAX_TURBO_TICKS_PER_FRAME,
                "{speed}x dispatched {} ticks",
                firings * speed
            );
        }
    }
}
