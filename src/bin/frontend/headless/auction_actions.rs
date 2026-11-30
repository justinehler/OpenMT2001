//! Scripted auction clicks use the same enabled controls as the windowed game.
use super::actions::Outcome;
use crate::fresh_city::{CommandAssets, Session};
use crate::live_host::Host;

pub(super) fn leave(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
) -> Result<Outcome, String> {
    if !host.auction_button_enabled(3) {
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

pub(super) fn apply(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    action: &super::actions::Action,
) -> Result<Outcome, String> {
    use super::actions::Action;
    let (button, increment) = match action {
        Action::AuctionLeave => return leave(host, session, assets),
        Action::AuctionBid { increment } => (bid_button(*increment)?, Some(*increment)),
        Action::AuctionPass => (4, None),
        _ => return Err("not an auction control action".into()),
    };
    if !host.auction_button_enabled(button) {
        return Ok(Outcome::Refused("the auction button is not enabled".into()));
    }
    let player = usize::from(super::business_actions::local_owner(session)? - 1);
    let before = session.world.city.auction.controller.record;
    let word = |record: &[u8], at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    let amount = increment.map(|step| word(&before, 0x6c).wrapping_add(step));
    let affordable = if let Some(amount) = amount {
        let allowance = assets
            .image
            .game_data()?
            .get(openmt2001::game_data::economy::CONSTRUCTION_ALLOWANCE)
            .map_err(|error| error.to_string())?
            .amount;
        openmt2001::construction::affordable(
            session.world.ledgers.players[player].cash,
            allowance,
            amount as i32 as f32,
            false,
        )
    } else {
        true
    };
    let timer_before = host.auction.as_ref().unwrap().controls.timer.remaining;
    host.auction_button(session, assets, button)?;
    let after = &session.world.city.auction.controller.record;
    let detail = format!(
        "player={player}, button={button}, amount={}, turn_before={}, turn_after={}, bid_before={}, bid_after={}, passed_before={}, passed_after={}, price_before={}, price_after={}, timer_before={timer_before}, timer_after={}",
        amount.unwrap_or(0),
        word(&before, 0x58),
        word(after, 0x58),
        word(&before, 12 + player * 12),
        word(after, 12 + player * 12),
        before[16 + player * 12],
        after[16 + player * 12],
        word(&before, 0x6c),
        word(after, 0x6c),
        host.auction.as_ref().unwrap().controls.timer.remaining
    );
    Ok(if affordable {
        Outcome::Applied(detail)
    } else {
        Outcome::Refused(detail)
    })
}

fn bid_button(increment: u32) -> Result<u32, String> {
    match increment {
        50 => Ok(0),
        100 => Ok(1),
        500 => Ok(2),
        _ => Err("bid increment must be 50, 100 or 500".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bid_controls_keep_authored_increments_and_refuse_unaffordable_bid() {
        for (increment, button) in [(50, 0), (100, 1), (500, 2)] {
            assert_eq!(bid_button(increment).unwrap(), button);
            for affordable in [false, true] {
                let mut controls = openmt2001::auction_controls::State {
                    buttons_enabled: 31,
                    ..Default::default()
                };
                controls.timer.remaining = 123;
                let mut commands = vec![];
                controls
                    .button(button, 0, 0, 700, |call| {
                        match call {
                            openmt2001::auction_controls::Call::Affordable(amount) => {
                                assert_eq!(amount, (700 + increment) as f32);
                                return Ok(affordable);
                            }
                            openmt2001::auction_controls::Call::Action(command) => {
                                commands.push(command)
                            }
                            _ => (),
                        }
                        Ok(true)
                    })
                    .unwrap();
                assert_eq!(commands.len(), usize::from(affordable));
                if affordable {
                    assert_eq!(
                        (commands[0].action, commands[0].amount),
                        (0, 700 + increment)
                    );
                }
                assert_eq!(controls.timer.remaining, if affordable { 800 } else { 123 });
            }
        }
        assert!(bid_button(75).is_err());
    }
    #[test]
    fn pass_is_an_interface_action_distinct_from_withdrawal() {
        let parse = super::super::actions::Script::parse;
        let script =
            parse("39975 auction-bid 100\n40000 auction-pass\n40100 auction-leave").unwrap();
        assert!(
            script
                .actions
                .iter()
                .all(|action| action.action.is_auction())
        );
        assert!(super::super::business_actions::validate_local(&script).is_ok());
        assert!(parse("39975 auction-bid 75").is_err());
        assert!(
            super::super::business_actions::validate_local(
                &parse("39975 auction-pass\n40000 sell 30").unwrap()
            )
            .is_ok()
        );
        let mut controls = openmt2001::auction_controls::State {
            buttons_enabled: 31,
            ..Default::default()
        };
        let mut actions = vec![];
        controls
            .button(4, 0, 0, 700, |call| {
                if let openmt2001::auction_controls::Call::Action(command) = call {
                    actions.push(command.action);
                }
                Ok(true)
            })
            .unwrap();
        assert_eq!(actions, [1]);
    }
}
