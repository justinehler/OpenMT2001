//! Valuation and candidate-scoring inputs, read from the operands of the code
//! that uses them. A routine is found by the opcode and addressing forms of a
//! few consecutive instructions; each input is then the n-th operand of one
//! instruction form from there. Operands are never part of a match.
use super::{Result, code};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{Absence, ai::*},
};

/// An instruction's opcode and addressing bytes, and its whole length.
type Step = (&'static [u8], usize);

/// How far past its match a routine's operands are looked for.
const WINDOW: usize = 0x400;

#[derive(Clone, Copy)]
pub(super) enum Routine {
    Classify,
    Affordability,
    FinalBudget,
    Investment,
    History,
    Ownership,
    Liquidity,
    Lease,
    Poll,
    Evaluate,
    Acquisition,
    Housing,
    Rank,
    RankLimit,
    Fill,
    BuildGate,
    BuyGate,
    Coverage,
    Strategic,
    Targets,
    HistoryStart,
    Utility,
    Stage,
}
pub(super) const ROUTINES: usize = Routine::Stage as usize + 1;

/// In `Routine` order.
#[rustfmt::skip]
pub(super) const SHAPES: [&[Step]; ROUTINES] = [
    // 479d40
    &[(&[0x51], 1), (&[0xd9, 0x05], 6), (&[0x8b, 0x44], 4), (&[0xd9, 0x54], 4)],
    // 479150
    &[(&[0x51], 1), (&[0x56], 1), (&[0x8b, 0x74], 4), (&[0x8b, 0x04], 7)],
    // 479c60
    &[(&[0x8b, 0x44], 4), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0x34], 7)],
    // 479280
    &[(&[0x51], 1), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0x74], 4),
      (&[0x57], 1), (&[0x56], 1)],
    // 4793c0
    &[(&[0x51], 1), (&[0x56], 1), (&[0x8b, 0x74], 4), (&[0x56], 1), (&[0xe8], 5)],
    // 479460
    &[(&[0x83, 0xec], 3), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0x74], 4),
      (&[0x57], 1), (&[0x56], 1), (&[0xc7, 0x44], 8)],
    // 479810
    &[(&[0x53], 1), (&[0x55], 1), (&[0x8b, 0x6c], 4), (&[0x56], 1), (&[0x57], 1),
      (&[0x8b, 0x3c], 7)],
    // 4799c0
    &[(&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0x74], 4), (&[0x33, 0xd2], 2)],
    // 479bc0
    &[(&[0x8b, 0x4c], 4), (&[0x56], 1), (&[0x8b, 0x74], 4), (&[0x8b, 0x04], 7)],
    // 46d7a0
    &[(&[0x83, 0xec], 3), (&[0x8b, 0x44], 4), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1),
      (&[0xc7, 0x00], 6)],
    // 47ab80
    &[(&[0xa1], 5), (&[0x81, 0xec], 6), (&[0x85, 0xc0], 2), (&[0x53], 1)],
    // 4771f0
    &[(&[0x51], 1), (&[0x53], 1), (&[0x56], 1), (&[0x8b, 0x74], 4), (&[0x57], 1),
      (&[0x8b, 0x86], 6), (&[0x50], 1), (&[0xe8], 5), (&[0x8b, 0xd8], 2)],
    // 46e6a0
    &[(&[0x81, 0xec], 6), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0xd9], 2),
      (&[0x57], 1), (&[0xb9], 5), (&[0x83, 0xc8], 3)],
    // 47da60
    &[(&[0x8b, 0x4c], 4), (&[0x8b, 0x81], 6), (&[0x8d, 0x14], 3), (&[0x8b, 0x81], 6),
      (&[0x8d, 0x0c], 3), (&[0x8d, 0x0c], 3), (&[0x8d, 0x04], 3), (&[0x33, 0xc9], 2),
      (&[0xc1, 0xe0], 3), (&[0x8a, 0x8c], 7), (&[0xba], 5)],
    // 472890
    &[(&[0x83, 0xec], 3), (&[0x8b, 0x44], 4), (&[0xc6, 0x44], 5), (&[0xd9, 0x05], 6)],
    // 46c900
    &[(&[0x51], 1), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x8b, 0x74], 4),
      (&[0x85, 0xf6], 2)],
    // 46c9f0
    &[(&[0x83, 0xec], 3), (&[0x8b, 0x44], 4), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1),
      (&[0x8d, 0x0c], 3), (&[0x57], 1)],
    // 473740
    &[(&[0x81, 0xec], 6), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x57], 1), (&[0xb9], 5)],
    // 47a280
    &[(&[0xe8], 5), (&[0x84, 0xc0], 2), (&[0x0f, 0x85], 6), (&[0x8b, 0x44], 4), (&[0x50], 1)],
    // 4739f0
    &[(&[0x81, 0xec], 6), (&[0x53], 1), (&[0x55], 1), (&[0x83, 0xcb], 3)],
    // 462350
    &[(&[0xd9, 0x05], 6), (&[0x8d, 0x41], 3), (&[0xb9], 5), (&[0xd8, 0x00], 2)],
    // Inside 471140, whose first instructions differ between builds.
    &[(&[0x74], 2), (&[0x8b, 0xcf], 2), (&[0xe8], 5), (&[0x89, 0x44], 4), (&[0x8b, 0x47], 3),
      (&[0xdb, 0x44], 4)],
    // 47a590
    &[(&[0x83, 0xec], 3), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x57], 1),
      (&[0x8b, 0x7c], 4), (&[0x83, 0xcb], 3), (&[0x89, 0x5c], 4)],
];

/// The instruction whose address operand names an input.
#[derive(Clone, Copy)]
pub(super) enum Form {
    /// x87 arithmetic or load with an absolute operand.
    Load,
    Add,
    Subtract,
    ReverseDivide,
    Multiply,
    Compare,
    ComparePop,
    AddDouble,
    /// `mov r32, [r32 + address]`
    IndexedWord,
    /// `mov r8, [r32 + address]`
    IndexedByte,
    /// `mov al, [index * 4 + address]`
    ScaledByte,
    /// `lea esi, [index * 4 + address]`
    ScaledRow,
}
impl Form {
    /// Fixed bytes before the address operand; the mask leaves registers free.
    pub(super) fn encoding(self) -> (&'static [u8], u8) {
        match self {
            Form::Load => (&[0xd9, 0x05], 0xff),
            Form::Add => (&[0xd8, 0x05], 0xff),
            Form::Subtract => (&[0xd8, 0x25], 0xff),
            Form::ReverseDivide => (&[0xd8, 0x3d], 0xff),
            Form::Multiply => (&[0xd8, 0x0d], 0xff),
            Form::Compare => (&[0xd8, 0x15], 0xff),
            Form::ComparePop => (&[0xd8, 0x1d], 0xff),
            Form::AddDouble => (&[0xdc, 0x05], 0xff),
            Form::IndexedWord => (&[0x8b, 0x80], 0xc0),
            Form::IndexedByte => (&[0x8a, 0x80], 0xc0),
            Form::ScaledByte => (&[0x8a, 0x04, 0x95], 0xff),
            Form::ScaledRow => (&[0x8d, 0x34, 0x95], 0xff),
        }
    }
}

fn shape_at(bytes: &[u8], mut at: usize, steps: &[Step]) -> bool {
    steps.iter().all(|(fixed, length)| {
        let matched = bytes
            .get(at..at + length)
            .is_some_and(|instruction| instruction.starts_with(fixed));
        at += length;
        matched
    })
}

/// Each routine's only match, from one pass over the executable code.
struct Located<'a> {
    raw: &'a RawPe<'a>,
    windows: [Result<&'a [u8]>; ROUTINES],
}
impl<'a> Located<'a> {
    fn new(raw: &'a RawPe<'a>) -> Result<Self> {
        let mut windows: [Result<&[u8]>; ROUTINES] = [Err(Absence::Missing); ROUTINES];
        for (_, bytes) in code(raw)? {
            for at in 0..bytes.len() {
                for (window, steps) in windows.iter_mut().zip(SHAPES) {
                    if bytes[at] != steps[0].0[0] || !shape_at(bytes, at, steps) {
                        continue;
                    }
                    *window = match window {
                        Err(Absence::Missing) => {
                            Ok(&bytes[at..bytes.len().min(at.saturating_add(WINDOW))])
                        }
                        _ => Err(Absence::Ambiguous),
                    };
                }
            }
        }
        Ok(Self { raw, windows })
    }

    /// Offsets of every instruction of one form in a routine, with the address
    /// each names.
    fn operands(&self, routine: Routine, form: Form) -> Result<Vec<(usize, u32)>> {
        let bytes = self.windows[routine as usize]?;
        let (fixed, mask) = form.encoding();
        let width = fixed.len() + 4;
        Ok(bytes
            .windows(width)
            .enumerate()
            .filter(|(_, instruction)| {
                instruction[..fixed.len()]
                    .iter()
                    .zip(fixed)
                    .enumerate()
                    .all(|(i, (byte, want))| {
                        let mask = if i == 1 { mask } else { 0xff };
                        // A register-plus-address form never uses an index byte.
                        byte & mask == *want && (mask == 0xff || byte & 7 != 4)
                    })
            })
            .map(|(at, instruction)| {
                let mut address = [0; 4];
                address.copy_from_slice(&instruction[fixed.len()..]);
                (at, u32::from_le_bytes(address))
            })
            .collect())
    }
    fn address(&self, routine: Routine, form: Form, nth: usize) -> Result<u32> {
        self.operands(routine, form)?
            .get(nth)
            .map(|(_, address)| *address)
            .ok_or(Absence::Missing)
    }
    fn bytes(&self, address: u32, length: usize) -> Result<&'a [u8]> {
        self.raw
            .at(UserVa(address), length)
            .map_err(|_| Absence::Malformed)
    }
    fn float_at(&self, address: u32) -> Result<f32> {
        let mut bytes = [0; 4];
        bytes.copy_from_slice(self.bytes(address, 4)?);
        let value = f32::from_le_bytes(bytes);
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    }
    fn float(&self, routine: Routine, form: Form, nth: usize) -> Result<f32> {
        self.float_at(self.address(routine, form, nth)?)
    }
    /// Two places that use one input must name the same value.
    fn agreed(&self, first: f32, routine: Routine, form: Form, nth: usize) -> Result<f32> {
        let second = self.float(routine, form, nth)?;
        (first.to_bits() == second.to_bits())
            .then_some(first)
            .ok_or(Absence::Malformed)
    }

    fn classes(&self) -> Result<ValuationClasses> {
        // The loads in code order: the fallback, then each switch block.
        let load = |nth| self.float(Routine::Classify, Form::Load, nth);
        let fallback = load(0)?;
        let mut by_class = [[fallback; 3]; 10];
        for (class, size, nth) in CLASS_LOADS {
            by_class[class][size - 2] = load(nth)?;
        }
        Ok(ValuationClasses {
            by_class,
            last_class: load(25)?,
            fallback,
        })
    }

    fn limits(&self) -> Result<ValuationLimits> {
        use {Form::*, Routine::*};
        let final_percent = self.float(Evaluate, Multiply, 0)?;
        Ok(ValuationLimits {
            reduction_percent: self.float(Affordability, Multiply, 0)?,
            reduced_floor: self.float(Affordability, Compare, 0)?,
            budget_weight: self.float(FinalBudget, Multiply, 0)?,
            first_state_scale: self.float(FinalBudget, Multiply, 1)?,
            second_state_scale: self.float(FinalBudget, Multiply, 2)?,
            budget_cap_scale: self.float(FinalBudget, Multiply, 3)?,
            final_percent: self.agreed(final_percent, Evaluate, Multiply, 1)?,
        })
    }

    fn scores(&self) -> Result<ValuationScores> {
        use {Form::*, Routine::*};
        // Builds order the three size minima and the four-step chain that
        // follows differently. The chain's multiplies always come in adjacent
        // pairs and the minima never do.
        let multiplies = self.operands(Investment, Multiply)?;
        let first = multiplies.get(..7).ok_or(Absence::Missing)?;
        let (chain, minima): (Vec<_>, Vec<_>) = first.iter().partition(|(at, _)| {
            first
                .iter()
                .any(|(other, _)| other.abs_diff(*at) == Multiply.encoding().0.len() + 4)
        });
        let floats = |values: Vec<&(usize, u32)>| {
            values
                .into_iter()
                .map(|(_, address)| self.float_at(*address))
                .collect::<Result<Vec<_>>>()
        };
        let investment_minimum = floats(minima)?.try_into().map_err(|_| Absence::Malformed)?;
        let investment_scales = floats(chain)?.try_into().map_err(|_| Absence::Malformed)?;
        let double = self.bytes(self.address(Ownership, AddDouble, 0)?, 8)?;
        let mut bytes = [0; 8];
        bytes.copy_from_slice(double);
        let ownership_rank_rounding = f64::from_le_bytes(bytes);
        if !ownership_rank_rounding.is_finite() {
            return Err(Absence::Malformed);
        }
        let multiply = |routine, nth| self.float(routine, Multiply, nth);
        Ok(ValuationScores {
            investment_minimum,
            investment_scales,
            history_floor: self.float(History, ComparePop, 0)?,
            history_ratio_scale: multiply(History, 0)?,
            history_score_scale: multiply(History, 1)?,
            ownership_area_scales: [
                multiply(Ownership, 0)?,
                multiply(Ownership, 1)?,
                multiply(Ownership, 2)?,
                multiply(Ownership, 3)?,
            ],
            ownership_rank_offset: self.float(Ownership, Add, 0)?,
            ownership_rank_rounding,
            ownership_cost_scale: multiply(Ownership, 4)?,
            ownership_cost_offset: self.float(Ownership, Add, 1)?,
            liquidity_cap: self.float(Liquidity, Compare, 0)?,
            liquidity_ratio_scale: multiply(Liquidity, 0)?,
            liquidity_cash_scale: multiply(Liquidity, 1)?,
            liquidity_gain_percent: multiply(Liquidity, 2)?,
            liquidity_shortage_percent: multiply(Liquidity, 3)?,
            lease_urgency: [
                multiply(Lease, 0)?,
                multiply(Lease, 1)?,
                multiply(Lease, 2)?,
                multiply(Lease, 3)?,
            ],
            lease_percent: multiply(Lease, 4)?,
            poll_scale: multiply(Poll, 0)?,
        })
    }

    fn targets(&self) -> Result<TargetParameters> {
        use {Form::*, Routine::*};
        // The income weight is compiled twice into the strategic routine.
        let income_percent = self.float(Strategic, Multiply, 0)?;
        let income_floor = self.float(Strategic, Compare, 0)?;
        let utility_percent = self.float(Utility, Multiply, 0)?;
        self.agreed(utility_percent, Utility, Multiply, 1)?;
        // Each table is read from its last word downward; the routine selects
        // the transport table first.
        let table = |nth| -> Result<[u32; 4]> {
            let last = self.address(Utility, IndexedWord, nth)?;
            let bytes = self.bytes(last.checked_sub(12).ok_or(Absence::Malformed)?, 16)?;
            let mut ids = [0; 4];
            for (index, id) in ids.iter_mut().enumerate() {
                let mut word = [0; 4];
                word.copy_from_slice(&bytes[12 - index * 4..16 - index * 4]);
                *id = u32::from_le_bytes(word);
                if *id >= 52 {
                    return Err(Absence::Malformed);
                }
            }
            Ok(ids)
        };
        Ok(TargetParameters {
            shortfall_base: self.float(Strategic, Load, 0)?,
            income_percent: self.agreed(income_percent, Strategic, Multiply, 1)?,
            income_floor: self.agreed(income_floor, Strategic, Compare, 1)?,
            surplus_bias: self.float(Strategic, Subtract, 0)?,
            cutoff_scale: self.float(Targets, Multiply, 0)?,
            history_start: self.float(HistoryStart, Load, 0)?,
            utility_percent: self.agreed(utility_percent, Utility, Multiply, 2)?,
            utility_categories: [table(1)?, table(0)?],
        })
    }

    fn candidates(&self) -> Result<CandidateParameters> {
        use {Form::*, Routine::*};
        let flags = |nth| -> Result<[bool; 31]> {
            let bytes = self.bytes(self.address(Coverage, IndexedByte, nth)?, 31)?;
            let mut selectors = [false; 31];
            for (selector, byte) in selectors.iter_mut().zip(bytes) {
                // Two-way switch selectors.
                *selector = match byte {
                    0 => false,
                    1 => true,
                    _ => return Err(Absence::Malformed),
                };
            }
            Ok(selectors)
        };
        // The routine indexes the activity byte of 28-byte rows with minus one.
        let unnamed = self
            .address(Coverage, ScaledByte, 0)?
            .checked_sub(28)
            .ok_or(Absence::Malformed)?;
        Ok(CandidateParameters {
            acquisition_bias: self.float(Acquisition, Add, 0)?,
            acquisition_percent: self.float(Acquisition, Multiply, 0)?,
            acquisition_whole: self.float(Acquisition, Add, 1)?,
            acquisition_margin: self.float(Acquisition, Add, 2)?,
            acquisition_threshold_percent: self.float(Acquisition, Multiply, 1)?,
            housing_ratio_scale: self.float(Housing, Multiply, 0)?,
            housing_chance_scale: self.float(Housing, Multiply, 1)?,
            housing_threshold_scale: self.float(Housing, Multiply, 2)?,
            housing_threshold_percent: self.float(Housing, Multiply, 3)?,
            housing_threshold_offset: self.float(Housing, Add, 0)?,
            housing_cash_floor: self.float(Housing, ComparePop, 0)?,
            rank_divisor_offset: self.float(Rank, Subtract, 0)?,
            rank_multiplier: self.float(Rank, ReverseDivide, 0)?,
            rank_position_offset: self.float(Rank, Add, 0)?,
            rank_limit_percent: self.float(RankLimit, Multiply, 0)?,
            fill_start: self.float(Fill, Load, 0)?,
            fill_resident_weight: self.float(Fill, Add, 0)?,
            fill_ratio_scale: self.float(Fill, Multiply, 0)?,
            fill_percent_scale: self.float(Fill, Multiply, 1)?,
            fill_prestige_limit: self.float(Fill, ComparePop, 0)?,
            build_gate_scale: self.float(BuildGate, Multiply, 0)?,
            build_gate_threshold: self.float(BuildGate, ComparePop, 0)?,
            buy_gate_scale: self.float(BuyGate, Multiply, 0)?,
            buy_gate_threshold: self.float(BuyGate, ComparePop, 0)?,
            // A day selector of zero counts; a night selector of zero skips.
            counts_by_day: flags(0)?.map(|selector| !selector),
            counts_by_night: flags(1)?,
            unnamed_commodity_active: self.bytes(unnamed, 1)?[0] != 0,
            coverage_scale: self.float(Coverage, Multiply, 0)?,
        })
    }

    fn templates(&self) -> Result<StrategyTemplates> {
        let bytes = self.bytes(self.address(Routine::Stage, Form::ScaledRow, 0)?, 7 * 788)?;
        let mut rows = [[0; 788]; 7];
        for (row, source) in rows.iter_mut().zip(bytes.chunks_exact(788)) {
            row.copy_from_slice(source);
        }
        Ok(StrategyTemplates { rows })
    }
}

/// Switch class, group size and the ordinal of the load that supplies it.
const CLASS_LOADS: [(usize, usize, usize); 22] = [
    (0, 4, 7),
    (1, 2, 1),
    (1, 3, 2),
    (1, 4, 3),
    (2, 2, 4),
    (2, 3, 5),
    (2, 4, 6),
    (3, 3, 8),
    (3, 4, 9),
    (4, 2, 10),
    (4, 3, 11),
    (4, 4, 7),
    (6, 2, 13),
    (6, 3, 14),
    (6, 4, 15),
    (7, 4, 12),
    (8, 2, 19),
    (8, 3, 20),
    (8, 4, 21),
    (9, 2, 22),
    (9, 3, 23),
    (9, 4, 24),
];

pub(super) struct Products {
    pub classes: Result<ValuationClasses>,
    pub limits: Result<ValuationLimits>,
    pub scores: Result<ValuationScores>,
    pub targets: Result<TargetParameters>,
    pub candidates: Result<CandidateParameters>,
    pub templates: Result<StrategyTemplates>,
}

pub(super) fn discover(raw: &RawPe<'_>) -> Products {
    match Located::new(raw) {
        Ok(located) => Products {
            classes: located.classes(),
            limits: located.limits(),
            scores: located.scores(),
            targets: located.targets(),
            candidates: located.candidates(),
            templates: located.templates(),
        },
        Err(reason) => Products {
            classes: Err(reason),
            limits: Err(reason),
            scores: Err(reason),
            targets: Err(reason),
            candidates: Err(reason),
            templates: Err(reason),
        },
    }
}

#[cfg(test)]
mod tests;
