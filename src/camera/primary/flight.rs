//! Built-in kind 0 flight (0x4dfd20), separate from registered orbit kind 18.
use super::{AngularTrig, Primary, Result, Sum};

#[derive(Clone, Copy, Debug)]
pub struct FlightInput {
    pub enabled: bool,
    pub control: bool,
    pub shift: bool,
    /// Right, Left, Down, Up, PageUp, PageDown.
    pub keys: [bool; 6],
    pub delta: [i32; 2],
    /// Process initialization's external 8/width and 80/width words (0x4e0700).
    pub speeds: [f32; 2],
}
impl Default for FlightInput {
    fn default() -> Self {
        Self {
            enabled: false,
            control: false,
            shift: false,
            keys: [false; 6],
            delta: [0; 2],
            speeds: [8. / 50., 80. / 50.],
        }
    }
}
impl Primary {
    /// Callback only; common smoothing and render sampling remain separate.
    pub fn flight(&mut self, i: FlightInput, trig: &mut impl AngularTrig) -> Result<()> {
        if self.word(0) != 0 {
            return Err("flight callback requires kind0");
        }
        if !i.enabled || i.control {
            return Ok(());
        }
        let mut next = self.clone();
        next.flight_inner(i, trig)?;
        next.validate()?;
        *self = next;
        Ok(())
    }
    fn flight_inner(&mut self, i: FlightInput, trig: &mut impl AngularTrig) -> Result<()> {
        if i.delta[0] != 0 {
            let mut change = Sum::from_i32(i.delta[0]);
            change.div(self.ext(0xa0)?)?;
            let mut yaw = self.ext(0x7c)?;
            yaw.add(change.negated());
            self.store(0x7c, yaw)?;
        }
        if i.delta[1] != 0 {
            let mut change = Sum::from_i32(i.delta[1]);
            change.div(self.ext(0xa4)?)?;
            change.add(self.ext(0x80)?);
            self.store(0x80, change)?;
        } else {
            self.store(0x80, Sum::from_i32(0))?;
        }
        let mut pitch = self.ext(0x84)?;
        pitch.add(self.ext(0x80)?);
        self.store(0x84, pitch)?;
        // The upper comparison retains the sum; the lower reloads its FST.
        if pitch.compare(Sum::from_f64(1.57)?) == std::cmp::Ordering::Greater {
            self.store(0x84, Sum::from_f32(1.57)?)?;
        }
        if self.ext(0x84)?.compare(Sum::from_f64(-1.57)?) == std::cmp::Ordering::Less {
            self.store(0x84, Sum::from_f32(-1.57)?)?;
        }
        let speed = Sum::from_f32(i.speeds[usize::from(i.shift)])?;
        self.store(0x88, trig.sine(self.ext(0x7c)?)?)?;
        self.store(0x8c, trig.sine(self.ext(0x80)?)?)?;
        self.store(0x90, trig.cosine(self.ext(0x7c)?)?)?;
        self.store(0x94, trig.cosine(self.ext(0x80)?)?)?;
        // Independent branches, in the original scan order; no normalization.
        for (active, xcache, zcache, xsub, zsub) in [
            (i.keys[1], 0x88, 0x90, true, false),
            (i.keys[0], 0x88, 0x90, false, true),
            (i.keys[3], 0x90, 0x88, false, false),
            (i.keys[2], 0x90, 0x88, true, true),
        ] {
            if active {
                for (at, cache, subtract) in [(0x34, xcache, xsub), (0x3c, zcache, zsub)] {
                    let mut step = self.ext(cache)?;
                    step.mul(speed);
                    let mut position = self.ext(at)?;
                    position.add(if subtract { step.negated() } else { step });
                    self.store(at, position)?;
                }
            }
        }
        for (active, subtract) in [(i.keys[4], false), (i.keys[5], true)] {
            if active {
                let mut y = self.ext(0x38)?;
                y.add(if subtract { speed.negated() } else { speed });
                self.store(0x38, y)?;
            }
        }
        for (at, cache, eye) in [(0x40, 0x90, 0x34), (0x48, 0x88, 0x3c)] {
            let mut target = self.ext(cache)?;
            target.mul_f32(100.)?;
            target.add(self.ext(eye)?);
            self.store(at, target)?;
        }
        let mut y = trig.sine(self.ext(0x84)?)?;
        y.mul_f32(200.)?;
        y.add(self.ext(0x38)?);
        self.store(0x44, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::bank::Bank;
    use crate::x87::portable_trig::PortableTrig;
    fn state() -> Primary {
        let mut bank = Bank::loader_zero_storage();
        bank.initialize_process(50, 0, &mut 0).unwrap();
        let mut raw = *bank.primary();
        raw[0x7c..0x80].copy_from_slice(&0f32.to_le_bytes());
        Primary::decode(raw).unwrap()
    }
    fn input() -> FlightInput {
        FlightInput {
            enabled: true,
            ..Default::default()
        }
    }
    fn near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.00001,
            "{actual} != {expected}"
        );
    }
    #[test]
    fn flight_each_direction_uses_normal_and_either_shift_speed_without_bounds() {
        for boost in [false, true] {
            let speed = if boost { 1.6 } else { 0.16 };
            for (key, axis, sign) in [
                (0, 2, -1.),
                (1, 2, 1.),
                (2, 0, -1.),
                (3, 0, 1.),
                (4, 1, 1.),
                (5, 1, -1.),
            ] {
                let mut p = state();
                let before = p.view().desired[0];
                let mut i = input();
                i.shift = boost;
                i.keys[key] = true;
                p.flight(i, &mut PortableTrig).unwrap();
                for (a, coordinate) in before.into_iter().enumerate() {
                    near(
                        p.view().desired[0][a],
                        coordinate + if a == axis { speed * sign } else { 0. },
                    );
                }
            }
        }
        let mut p = state();
        p.store(0x34, Sum::from_f32(1000.).unwrap()).unwrap();
        p.store(0x38, Sum::from_f32(-1000.).unwrap()).unwrap();
        let mut i = input();
        i.keys[3] = true;
        i.keys[5] = true;
        p.flight(i, &mut PortableTrig).unwrap();
        assert!(p.view().desired[0][0] > 1000.);
        assert!(p.view().desired[0][1] < -1000.);
    }
    #[test]
    fn flight_mouse_has_no_button_gate_and_pitch_rate_accumulates_then_resets() {
        let mut p = state();
        let mut i = input();
        i.delta = [100, 20];
        p.flight(i, &mut PortableTrig).unwrap();
        near(p.f(0x7c), -1.);
        near(p.f(0x80), 0.1);
        near(p.f(0x84), 0.1);
        p.flight(i, &mut PortableTrig).unwrap();
        near(p.f(0x80), 0.2);
        near(p.f(0x84), 0.3);
        i.delta = [0, 0];
        p.flight(i, &mut PortableTrig).unwrap();
        near(p.f(0x80), 0.);
        near(p.f(0x84), 0.3);
        let v = p.view();
        near(v.desired[1][0], v.desired[0][0] + (-2f32).cos() * 100.);
        near(v.desired[1][1], v.desired[0][1] + 0.3f32.sin() * 200.);
        near(v.desired[1][2], v.desired[0][2] + (-2f32).sin() * 100.);
    }
    #[test]
    fn flight_pitch_clamps_both_ends_and_ctrl_or_disabled_freezes_all_fields() {
        for delta in [-100000, 100000] {
            let mut p = state();
            let mut i = input();
            i.delta[1] = delta;
            p.flight(i, &mut PortableTrig).unwrap();
            assert_eq!(
                p.f(0x84).to_bits(),
                (if delta < 0 { -1.57f32 } else { 1.57f32 }).to_bits()
            );
        }
        for blocked in [true, false] {
            let mut p = state();
            let before = p.clone();
            let mut i = input();
            i.enabled = blocked;
            i.control = blocked;
            i.delta = [100, 100];
            i.keys = [true; 6];
            p.flight(i, &mut PortableTrig).unwrap();
            assert_eq!(p, before);
        }
    }
    #[test]
    fn flight_opposing_keys_cancel_and_never_touch_orbit_radius() {
        let mut p = state();
        p.store(0xb0, Sum::from_f32(-100.).unwrap()).unwrap();
        let before = p.view().desired[0];
        let mut i = input();
        i.keys = [true; 6];
        p.flight(i, &mut PortableTrig).unwrap();
        for (actual, expected) in p.view().desired[0].into_iter().zip(before) {
            near(actual, expected);
        }
        assert_eq!(p.view().radius, -100.);
    }
}
