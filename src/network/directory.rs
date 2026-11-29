//! Frozen human peer addresses for a later authority migration.
use super::{Error, Result, SLOTS};
use std::net::SocketAddr;

/// Peer slot, monotonically increasing lobby admission rank, standby address.
pub type Entry = (u8, u64, SocketAddr);

pub fn successor(entries: &[Entry], still_connected: &[bool; SLOTS]) -> Option<u8> {
    entries
        .iter()
        .filter(|entry| still_connected.get(usize::from(entry.0)) == Some(&true))
        .min_by_key(|entry| entry.1)
        .map(|entry| entry.0)
}

pub(crate) fn validate(entries: &[Entry]) -> Result<()> {
    if entries.len() >= SLOTS {
        return Err(Error::Oversized);
    }
    for (index, &(slot, rank, address)) in entries.iter().enumerate() {
        if slot == 0
            || usize::from(slot) >= SLOTS
            || address.port() == 0
            || address.ip().is_unspecified()
            || address.ip().is_multicast()
            || entries[..index]
                .iter()
                .any(|entry| entry.0 == slot || entry.1 == rank)
        {
            return Err(Error::Peer);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn succession_uses_admission_rank_even_after_slot_reuse() {
        let entries = [
            (1, 8, "127.0.0.1:1234".parse().unwrap()),
            (4, 2, "127.0.0.1:5678".parse().unwrap()),
        ];
        let mut live = [true; SLOTS];
        assert_eq!(successor(&entries, &live), Some(4));
        live[4] = false;
        assert_eq!(successor(&entries, &live), Some(1));
        live[1] = false;
        assert_eq!(successor(&entries, &live), None);
    }
}
