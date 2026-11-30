//! Global AI adapters registered by 0x4d72c0 and the common 0x4d5770.
use super::*;

pub(super) const FIRST_ID: u32 = 200;

/// Process globals retained with the live roster, rather than Lua table copies.
/// The memo is distinct from the commodity-demand cache at 0x801dec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Globals {
    /// 0x7fd218, written by 0x4d8170. No clamp or float store.
    pub max_block_potential: i32,
    /// 0x7fd21c, written by 0x4d8190.
    pub block_profit_threshold: i32,
    /// 0x7ff858: 45 records, 16-byte stride. Append changes only words 0/1.
    pub demand_memo: [[u8; 16]; 45],
    /// 0x801de8: number of appended records, not a category index.
    pub demand_count: u32,
}
impl Default for Globals {
    fn default() -> Self {
        Self {
            max_block_potential: 0,
            block_profit_threshold: 0,
            demand_memo: [[0; 16]; 45],
            demand_count: 0,
        }
    }
}
impl Globals {
    /// 0x470d10, reached by the saved-city rebuild: preserve each row's last
    /// three bytes, clear its flag byte, reset identity/amount/auxiliary word.
    pub(crate) fn reset_demand_memo(&mut self) {
        for row in &mut self.demand_memo {
            row[..4].copy_from_slice(&(-1i32).to_le_bytes());
            row[4..12].fill(0);
            row[12] = 0;
        }
        self.demand_count = 0;
    }
}

pub(super) fn register(vm: &mut Runtime) -> Result<(), String> {
    // Share the level VM's 0x4d5360/0x4d5d00 protected adapter. ID201
    // receives a reference already resolved in this AI VM; ID200 is unused
    // by relative triggers (no total-clock query).
    vm.register_relative_event_trigger(FIRST_ID)?;
    for (name, id, shape) in [
        ("C_AddBusDemand", 202, "nn"),
        ("C_SetBlockProfitThreshold", 203, "n"),
        ("C_SetMaxBlockPotential", 204, "n"),
        ("C_GetGameHours", 205, "n"),
        // 0x4d5220 does not inspect any argument, including tables/functions.
        ("C_DebugPrint", 206, ""),
    ] {
        vm.register_coerced(name, id, shape)?;
    }
    Ok(())
}

pub(super) fn handle(
    globals: &mut Globals,
    admit: &mut dyn FnMut(crate::script_events::Event),
    id: u32,
    args: &[Value],
    hour: i32,
) -> Result<Option<f64>, String> {
    let integer = |index: usize| match args.get(index) {
        Some(Value::Number(number)) => Ok(crate::economy::ftol_low_word(*number)),
        _ => Err("AI global missing C-coerced number".to_string()),
    };
    match id {
        201 => {
            let [
                Value::Number(reference),
                Value::Number(delay),
                Value::Number(argument),
            ] = args
            else {
                return Err("invalid AI event admission arguments".into());
            };
            admit(crate::script_events::Event {
                reference: *reference as u32,
                remaining: *delay as u32,
                argument: *argument as i32,
            });
        }
        202 => {
            let category = integer(0)?;
            let amount = integer(1)?;
            // 0x4d8130 -> 0x470c50 appends unconditionally, with no lookup,
            // addition, clamping, deduplication or commodity-cache update.
            let row = globals
                .demand_memo
                .get_mut(globals.demand_count as usize)
                .ok_or("AI demand memo capacity exceeded")?;
            row[..4].copy_from_slice(&category.to_le_bytes());
            row[4..8].copy_from_slice(&amount.to_le_bytes());
            globals.demand_count += 1;
        }
        203 => globals.block_profit_threshold = integer(0)?,
        204 => globals.max_block_potential = integer(0)?,
        205 => {
            // 0x4d80d0 compares signed words before wrapping subtraction.
            // Out-of-range hours are not reduced modulo 24.
            let target = integer(0)?;
            let difference = target.wrapping_sub(hour);
            return Ok(Some(f64::from(if target > hour {
                difference
            } else if target < hour {
                difference.wrapping_add(24)
            } else {
                24
            })));
        }
        206 => (),
        _ => return Err("unknown AI global binding".into()),
    }
    Ok(None)
}

#[cfg(test)]
#[path = "globals_tests.rs"]
mod tests;
