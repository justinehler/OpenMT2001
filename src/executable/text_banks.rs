//! Complete-file identities and canonical/native row offsets only.
//! No text payload, row digests or row-length signatures are shipped.
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug)]
pub(crate) struct OffsetRun {
    pub canonical: u32,
    pub native: u32,
    pub count: u32,
}

pub(super) fn offset_runs(off: &[u8], bin: &[u8]) -> Option<&'static [OffsetRun]> {
    let off_hash = format!("{:x}", Sha256::digest(off));
    let bin_hash = format!("{:x}", Sha256::digest(bin));
    BANKS
        .iter()
        .find(|bank| off_hash == bank.0 && bin_hash == bank.1)
        .map(|bank| bank.2)
}

const BANKS: &[(&str, &str, &[OffsetRun])] = &[
    // v10: validated complete US OFF/BIN pair.
    (
        "e82a0cc31cb2a733bad6aef00272e077f7177afc622ce97b0f8f99b1792b1a29",
        "f0f421a27968db4a655aa0aecdb380cb7c31d79e14644712ee3efbc7a85bfeee",
        &[
            OffsetRun {
                canonical: 0,
                native: 0,
                count: 23,
            },
            OffsetRun {
                canonical: 25,
                native: 23,
                count: 1561,
            },
            OffsetRun {
                canonical: 1587,
                native: 1584,
                count: 180,
            },
            OffsetRun {
                canonical: 1770,
                native: 1764,
                count: 456,
            },
            OffsetRun {
                canonical: 2241,
                native: 2220,
                count: 208,
            },
        ],
    ),
    // v12: validated complete US OFF/BIN pair.
    (
        "67d0007cddd278c778106dbafdd4c0e1a53007dc5bf4ce46d681190634160213",
        "d9da08fa04ed24414a1b4c118838946b176e55b3d57cf2a1fb125a5a15c046ac",
        &[
            OffsetRun {
                canonical: 0,
                native: 0,
                count: 2226,
            },
            OffsetRun {
                canonical: 2226,
                native: 2227,
                count: 5,
            },
            OffsetRun {
                canonical: 2241,
                native: 2232,
                count: 208,
            },
        ],
    ),
];

/// The executable's declared IDs and the bank's rows have separate identities.
/// Select source IDs only by a complete executable, never by the installed bank.
pub(super) fn executable_runs(bytes: &[u8]) -> Option<&'static [OffsetRun]> {
    let hash = format!("{:x}", Sha256::digest(bytes));
    match hash.as_str() {
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95" => Some(BANKS[0].2),
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d" => Some(BANKS[1].2),
        _ => None,
    }
}
