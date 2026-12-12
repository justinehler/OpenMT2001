//! Random token and room-code byte generation using OS entropy when available
//! with a `std` `RandomState`-seeded fallback.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(1);

/// Fill `out` with random bytes suitable for room codes and lobby tokens.
pub(crate) fn fill_random_bytes(out: &mut [u8]) {
    #[cfg(unix)]
    if try_fill_urandom(out) {
        return;
    }
    fill_fallback(out);
}

#[cfg(unix)]
fn try_fill_urandom(out: &mut [u8]) -> bool {
    use std::fs::File;
    use std::io::Read;

    let Ok(mut file) = File::open("/dev/urandom") else {
        return false;
    };
    file.read_exact(out).is_ok()
}

fn fill_fallback(out: &mut [u8]) {
    let mut offset = 0;
    while offset < out.len() {
        let state = RandomState::new();
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let word = state.hash_one((seq, nanos, offset));
        let bytes = word.to_le_bytes();
        let take = (out.len() - offset).min(bytes.len());
        out[offset..offset + take].copy_from_slice(&bytes[..take]);
        offset += take;
    }
}

/// Generate a lowercase hex token of `byte_len * 2` characters.
pub(crate) fn random_hex_token(byte_len: usize) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = vec![0u8; byte_len];
    fill_random_bytes(&mut bytes);
    let mut out = String::with_capacity(byte_len * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Constant-time equality comparison for bearer tokens and host tokens.
pub(crate) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
