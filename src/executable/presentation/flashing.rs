//! The flashing-light routine (004b5760) places its third and fourth lights
//! itself: for each it stores three constant coordinates on the stack and then
//! submits the point. Match those stores by shape; the numbers are the user's.
use super::word;
use crate::{
    executable::instruction_shape::matches as shape, game_data::presentation::FlashingLights,
};

/// Bytes of the routine searched for the two points.
const REACH: usize = 0x100;
/// Length of `mov dword [esp + displacement], constant`.
const STORE: usize = 8;

/// The stack slot and constant of a store at `at`.
fn store(code: &[u8], at: usize) -> Option<(u8, f32)> {
    (shape(code, at, 0xc7, 0xff, Some((0xff, 0x44)), STORE) && code[at + 2] == 0x24)
        .then(|| (code[at + 3], f32::from_bits(word(&code[at + 4..]))))
}

/// The six coordinate stores in order, each third one followed by its call.
fn stores(code: &[u8], routine: usize) -> Option<[(u8, f32); 6]> {
    let end = routine.checked_add(REACH)?.min(code.len());
    let mut at = routine;
    let mut found = [(0, 0.); 6];
    for (index, slot) in found.iter_mut().enumerate() {
        while at < end && store(code, at).is_none() {
            at += 1;
        }
        *slot = store(code, at)?;
        at += STORE;
        if index % 3 == 2 && !shape(code, at, 0xe8, 0xff, None, 5) {
            return None;
        }
    }
    Some(found)
}

pub(super) fn decode(
    code: &[u8],
    routine: usize,
    size: f32,
    y_offset: f32,
) -> Option<FlashingLights> {
    let [a, b, c, d, e, f] = stores(code, routine)?;
    // Each point's slots run x, y, z. Up to two arguments are pushed between
    // the second point's first store and the rest, moving their displacements.
    let gap = |from: (u8, f32), to: (u8, f32)| i32::from(to.0) - i32::from(from.0);
    if gap(a, b) != 4 || gap(b, c) != 4 || ![4, 8, 12].contains(&gap(d, e)) || gap(e, f) != 4 {
        return None;
    }
    let lights = FlashingLights {
        size,
        y_offset,
        placed: [[a.1, b.1, c.1], [d.1, e.1, f.1]],
    };
    (lights.size.is_normal()
        && lights.size > 0.
        && lights.y_offset.is_finite()
        && lights.placed.iter().flatten().all(|v| v.is_finite()))
    .then_some(lights)
}

#[cfg(test)]
mod tests {
    use super::super::landing::tests::pass_code;
    use super::*;

    const POINTS: [[f32; 3]; 2] = [[11.5, -2.25, 33.], [-44., 5.5, 6.75]];

    // Invented registers, slots and coordinates, with filler between the
    // instructions the matcher looks for.
    fn routine(points: [[f32; 3]; 2], slots: [u8; 6]) -> Vec<u8> {
        let mut code = vec![0x90; 9];
        for (index, value) in points.iter().flatten().enumerate() {
            code.extend([0xc7, 0x44, 0x24, slots[index]]);
            code.extend(value.to_le_bytes());
            if index % 3 == 2 {
                code.extend([0xe8, 9, 8, 7, 6]);
            }
            code.extend([0x90; 3]);
        }
        code
    }

    const SLOTS: [u8; 6] = [0x40, 0x44, 0x48, 0x20, 0x28, 0x2c];

    #[test]
    fn synthetic_routine_yields_its_own_two_points() {
        let code = routine(POINTS, SLOTS);
        let lights = decode(&code, 0, 2.5, -1.5).unwrap();
        assert_eq!(
            lights,
            FlashingLights {
                size: 2.5,
                y_offset: -1.5,
                placed: POINTS,
            }
        );
        for end in 0..code.len() - 3 {
            assert!(
                decode(&code[..end], 0, 2.5, -1.5).is_none(),
                "truncated {end}"
            );
        }
        assert!(decode(&code, code.len(), 2.5, -1.5).is_none());
        assert!(decode(&code, usize::MAX, 2.5, -1.5).is_none());
    }

    #[test]
    fn synthetic_unrelated_slots_and_unusable_values_are_rejected() {
        let code = routine(POINTS, SLOTS);
        for (size, y_offset) in [(0., 1.), (-2., 1.), (f32::NAN, 1.), (2., f32::INFINITY)] {
            assert!(decode(&code, 0, size, y_offset).is_none());
        }
        for index in 1..6 {
            let mut slots = SLOTS;
            slots[index] += 16;
            assert!(decode(&routine(POINTS, slots), 0, 2., 1.).is_none());
        }
        let mut points = POINTS;
        points[1][2] = f32::NAN;
        assert!(decode(&routine(points, SLOTS), 0, 2., 1.).is_none());
    }

    #[test]
    fn synthetic_pass_follows_its_second_call_to_the_points() {
        let landing = [3, 3.25_f32.to_bits(), 1.75_f32.to_bits(), 0];
        let flashing = [9, 6.5_f32.to_bits(), 0.25_f32.to_bits(), 0];
        // The routine sits after the pass; its offset is the second call's target.
        let length = pass_code(landing, flashing, false, [1; 2], [0x400, 0x500]).len() as u32;
        let mut code = pass_code(landing, flashing, false, [1; 2], [0x400, length]);
        code.extend(routine(POINTS, SLOTS));
        let found = (0..code.len())
            .filter_map(|at| super::super::landing::pass(&code, at))
            .collect::<Vec<_>>();
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].flashing,
            Some(FlashingLights {
                size: 6.5,
                y_offset: 0.25,
                placed: POINTS,
            })
        );
        // A routine without the stores leaves the landing lights available.
        code.truncate(length as usize);
        let found = (0..code.len())
            .filter_map(|at| super::super::landing::pass(&code, at))
            .collect::<Vec<_>>();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].flashing, None);
    }
}
