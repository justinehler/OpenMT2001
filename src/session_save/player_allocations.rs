//! Recover constructor identities without replaying transient inbox allocations.
use super::{Input, word};
use crate::save::{SaveFile, SavedPlayer, extension};

pub(crate) struct PlayerAllocations {
    pub references: Vec<u32>,
    pub arena_end: u32,
    pub retains_auction: bool,
}

pub(crate) fn native_player_allocations(
    save: &SaveFile<'_>,
) -> Result<Option<PlayerAllocations>, String> {
    let Some(ext) = extension::Extension::parse(save)? else {
        return Ok(None);
    };
    ext.validate_runtime_section_set()?;
    let mut runtime = Input::new(ext.required(3)?);
    runtime.take(32)?;
    let arena_end = runtime.word()?;
    let references = references(ext.required(2)?, &save.players()?, arena_end)?;
    Ok(Some(PlayerAllocations {
        references,
        arena_end,
        retains_auction: ext.records.contains_key(&14),
    }))
}

fn references(
    bytes: &[u8],
    native: &[SavedPlayer<'_>],
    arena_end: u32,
) -> Result<Vec<u32>, String> {
    let mut input = Input::new(bytes);
    let count = input.word()? as usize;
    if count != native.len() || count > 6 {
        return Err("V2 player roster differs from native records".into());
    }
    let manager = input.take(40)?;
    if word(manager, 8) as usize != count {
        return Err("V2 player manager count differs from native records".into());
    }
    let current = input.word()?;
    let mut references = Vec::with_capacity(count);
    let mut ranges = Vec::new();
    let mut constructor_end = 0x20000000;
    for (slot, native) in native.iter().enumerate() {
        let reference = input.word()?;
        let saved = input.blob()?;
        let size: u32 = match word(native.bytes, 0x150) {
            0 => 0x224,
            1 | 2 => 0x1e50,
            _ => return Err("invalid player constructor kind".into()),
        };
        if saved.len() != size as usize || saved.get(4..444) != Some(native.bytes.as_slice()) {
            return Err("V2/native player account or constructor size disagrees".into());
        }
        let account = reference
            .checked_add((size + 0xfff) & !0xfff)
            .ok_or("V2 player allocation overflow")?;
        let command = account
            .checked_add(0x1000)
            .ok_or("V2 player allocation overflow")?;
        if reference < constructor_end
            || word(manager, 0x10 + slot * 4) != reference
            || word(saved, 0x21c) != account
            || word(saved, 0x210) != command
        {
            return Err("V2 player constructor identities disagree".into());
        }
        constructor_end = command
            .checked_add(0x1000)
            .ok_or("V2 player allocation overflow")?;
        ranges.push((reference, reference + size));
        let auxiliaries = input.word()?;
        if auxiliaries > 4096 {
            return Err("V2 player auxiliary count exceeds retained bound".into());
        }
        let mut has_account = false;
        let mut has_command = false;
        for _ in 0..auxiliaries {
            let auxiliary = input.word()?;
            input.take(48)?;
            let end = auxiliary
                .checked_add(48)
                .ok_or("V2 player allocation overflow")?;
            ranges.push((auxiliary, end));
            has_account |= auxiliary == account;
            has_command |= auxiliary == command;
        }
        if !has_account || !has_command {
            return Err("V2 player constructor auxiliary is absent".into());
        }
        references.push(reference);
    }
    input.end()?;
    if arena_end < constructor_end {
        return Err("V2 player constructors leave the saved arena".into());
    }
    ranges.sort_unstable();
    let mut end = 0x20000000;
    for (start, next) in ranges {
        if start < end || next > arena_end {
            return Err("V2 player allocations overlap or leave the saved arena".into());
        }
        end = next;
    }
    if !references.contains(&current) {
        return Err("V2 current player is absent from restored roster".into());
    }
    Ok(references)
}

pub(super) fn validate_runtime_allocation(
    reference: u32,
    size: usize,
    arena_end: u32,
) -> Result<(), String> {
    let end = u32::try_from(size)
        .ok()
        .and_then(|size| reference.checked_add(size));
    if reference < 0x20000000 || end.is_none_or(|end| end > arena_end) {
        return Err("V2 runtime allocation leaves the saved arena".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_save::{Output, put};

    fn record(second: u32) -> (Vec<u8>, [[u8; 440]; 2]) {
        let native = [[0; 440]; 2];
        let mut manager = [0; 40];
        put(&mut manager, 8, 2);
        put(&mut manager, 16, 0x20000000);
        put(&mut manager, 20, second);
        let mut out = Output(Vec::new());
        out.word(2);
        out.0.extend_from_slice(&manager);
        out.word(0x20000000);
        for reference in [0x20000000, second] {
            let mut player = vec![0; 0x224];
            put(&mut player, 0x21c, reference + 0x1000);
            put(&mut player, 0x210, reference + 0x2000);
            out.word(reference);
            out.blob(&player).unwrap();
            out.word(2);
            for auxiliary in [reference + 0x1000, reference + 0x2000] {
                out.word(auxiliary);
                out.0.extend_from_slice(&[0; 48]);
            }
        }
        (out.0, native)
    }

    fn check(bytes: &[u8], rows: &[[u8; 440]; 2]) -> Result<Vec<u32>, String> {
        let metadata = [0; 48];
        let native: Vec<_> = rows
            .iter()
            .map(|bytes| SavedPlayer {
                metadata: &metadata,
                bytes,
            })
            .collect();
        references(bytes, &native, 0x20010000)
    }

    #[test]
    fn player_identities_survive_consumed_inbox_allocations_between_constructors() {
        // A held-card reply allocates 48 bytes before the next player. Once
        // consumed, that inbox node is gone; its displacement remains valid.
        let (bytes, native) = record(0x20003030);
        assert_eq!(check(&bytes, &native).unwrap(), [0x20000000, 0x20003030]);
    }

    #[test]
    fn player_identities_preserve_legacy_contiguous_constructors() {
        let (bytes, native) = record(0x20003000);
        assert_eq!(check(&bytes, &native).unwrap(), [0x20000000, 0x20003000]);
    }

    #[test]
    fn player_identities_reject_overlapping_constructors_and_native_disagreement() {
        let (bytes, mut native) = record(0x20002030);
        assert!(check(&bytes, &native).unwrap_err().contains("identities"));
        let (bytes, _) = record(0x20003030);
        native[0][0] = 1;
        assert!(check(&bytes, &native).unwrap_err().contains("account"));
        native[0][0] = 0;
        native[0][0x150] = 1;
        assert!(check(&bytes, &native).unwrap_err().contains("size"));
    }

    #[test]
    fn player_identities_reject_invalid_manager_auxiliary_and_arena_bounds() {
        let (mut bytes, native) = record(0x20003030);
        // Manager count and each constructor-owned auxiliary must agree with
        // the native roster before any constructor can use these identities.
        put(&mut bytes, 4 + 8, 3);
        assert!(
            check(&bytes, &native)
                .unwrap_err()
                .contains("manager count")
        );
        put(&mut bytes, 4 + 8, 2);
        put(&mut bytes, 56 + 0x21c, 0x20001030);
        assert!(check(&bytes, &native).unwrap_err().contains("identities"));
        let (bytes, native) = record(0x20003030);
        let metadata = [0; 48];
        let rows: Vec<_> = native
            .iter()
            .map(|bytes| SavedPlayer {
                metadata: &metadata,
                bytes,
            })
            .collect();
        assert!(
            references(&bytes, &rows, 0x20004000)
                .unwrap_err()
                .contains("arena")
        );
    }

    #[test]
    fn rewound_cursor_cannot_overlap_restored_runtime_allocations() {
        assert!(validate_runtime_allocation(0x20003000, 56, 0x20003038).is_ok());
        assert!(validate_runtime_allocation(0x20003000, 56, 0x20003030).is_err());
        assert!(validate_runtime_allocation(0x1fffffff, 12, 0x20003038).is_err());
        assert!(validate_runtime_allocation(0xfffffff0, 28, u32::MAX).is_err());
    }
}
