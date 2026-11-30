//! Scripted auction clicks use the same enabled controls as the windowed game.
use super::actions::Outcome;
use crate::fresh_city::{CommandAssets, Session};
use crate::live_host::Host;

pub(super) fn leave(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
) -> Result<Outcome, String> {
    let status = host.status(session);
    if status
        .auction
        .as_ref()
        .is_none_or(|auction| !auction.visible || auction.controls.buttons_enabled & 8 == 0)
    {
        return Ok(Outcome::Refused(
            "the auction no-bid button is not enabled".into(),
        ));
    }
    let player = usize::from(super::business_actions::local_owner(session)? - 1);
    let before = session.world.city.auction.controller.record;
    host.auction_button(session, assets, 3)?;
    let after = &session.world.city.auction.controller.record;
    let turn = |record: &[u8]| u32::from_le_bytes(record[0x58..0x5c].try_into().unwrap());
    Ok(Outcome::Applied(format!(
        "no-bid for player {player}, turn_before={}, turn_after={}, withdrawn_before={}, withdrawn_after={}",
        turn(&before),
        turn(after),
        before[0x12 + player * 12],
        after[0x12 + player * 12],
    )))
}
