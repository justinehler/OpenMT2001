//! Instruction shapes naming the AI strategy script names and plan records.
//! Each instruction keeps only its fixed leading opcode and addressing bytes;
//! all displacements, immediates, and addresses are wildcarded.
use super::{Pattern, Site};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Id {
    IdleScript,
    ModeThreeScript,
    ModeFourScript,
    PlanRecords,
}

/// 1.4 46723c.
pub(super) const IDLE_SCRIPT: Site = Site {
    id: Id::IdleScript,
    operand: 1,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "68........",
            "b9........",
            "e8........",
            "b0..",
            "c686..........",
            "c786................",
            "8886........",
        ],
    }],
};
/// 1.4 467277.
pub(super) const MODE_THREE_SCRIPT: Site = Site {
    id: Id::ModeThreeScript,
    operand: 1,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "68........",
            "eb..",
            "8b96........",
            "52",
            "6a..",
            "68........",
            "eb..",
        ],
    }],
};
/// 1.4 467287.
pub(super) const MODE_FOUR_SCRIPT: Site = Site {
    id: Id::ModeFourScript,
    operand: 1,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "68........",
            "eb..",
            "68........",
            "6a..",
            "6a..",
            "e8........",
            "83c4..",
        ],
    }],
};
/// 1.4 47b2a3.
pub(super) const PLAN_RECORDS: Site = Site {
    id: Id::PlanRecords,
    operand: 3,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "8d34..........",
            "b9........",
            "f3a5",
            "8b85........",
            "83cb..",
            "83f8..",
            "0f87........",
        ],
    }],
};

pub(super) const ALL: &[&Site] = &[
    &IDLE_SCRIPT,
    &MODE_THREE_SCRIPT,
    &MODE_FOUR_SCRIPT,
    &PLAN_RECORDS,
];
