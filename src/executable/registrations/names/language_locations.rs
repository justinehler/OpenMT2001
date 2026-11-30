//! Whole-file identities, source addresses and extents only; no symbol payload.
use sha2::{Digest, Sha256};

use super::{RawPe, UserVa};

pub(super) const LOCATIONS: &[(&str, u32, usize)] = &[
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        0x4d6935,
        91,
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        0x4d84d5,
        95,
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        0x4db555,
        97,
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        0x4dc6f5,
        97,
    ),
];

pub(super) fn known(raw: &RawPe<'_>) -> Option<(UserVa, usize)> {
    let digest = format!("{:x}", Sha256::digest(raw.file_bytes()));
    LOCATIONS
        .iter()
        .find_map(|&(hash, start, count)| (hash == digest).then_some((UserVa(start), count)))
}
