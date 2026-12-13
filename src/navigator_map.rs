//! Shared city-map geometry used by the navigator and auction room.
/// Original drawn extent uses0.12, while original hit extent uses0.1.
pub fn rectangle(origin: [f32; 2], center: [f32; 2], size: [f32; 2]) -> [f32; 4] {
    let extent = size.map(|v| (f64::from(v) * f64::from(0.12f32)) as f32);
    let left = (f64::from(center[0]) * f64::from(0.1f32) + f64::from(origin[0])
        - f64::from(extent[0]) * 0.5) as f32;
    let top = (f64::from(center[1]) * f64::from(-0.1f32) + f64::from(origin[1])
        - f64::from(extent[1]) * 0.5) as f32;
    [
        left,
        top,
        (f64::from(left) + f64::from(extent[0])) as f32,
        (f64::from(top) + f64::from(extent[1])) as f32,
    ]
}

/// Original43d593 geometry; the bottom retains extended top precision.
pub fn ownership_quad(origin: [f32; 2], center: [f32; 2], size: [f32; 2]) -> [[f32; 3]; 4] {
    use crate::x87::Sum;
    let extent = size.map(|v| {
        let mut n = Sum::from_f32(v).unwrap();
        n.mul_f32(0.075).unwrap();
        n.to_f32()
    });
    let mut coordinates = [Sum::default(); 2];
    for axis in 0..2 {
        let mut n = Sum::from_f32(center[axis]).unwrap();
        n.mul_f32(if axis == 0 { 0.1 } else { -0.1 }).unwrap();
        n.add_f32(origin[axis]).unwrap();
        let mut half = Sum::from_f32(extent[axis]).unwrap();
        half.mul_f32(-0.5).unwrap();
        n.add(half);
        coordinates[axis] = n;
    }
    let l = coordinates[0].to_f32();
    let t = coordinates[1].to_f32();
    coordinates[1].add_f32(extent[1]).unwrap();
    let b = coordinates[1].to_f32();
    let mut right = Sum::from_f32(l).unwrap();
    right.add_f32(extent[0]).unwrap();
    let r = right.to_f32();
    [[l, t, 0.5], [l, b, 0.5], [r, b, 0.5], [r, t, 0.5]]
}
pub fn ownership_colour(
    category: usize,
    colour: u32,
    remaining: i32,
    current: bool,
    tick: u32,
) -> u32 {
    ownership_colour_pulse(
        category,
        colour,
        remaining,
        current,
        tick,
        ((tick & 31) as i32 - 15).unsigned_abs() as f32,
    )
}
/// `ownership_colour` with the brightness pulse phase (`0..=16`, see
/// `picking::pulse_phase`) supplied separately from the whole-tick blink clock,
/// so the pulse can advance between 25 Hz ticks while the on/off blink keeps
/// its original whole-tick steps.
pub fn ownership_colour_pulse(
    category: usize,
    colour: u32,
    remaining: i32,
    current: bool,
    tick: u32,
    pulse: f32,
) -> u32 {
    if category == 19 || (remaining <= 24 && tick & 15 > 8) {
        return 0;
    }
    if remaining <= 24 || !current {
        return colour;
    }
    let scale = pulse * 0.03125 + 0.5;
    let channel = |shift: u32| {
        let mut n = crate::x87::Sum::from_i32(((colour >> shift) & 255) as i32);
        n.mul_f32(scale).unwrap();
        n.ftol_low_word() as u32
    };
    0xff000000 | channel(16) << 16 | channel(8) << 8 | channel(0)
}

#[cfg(test)]
mod tests {
    use super::{ownership_colour, ownership_colour_pulse};
    use crate::picking::pulse_phase;

    #[test]
    fn whole_tick_pulse_reproduces_the_original_ownership_colours() {
        for tick in 0..96u32 {
            for (category, remaining, current) in [
                (3, 40, true),
                (3, 40, false),
                (3, 24, true),
                (19, 40, true),
                (7, 1, true),
            ] {
                assert_eq!(
                    ownership_colour(category, 0xff3070d0, remaining, current, tick),
                    ownership_colour_pulse(
                        category,
                        0xff3070d0,
                        remaining,
                        current,
                        tick,
                        pulse_phase(f64::from(tick)) as f32,
                    ),
                    "tick {tick} category {category} remaining {remaining}"
                );
            }
        }
    }

    #[test]
    fn sub_tick_pulse_dims_the_current_owner_smoothly_but_never_the_blink() {
        let green =
            |pulse: f32| (ownership_colour_pulse(3, 0xff00ff00, 40, true, 20, pulse) >> 8) & 255;
        // Brightness follows the pulse phase monotonically, one step per phase.
        let levels: Vec<_> = (0..=16).map(|phase| green(phase as f32)).collect();
        assert!(levels.windows(2).all(|pair| pair[0] <= pair[1]));
        let between = green(pulse_phase(20.5) as f32);
        assert!(between >= green(pulse_phase(20.) as f32).min(green(pulse_phase(21.) as f32)));
        assert!(between <= green(pulse_phase(20.) as f32).max(green(pulse_phase(21.) as f32)));
        // The expiring-owner blink is still decided by the whole tick alone.
        assert_eq!(ownership_colour_pulse(3, 0xff00ff00, 24, true, 9, 3.7), 0);
        assert_eq!(
            ownership_colour_pulse(3, 0xff00ff00, 24, true, 8, 3.7),
            0xff00ff00
        );
    }
}
