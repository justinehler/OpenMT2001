//! The city's light-point pass (004b5930) passes the airport landing lights'
//! colour, size and offsets to 004b56c0 as call arguments, then calls 004b5760
//! for the four flashing lights. Find the pass by the shape of its
//! instructions and take those inputs from the user's file.
use super::{flashing, word};
use crate::{
    executable::{instruction_shape::matches as shape, raw_pe::RawPe},
    game_data::{
        Absence,
        presentation::{FlashingLights, LandingLights},
    },
};

/// Bytes allowed between the pass's gate and each submission's arguments.
const REACH: usize = 64;

/// One call of the form `draw(model, size, y, color, texture, depth)`.
struct Submission {
    texture: u32,
    arguments: [u32; 4],
    target: i64,
    end: usize,
}

/// What one match of the pass yields. The flashing lights are decoded from the
/// second call, so damage there leaves the landing lights available.
#[derive(Debug)]
pub(super) struct Pass {
    pub(super) landing: LandingLights,
    pub(super) flashing: Option<FlashingLights>,
}

/// A constant argument, in either of the encodings the compiler chooses by value.
fn constant(code: &[u8], at: &mut usize) -> Option<u32> {
    if shape(code, *at, 0x6a, 0xff, None, 2) {
        *at += 2;
        Some(code[*at - 1] as i8 as u32)
    } else if shape(code, *at, 0x68, 0xff, None, 5) {
        *at += 5;
        Some(word(&code[*at - 4..]))
    } else {
        None
    }
}

fn pushed_register(code: &[u8], at: &mut usize) -> Option<u8> {
    if !shape(code, *at, 0x50, 0xf8, None, 1) {
        return None;
    }
    *at += 1;
    Some(code[*at - 1] & 7)
}

fn submission(code: &[u8], mut at: usize) -> Option<Submission> {
    // The texture handle is loaded from a global, then pushed second.
    if !shape(code, at, 0x8b, 0xff, Some((0xc7, 0x05)), 6) {
        return None;
    }
    let register = (code[at + 1] >> 3) & 7;
    let texture = word(&code[at + 2..]);
    at += 6;
    let depth = constant(code, &mut at)?;
    if pushed_register(code, &mut at)? != register {
        return None;
    }
    let color = constant(code, &mut at)?;
    let y = constant(code, &mut at)?;
    let size = constant(code, &mut at)?;
    pushed_register(code, &mut at)?;
    if !shape(code, at, 0xe8, 0xff, None, 5) {
        return None;
    }
    let end = at + 5;
    Some(Submission {
        texture,
        arguments: [color, size, y, depth],
        target: end as i64 + i64::from(word(&code[at + 1..]) as i32),
        end,
    })
}

fn next_submission(code: &[u8], from: usize) -> Option<Submission> {
    (from..from.saturating_add(REACH).min(code.len())).find_map(|at| submission(code, at))
}

/// The pass opens by testing its gate's result, draws the landing lights first,
/// then submits the flashing-light model with the same texture to another
/// routine.
pub(super) fn pass(code: &[u8], at: usize) -> Option<Pass> {
    let gate = shape(code, at, 0xe8, 0xff, None, 5)
        && shape(code, at + 5, 0x84, 0xff, Some((0xc0, 0xc0)), 2)
        && (code[at + 6] >> 3) & 7 == code[at + 6] & 7
        && shape(code, at + 7, 0x0f, 0xff, Some((0xff, 0x84)), 6);
    if !gate {
        return None;
    }
    let first = next_submission(code, at + 13)?;
    let second = next_submission(code, first.end)?;
    if first.texture != second.texture || first.target == second.target {
        return None;
    }
    let [color, size, y, depth] = first.arguments;
    let lights = LandingLights {
        color,
        size: f32::from_bits(size),
        y_offset: f32::from_bits(y),
        depth_offset: f32::from_bits(depth),
    };
    (lights.size.is_normal()
        && lights.size > 0.
        && lights.y_offset.is_finite()
        && lights.depth_offset.is_finite())
    .then(|| Pass {
        landing: lights,
        flashing: usize::try_from(second.target).ok().and_then(|routine| {
            let [_, size, y, _] = second.arguments;
            flashing::decode(code, routine, f32::from_bits(size), f32::from_bits(y))
        }),
    })
}

pub(super) fn discover(raw: &RawPe<'_>) -> Result<Pass, Absence> {
    let mut found = None;
    if raw.file_bytes().len() <= 64 * 1024 * 1024 {
        for section in raw
            .sections()
            .iter()
            .filter(|s| s.characteristics & 0x2000_0000 != 0)
        {
            let Ok(code) = raw.file_at(section.raw) else {
                continue;
            };
            for matched in (0..code.len()).filter_map(|at| pass(code, at)) {
                if found.replace(matched).is_some() {
                    return Err(Absence::Ambiguous);
                }
            }
        }
    }
    found.ok_or(Absence::Missing)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    // Invented registers, addresses and arguments.
    pub(super) fn call(
        code: &mut Vec<u8>,
        texture: u32,
        arguments: [u32; 4],
        short: bool,
        target: u32,
    ) {
        let [color, size, y, depth] = arguments;
        let push = |code: &mut Vec<u8>, value: u32| {
            if short && value as i32 == i32::from(value as i8) {
                code.extend([0x6a, value as u8]);
            } else {
                code.push(0x68);
                code.extend(value.to_le_bytes());
            }
        };
        code.extend([0x8b, 0x35]);
        code.extend(texture.to_le_bytes());
        push(code, depth);
        code.push(0x56);
        push(code, color);
        push(code, y);
        push(code, size);
        code.push(0x57);
        code.push(0xe8);
        let relative = target.wrapping_sub(code.len() as u32 + 4);
        code.extend(relative.to_le_bytes());
    }

    pub(super) fn pass_code(
        arguments: [u32; 4],
        second: [u32; 4],
        short: bool,
        textures: [u32; 2],
        targets: [u32; 2],
    ) -> Vec<u8> {
        let mut code = vec![0xcc; 3];
        code.extend([0xe8, 1, 2, 3, 4, 0x84, 0xdb, 0x0f, 0x84, 9, 8, 7, 6]);
        code.extend([0x90; 5]);
        call(&mut code, textures[0], arguments, short, targets[0]);
        code.extend([0x90; 7]);
        call(&mut code, textures[1], second, short, targets[1]);
        code.extend([0xcc; 3]);
        code
    }

    fn find(code: &[u8]) -> Vec<LandingLights> {
        (0..code.len())
            .filter_map(|at| pass(code, at))
            .map(|matched| matched.landing)
            .collect()
    }

    const SECOND: [u32; 4] = [5, 6, 7, 8];

    #[test]
    fn synthetic_pass_yields_the_first_calls_own_arguments() {
        let arguments = [0xffff_fff3, 3.25_f32.to_bits(), 1.75_f32.to_bits(), 0];
        for short in [false, true] {
            let code = pass_code(arguments, SECOND, short, [0x1234_5678; 2], [0x400, 0x500]);
            assert_eq!(
                find(&code),
                [LandingLights {
                    color: 0xffff_fff3,
                    size: 3.25,
                    y_offset: 1.75,
                    depth_offset: 0.,
                }]
            );
            for end in 0..code.len() - 3 - 22 {
                assert!(find(&code[..end]).is_empty(), "truncated at {end}");
            }
        }
    }

    #[test]
    fn synthetic_unrelated_calls_and_unusable_sizes_are_rejected() {
        let good = [7, 3.25_f32.to_bits(), 0, 0];
        for code in [
            pass_code(good, SECOND, false, [1, 2], [0x400, 0x500]),
            pass_code(good, SECOND, false, [1, 1], [0x400, 0x400]),
            pass_code([7, 0, 0, 0], SECOND, false, [1, 1], [0x400, 0x500]),
            pass_code(
                [7, f32::NAN.to_bits(), 0, 0],
                SECOND,
                false,
                [1, 1],
                [0x400, 0x500],
            ),
            pass_code(
                [7, 1_f32.to_bits(), f32::INFINITY.to_bits(), 0],
                SECOND,
                false,
                [1, 1],
                [0x400, 0x500],
            ),
        ] {
            assert!(find(&code).is_empty());
        }
    }
}
