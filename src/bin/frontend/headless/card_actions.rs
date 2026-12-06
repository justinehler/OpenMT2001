//! Production human card panel and target selection for local saves.
use super::actions::Outcome;
use crate::fresh_city::{CommandAssets, Session};
use openmt2001::{card_panel, event_cards::human, session::cards::Action};

pub(super) fn card(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    button: Option<u32>,
) -> Result<Outcome, String> {
    let player = session
        .roster
        .manager
        .players
        .iter()
        .find(|p| p.reference == session.roster.status.current_player)
        .ok_or("card current player missing")?;
    let auction = session.world.auction.controller.reference != 0
        && session.world.auction.controller.record[0x7c] != 0;
    if !card_panel::Entry::player(player, auction)?.can_open() {
        return Ok(Outcome::Refused("no card to open".into()));
    }
    let mut panel = None;
    session.human_card(Action::Open, assets, [false; 2], |call, player| {
        match call {
            human::Call::Present(card) => {
                panel = Some(card_panel::Panel::present(card, player, assets.image)?)
            }
            human::Call::Activate | human::Call::Close => (),
            other => return Err(format!("unresolved card presentation {other:?}")),
        }
        Ok(())
    })?;
    let panel = panel.ok_or("card activation did not present a panel")?;
    let button = match button {
        Some(b) if panel.buttons.get(b as usize) == Some(&true) => b,
        Some(b) => {
            return Ok(Outcome::Refused(format!(
                "card {} button {b} is disabled",
                panel.card
            )));
        }
        None => match panel.buttons.iter().position(|b| *b) {
            Some(b) => b as u32,
            None => return Ok(Outcome::Refused("card has no enabled button".into())),
        },
    };
    session.human_card(
        Action::Button { event: 12, button },
        assets,
        [false; 2],
        |call, _| match call {
            human::Call::Close | human::Call::Activate => Ok(()),
            other => Err(format!("unresolved card presentation {other:?}")),
        },
    )?;
    let mut detail = format!("card {}, button {button}", panel.card);
    for (_, due, admission, _, command) in session.live_commands.snapshot()? {
        if let openmt2001::live_commands::Command::EventCard(command) = command {
            detail.push_str(&format!(
                ", target={}, queue_due_total={due}, admission_due_total={admission}",
                command.target
            ));
        }
    }
    Ok(Outcome::Applied(detail))
}

pub(super) fn target(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    building: Option<u32>,
) -> Result<Outcome, String> {
    let player = session
        .roster
        .manager
        .players
        .iter()
        .find(|p| p.reference == session.roster.status.current_player)
        .ok_or("card current player missing")?;
    let auction = session.world.auction.controller.reference != 0
        && session.world.auction.controller.record[0x7c] != 0;
    let entry = card_panel::Entry::player(player, auction)?;
    if !entry.enabled || entry.mode != 2 {
        return Ok(Outcome::Refused("card is not selecting a target".into()));
    }
    if !openmt2001::session::cards::card_target_resolves(assets, category as i32) {
        return Ok(Outcome::Refused(format!(
            "category {category} owns no board block to target"
        )));
    }
    session.human_card(
        Action::Select {
            category: category as i32,
            building: building.map_or(-1, |b| b as i32),
        },
        assets,
        [false; 2],
        |call, _| Err(format!("unexpected target presentation {call:?}")),
    )?;
    Ok(Outcome::Applied(format!(
        "category {category}, building {building:?}"
    )))
}

#[cfg(test)]
mod tests {
    use super::super::actions::{Action, Script};
    #[test]
    fn targeted_card_script_keeps_same_tick_click_order_and_validates_pool() {
        let script = Script::parse("10000 card 2\n10000 card-target 30 31\n10000 card 1").unwrap();
        assert!(matches!(
            script.actions[0].action,
            Action::Card { button: Some(2) }
        ));
        assert!(matches!(
            script.actions[1].action,
            Action::CardTarget {
                category: 30,
                building: Some(31)
            }
        ));
        assert!(matches!(
            script.actions[2].action,
            Action::Card { button: Some(1) }
        ));
        assert!(super::super::business_actions::validate_local(&script).is_ok());
        assert!(Script::parse("10000 card-target 30 600").is_err());
        assert!(Script::parse("10000 card-target 52").is_err());
    }
}
