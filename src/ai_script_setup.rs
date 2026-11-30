//! Scalar AiChars adapters. Profiles and linked players are borrowed from the
//! running roster for each invocation, including deferred script events.
use crate::{player_manager::Player, player_messages::Players};

pub(super) fn linked_player<'a>(
    profile: &[u8; 0x650],
    players: &'a mut impl Players,
) -> Result<&'a mut Player, String> {
    let reference = u32::from_le_bytes([profile[0], profile[1], profile[2], profile[3]]);
    let mut slot = 0;
    loop {
        let player = players.get(slot).ok_or("AI player link is unresolved")?;
        if reference != 0 && player.reference == reference {
            break;
        }
        slot += 1;
    }
    players
        .get_mut(slot)
        .ok_or("AI player link is unresolved".into())
}

pub(super) fn dispatch(
    profile: &mut [u8; 0x650],
    players: &mut impl Players,
    id: u32,
    values: &[f64],
) -> Result<Option<f64>, String> {
    use crate::economy::ftol_low_word;
    match id {
        // 4d6d60 writes the first low byte before converting/storing the second.
        14 => {
            profile[0x31] = ftol_low_word(values[0]) as u8;
            profile[0x32] = ftol_low_word(values[1]) as u8;
        }
        // 4d7760 sets one byte, preserving the others. Unknown flags do not
        // dereference the linked player. These retained flags have no current
        // engine consumers beyond player construction/save state.
        15 => {
            let at = match ftol_low_word(values[0]) {
                0 => 0x13c0,
                1 => 0x13c2,
                2 => 0x13c1,
                _ => return Ok(None),
            };
            *linked_player(profile, players)?
                .bytes
                .get_mut(at)
                .ok_or("AI debug flag player truncated")? = 1;
        }
        // 4d7700 stores the signed FTOL low DWORD without clamping.
        16 => profile[0xc..0x10].copy_from_slice(&ftol_low_word(values[0]).to_le_bytes()),
        // 4d7580 reads the live count, not the ownership allocation capacity.
        17 => {
            let count = linked_player(profile, players)?
                .bytes
                .get(0xb44..0xb46)
                .ok_or("AI business count player truncated")?;
            return Ok(Some(f64::from(u16::from_le_bytes([count[0], count[1]]))));
        }
        // 4d7a50 writes the difficulty used by the native controller's row
        // selection. Bootstrap may subsequently overwrite it in native order.
        18 => linked_player(profile, players)?
            .bytes
            .get_mut(0x13f4..0x13f8)
            .ok_or("AI difficulty player truncated")?
            .copy_from_slice(&ftol_low_word(values[0]).to_le_bytes()),
        _ => return Err("unknown AI setup binding".into()),
    }
    Ok(None)
}

#[cfg(test)]
#[path = "ai_script_setup_tests.rs"]
mod tests;
