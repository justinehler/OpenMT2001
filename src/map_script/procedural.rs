//! Original 0x4daa10 / 0x4462a0 property population and perimeter packing.
use super::{Building, Business, Hooks, State, word};
use crate::{
    building_pool,
    business_pool::BusinessCatalog,
    initial_conditions::Definitions,
    x87::{Precision, Sum},
};

/// Borrow the separate 0x617610 stream and the live 0x590f60 selection.
/// The caller retains both across nested and scheduled script invocations.
pub struct Context<'a> {
    pub random: &'a mut u32,
    pub selected: &'a mut [u32; 2],
}

struct Random<'a> {
    state: &'a mut u32,
}
impl Random<'_> {
    fn next(&mut self) -> u32 {
        *self.state = self.state.wrapping_mul(214013).wrapping_add(2531011);
        (*self.state >> 16) & 0x7fff
    }
    fn jitter(&mut self, chance: i32) -> i32 {
        let draw = self.next() as i32 % 101;
        if draw >= chance {
            return 3;
        }
        let offset = (draw * 2 - 1) / chance + 1;
        if draw & 1 == 0 {
            3 - offset
        } else {
            3 + offset
        }
    }
    fn capped(&mut self, chance: i32, cap: i32) -> i32 {
        // The first value is a test only: the native branch draws AGAIN.
        if self.jitter(chance) < cap {
            self.jitter(chance)
        } else {
            cap
        }
    }
    fn variation(&mut self) -> u32 {
        self.next();
        self.next();
        (((*self.state >> 16) & 0x7fff) * 4096 + ((*self.state >> 20) & 0x7ff)) << 4
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lot {
    width: i32,
    depth: i32,
    height: i32,
    kind: u32,
    business: Option<u32>,
}

fn demand_counts(
    definition: &[u8; 0x58],
    era: i32,
    precision: Precision,
) -> Result<[i32; 6], String> {
    let scale = Sum::from_i32(era.wrapping_add(3).wrapping_mul(49));
    let percent = Sum::from_f32(f32::from_bits(0x3c23d70a))?;
    let mut counts = [0; 6];
    for (i, count) in counts.iter_mut().enumerate() {
        let fraction = Sum::from_f32(f32::from_bits(word(definition, 0x2c + 4 * i)))?;
        *count = precision
            .mul(precision.mul(scale, fraction), percent)
            .ftol_low_word();
    }
    Ok(counts)
}
fn quotient(a: i32, b: i32) -> Result<i32, String> {
    a.checked_div(b)
        .map(|n| if n == 0 { 1 } else { n })
        .ok_or_else(|| "random-city dimension division failed".into())
}

fn descriptors(
    definition: &[u8; 0x58],
    era: i32,
    precision: Precision,
    catalog: &BusinessCatalog,
    rng: &mut Random<'_>,
) -> Result<Vec<Lot>, String> {
    let counts = demand_counts(definition, era, precision)?;
    let chance = Sum::from_f32(f32::from_bits(word(definition, 0x44)))?.ftol_low_word();
    let mut lots = Vec::new();
    // Residential occupied/empty precede retail occupied/empty. Landscape and
    // the sixth computed count are unused (0x4462e5..0x447108).
    for group in [1, 4, 0, 3] {
        let mut remaining = counts[group];
        while remaining > 0 {
            // A 25th native descriptor overwrites the next RNG at 0x61c538.
            if lots.len() >= 24 {
                return Err(
                    "random-city descriptors exceed the original non-overlapping workspace".into(),
                );
            }
            let residential = group == 1 || group == 4;
            let (total, business) = if residential {
                (remaining, if group == 1 { Some(42) } else { None })
            } else {
                // Rejections still consume draws. A catalog with no eligible
                // rows would loop forever in the original; report it explicitly.
                if !(0..42).any(|i| catalog.row(i).is_some_and(|r| r[0x30] != 0)) {
                    return Err("random-city has no eligible retail business".into());
                }
                let index = loop {
                    let index = rng.next() as usize % 42;
                    if catalog.row(index).is_some_and(|r| r[0x30] != 0) {
                        break index;
                    }
                };
                let row = catalog.row(index).ok_or("random-city business missing")?;
                let total = remaining
                    .min(word(row, 0x3c) as i32)
                    .max(word(row, 0x38) as i32);
                (total, if group == 0 { Some(index as u32) } else { None })
            };
            let height = rng.capped(chance, total);
            let second = quotient(total, height)?;
            let width = rng.capped(chance, second);
            let third = quotient(second, width)?;
            let depth = rng.capped(chance, third);
            if [width, depth, height]
                .iter()
                .any(|&n| !(1..=7).contains(&n))
            {
                return Err("random-city dimensions leave the original 7 by 7 grid".into());
            }
            remaining = remaining.wrapping_sub(width * depth * height);
            lots.push(Lot {
                width,
                depth,
                height,
                kind: u32::from(residential),
                business,
            });
        }
    }
    Ok(lots)
}

fn rectangle(grid: &[u8; 49], lot: Lot) -> Option<[i32; 4]> {
    for edge in 0..4 {
        // The final two edges really use HEIGHT, rather than footprint depth.
        // Preserve that original packing quirk (0x4472f1 / 0x4473e6).
        let limit = 7 - match edge {
            0 | 2 => lot.width,
            1 => lot.depth,
            _ => lot.height,
        };
        for offset in 0..=limit {
            let x = match edge {
                0 | 2 => offset,
                1 => 7 - lot.width,
                _ => 0,
            };
            let y = match edge {
                0 => 0,
                2 => 7 - lot.height,
                _ => offset,
            };
            let rect = [x, y, x + lot.width - 1, y + lot.depth - 1];
            if grid[(x * 7 + y) as usize] == 0 && building_pool::can_place(grid, rect) {
                return Some(rect);
            }
        }
    }
    None
}

/// No Lua arguments are read and no values returned. Each property's complete
/// descriptor phase precedes its placement phase; an error preserves all reached
/// draws, buildings and businesses and skips the final selection clear.
pub fn build_random_city(
    state: &mut State<'_, '_>,
    definitions: &Definitions,
    era: i32,
    context: &mut Context<'_>,
    geometry: &mut impl building_pool::GeometryBinding,
    hooks: &mut impl Hooks,
) -> Result<(), String> {
    let mut rng = Random {
        state: context.random,
    };
    for category in 0..52 {
        if state.world.categories[category][4] == 0
            || matches!(definitions.rows[category][4], 0 | 10)
        {
            continue;
        }
        let index = word(&state.world.categories[category], 0x8c) as usize;
        let definition = definitions
            .rows
            .get(index)
            .ok_or("random-city property definition missing")?;
        let lots = descriptors(
            definition,
            era,
            state.precision,
            state.world.catalog,
            &mut rng,
        )?;
        for lot in lots {
            let grid = state.world.categories[category][0x9c..0xcd]
                .try_into()
                .map_err(|_| "random-city occupancy missing")?;
            let Some(rectangle) = rectangle(grid, lot) else {
                continue;
            };
            // Native consumes both variation draws even after pool exhaustion.
            let slot = building_pool::first_free(state.world.buildings)?;
            let variation = rng.variation();
            let slot = slot.ok_or("random-city building pool exhausted")?;
            let request = Building {
                category,
                rectangle,
                height: lot.height,
                volume: lot.width * lot.depth * lot.height,
                kind: lot.kind,
                variation,
                quality: 0,
            };
            let building = state.create_building(&request, slot, 0, geometry, hooks)?;
            if let Some(kind) = lot.business {
                if !state.create_business(&Business { building, kind }, hooks)? {
                    return Err("random-city business pool exhausted".into());
                }
            }
        }
    }
    context.selected[0] = 0; // Only 0x590f60, not the related 0x6175f8.
    Ok(())
}
#[cfg(test)]
mod tests;
