//! Board block-id sets for utilities and parks, and utility account indices.

/// Board block indices for the four city utilities (telecom, gas, water,
/// electrical), ordered to match `economy::Utilities`.
pub const UTILITY_BLOCKS: [usize; 4] = [2, 35, 39, 42];

/// Board block indices for the seven park blocks.
pub const PARK_BLOCKS: [usize; 7] = [14, 19, 47, 48, 49, 50, 51];

/// Ledger account indices for utility owner income, in `UTILITY_BLOCKS` order.
pub const UTILITY_INCOME_ACCOUNTS: [usize; 4] = [28, 27, 25, 26];

/// Ledger account indices for utility expense debits, in `UTILITY_BLOCKS`
/// order.
pub const UTILITY_EXPENSE_ACCOUNTS: [usize; 4] = [7, 6, 4, 5];
