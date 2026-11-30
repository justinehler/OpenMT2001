//! Instruction shapes around each use of an AI input. A step is one
//! instruction: its opcode and ModRM form, with `..` for every operand byte.
//! Each comment names the 1.4 instruction; some routines were compiled
//! differently by older builds and need a second shape.
use super::{Pattern, Site};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Id {
    RecoveredCash,
    ViableCash,
    CardCash,
    UtilityShare,
    LiquidationIncome,
    RecoveryIncome,
    LiquidationTrim,
    PerformanceMargin,
    PortfolioLand,
    SaleChance,
    RemovedProfit,
    RemovedValue,
    DemandDivisor,
    CashReserve,
    DemolitionMargin,
    HousingCash,
    HousingShare,
    HousingFloor,
    Footprint0,
    Footprint1,
    Footprint2,
    Footprint3,
    Floor0,
    Floor1,
    Floor2,
    Floor3,
    AuctionCash,
    AuctionMargin,
    RetryChance,
    RetryPremium,
    EvaluationScale,
    TakeoverCash,
    IdleScript,
    ModeThreeScript,
    ModeFourScript,
    PlanRecords,
    Railroads,
    Utilities,
}

/// 1.4 466cf1.
pub(super) const RECOVERED_CASH: Site = Site {
    id: Id::RecoveredCash,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8986........",
            "6a..",
            "8bce",
            "e8........",
            "389e........",
            "74..",
            "d946..",
            "d81d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47b929.
pub(super) const VIABLE_CASH: Site = Site {
    id: Id::ViableCash,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8b58..",
            "85db",
            "74..",
            "b1..",
            "d946..",
            "d8a6........",
            "da86........",
            "d81d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 46f076.
pub(super) const CARD_CASH: Site = Site {
    id: Id::CardCash,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "75..",
            "56",
            "e8........",
            "83c4..",
            "84c0",
            "74..",
            "d946..",
            "d81d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 4712a5.
pub(super) const UTILITY_SHARE: Site = Site {
    id: Id::UtilityShare,
    operand: 2,
    primary: &[
        Pattern {
            at: 0,
            steps: &[
                "d80d........",
                "d844....",
                "d95c....",
                "8bce",
                "4f",
                "83ee..",
                "83f9..",
            ],
        },
        Pattern {
            at: 0,
            steps: &[
                "d80d........",
                "dec1",
                "8bc2",
                "83ea..",
                "83e9..",
                "83f8..",
                "75..",
            ],
        },
    ],
    fallback: &[],
};
/// 1.4 47b989.
pub(super) const LIQUIDATION_INCOME: Site = Site {
    id: Id::LiquidationIncome,
    operand: 2,
    primary: &[Pattern {
        at: 10,
        steps: &[
            "c3",
            "33c0",
            "57",
            "8a86........",
            "bf........",
            "8a0c..........",
            "84c9",
            "75..",
            "bf........",
            "d986........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47bf40.
pub(super) const RECOVERY_INCOME: Site = Site {
    id: Id::RecoveryIncome,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "33c0",
            "8a85........",
            "8a0c..........",
            "84c9",
            "74..",
            "be........",
            "d985........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47506d.
pub(super) const LIQUIDATION_TRIM: Site = Site {
    id: Id::LiquidationTrim,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "e8........",
            "83c4..",
            "85ed",
            "7e..",
            "8bfe",
            "8bdd",
            "db06",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 4724c5.
pub(super) const PERFORMANCE_MARGIN: Site = Site {
    id: Id::PerformanceMargin,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "eb..",
            "68........",
            "6a..",
            "6a..",
            "e8........",
            "83c4..",
            "db44....",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 475578.
pub(super) const PORTFOLIO_LAND: Site = Site {
    id: Id::PortfolioLand,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8d74....",
            "8b06",
            "8d14..",
            "c1e2..",
            "2bd0",
            "8d0c..........",
            "e8........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 467d10.
pub(super) const SALE_CHANCE: Site = Site {
    id: Id::SaleChance,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "c1e8..",
            "c1e2..",
            "25........",
            "8954....",
            "99",
            "db44....",
            "f7f9",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 464443.
pub(super) const REMOVED_PROFIT: Site = Site {
    id: Id::RemovedProfit,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "0fbf41..",
            "8d14..",
            "8d14..",
            "8d14..",
            "8d04..",
            "d804..........",
            "d941..",
            "dc0d........",
            "dec1",
            "d80d........",
            "c3",
            "90",
        ],
    }],
    fallback: &[],
};
/// 1.4 46444b.
pub(super) const REMOVED_VALUE: Site = Site {
    id: Id::RemovedValue,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8d14..",
            "8d14..",
            "8d04..",
            "d804..........",
            "d941..",
            "dc0d........",
            "dec1",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 476f8b.
pub(super) const DEMAND_DIVISOR: Site = Site {
    id: Id::DemandDivisor,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8b86........",
            "50",
            "e8........",
            "db05........",
            "05........",
            "83c4..",
            "8944....",
            "d83d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 476b45.
pub(super) const CASH_RESERVE: Site = Site {
    id: Id::CashReserve,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "90",
            "90",
            "8b44....",
            "6683b8..........",
            "73..",
            "db44....",
            "d940..",
            "d825........",
        ],
    }],
    fallback: &[],
};
/// 1.4 468891.
pub(super) const DEMOLITION_MARGIN: Site = Site {
    id: Id::DemolitionMargin,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "e8........",
            "83c4..",
            "83f8..",
            "7e..",
            "8bce",
            "e8........",
            "d954....",
            "d805........",
        ],
    }],
    fallback: &[],
};
/// 1.4 46895a.
pub(super) const HOUSING_CASH: Site = Site {
    id: Id::HousingCash,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "e8........",
            "83c4..",
            "84c0",
            "0f85........",
            "83fe..",
            "0f8c........",
            "d945..",
            "d81d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 468989.
pub(super) const HOUSING_SHARE: Site = Site {
    id: Id::HousingShare,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "b9........",
            "8a85........",
            "50",
            "e8........",
            "85c0",
            "0f84........",
            "d945..",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 468a35.
pub(super) const HOUSING_FLOOR: Site = Site {
    id: Id::HousingFloor,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "894c....",
            "8954....",
            "897c....",
            "e8........",
            "8944....",
            "db44....",
            "d945..",
            "d805........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47409d.
pub(super) const FOOTPRINT_0: Site = Site {
    id: Id::Footprint0,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "50",
            "33f6",
            "e8........",
            "05........",
            "83c4..",
            "8944....",
            "db44....",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 4740a3.
pub(super) const FOOTPRINT_1: Site = Site {
    id: Id::Footprint1,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "33f6",
            "e8........",
            "05........",
            "83c4..",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 4740a9.
pub(super) const FOOTPRINT_2: Site = Site {
    id: Id::Footprint2,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "e8........",
            "05........",
            "83c4..",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 4740af.
pub(super) const FOOTPRINT_3: Site = Site {
    id: Id::Footprint3,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "05........",
            "83c4..",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47411a.
pub(super) const FLOOR_0: Site = Site {
    id: Id::Floor0,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "8b44....",
            "50",
            "e8........",
            "83c4..",
            "05........",
            "8944....",
            "db44....",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 474120.
pub(super) const FLOOR_1: Site = Site {
    id: Id::Floor1,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "50",
            "e8........",
            "83c4..",
            "05........",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 474126.
pub(super) const FLOOR_2: Site = Site {
    id: Id::Floor2,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "e8........",
            "83c4..",
            "05........",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 47412c.
pub(super) const FLOOR_3: Site = Site {
    id: Id::Floor3,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "83c4..",
            "05........",
            "8944....",
            "db44....",
            "d80d........",
            "d80d........",
            "d80d........",
            "d80d........",
        ],
    }],
    fallback: &[],
};
/// 1.4 477cdf.
pub(super) const AUCTION_CASH: Site = Site {
    id: Id::AuctionCash,
    operand: 2,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "d81d........",
            "dfe0",
            "f6c4..",
            "0f85........",
            "8b15........",
            "53",
            "55",
        ],
    }],
    fallback: &[Pattern {
        at: 7,
        steps: &[
            "8986........",
            "6a..",
            "8bce",
            "e8........",
            "389e........",
            "74..",
            "d946..",
            "d81d........",
        ],
    }],
};
/// 1.4 477d47.
pub(super) const AUCTION_MARGIN: Site = Site {
    id: Id::AuctionMargin,
    operand: 2,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "d805........",
            "d85c....",
            "5d",
            "5b",
            "dfe0",
            "f6c4..",
            "74..",
        ],
    }],
    fallback: &[],
};
/// 1.4 477df7.
pub(super) const RETRY_CHANCE: Site = Site {
    id: Id::RetryChance,
    operand: 2,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "d80d........",
            "e8........",
            "8b96........",
            "8bc8",
            "0faf96........",
            "8b86........",
            "bf........",
        ],
    }],
    fallback: &[Pattern {
        at: 0,
        steps: &[
            "d805........",
            "d999........",
            "8a86........",
            "84c0",
            "0f84........",
            "a0........",
            "84c0",
        ],
    }],
};
/// 1.4 477ec9.
pub(super) const RETRY_PREMIUM: Site = Site {
    id: Id::RetryPremium,
    operand: 2,
    primary: &[Pattern {
        at: 0,
        steps: &[
            "d80d........",
            "d95c....",
            "e8........",
            "d844....",
            "e8........",
            "8b0d........",
            "5b",
        ],
    }],
    fallback: &[Pattern {
        at: 5,
        steps: &[
            "90",
            "90",
            "d944....",
            "d80d........",
            "d95c....",
            "d905........",
            "d944....",
        ],
    }],
};
/// 1.4 46d967.
pub(super) const EVALUATION_SCALE: Site = Site {
    id: Id::EvaluationScale,
    operand: 2,
    primary: &[
        Pattern {
            at: 0,
            steps: &[
                "d80d........",
                "d944....",
                "d80d........",
                "dec1",
                "d9c0",
                "e8........",
                "8b54....",
            ],
        },
        Pattern {
            at: 0,
            steps: &[
                "d80d........",
                "d944....",
                "d80d........",
                "dec1",
                "d9c0",
                "d91a",
                "83c4..",
            ],
        },
    ],
    fallback: &[],
};
/// 1.4 469029.
pub(super) const TAKEOVER_CASH: Site = Site {
    id: Id::TakeoverCash,
    operand: 2,
    primary: &[Pattern {
        at: 7,
        steps: &[
            "03fa",
            "4d",
            "75..",
            "33d2",
            "3bfa",
            "0f84........",
            "d946..",
            "d81d........",
        ],
    }],
    fallback: &[],
};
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
    fallback: &[],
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
    fallback: &[],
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
    fallback: &[],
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
    fallback: &[],
};
/// 1.4 471367.
pub(super) const RAILROADS: Site = Site {
    id: Id::Railroads,
    operand: 2,
    primary: &[
        Pattern {
            at: 0,
            steps: &[
                "8b88........",
                "eb..",
                "8b88........",
                "8d2c..",
                "c1e5..",
                "2be9",
                "0fbe0c..........",
            ],
        },
        Pattern {
            at: 0,
            steps: &[
                "8b81........",
                "eb..",
                "8b81........",
                "8d2c..",
                "c1e5..",
                "2be8",
                "0fbe2c..........",
            ],
        },
    ],
    fallback: &[],
};
/// 1.4 47136f.
pub(super) const UTILITIES: Site = Site {
    id: Id::Utilities,
    operand: 2,
    primary: &[
        Pattern {
            at: 0,
            steps: &[
                "8b88........",
                "8d2c..",
                "c1e5..",
                "2be9",
                "0fbe0c..........",
                "3bf1",
                "75..",
            ],
        },
        Pattern {
            at: 0,
            steps: &[
                "8b81........",
                "8d2c..",
                "c1e5..",
                "2be8",
                "0fbe2c..........",
                "3bfd",
                "75..",
            ],
        },
    ],
    fallback: &[],
};
pub(super) const ALL: &[Site] = &[
    RECOVERED_CASH,
    VIABLE_CASH,
    CARD_CASH,
    UTILITY_SHARE,
    LIQUIDATION_INCOME,
    RECOVERY_INCOME,
    LIQUIDATION_TRIM,
    PERFORMANCE_MARGIN,
    PORTFOLIO_LAND,
    SALE_CHANCE,
    REMOVED_PROFIT,
    REMOVED_VALUE,
    DEMAND_DIVISOR,
    CASH_RESERVE,
    DEMOLITION_MARGIN,
    HOUSING_CASH,
    HOUSING_SHARE,
    HOUSING_FLOOR,
    FOOTPRINT_0,
    FOOTPRINT_1,
    FOOTPRINT_2,
    FOOTPRINT_3,
    FLOOR_0,
    FLOOR_1,
    FLOOR_2,
    FLOOR_3,
    AUCTION_CASH,
    AUCTION_MARGIN,
    RETRY_CHANCE,
    RETRY_PREMIUM,
    EVALUATION_SCALE,
    TAKEOVER_CASH,
    IDLE_SCRIPT,
    MODE_THREE_SCRIPT,
    MODE_FOUR_SCRIPT,
    PLAN_RECORDS,
    RAILROADS,
    UTILITIES,
];
