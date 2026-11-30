//! Play a `--actions` script action for the local human through the entry
//! point the windowed interface uses for the same clicks: the session
//! worker's requests in `intro/scene_inputs.rs` (Build/BuildDrag,
//! PropertyOffer, BusinessOperation, EditBusiness, Card, Chat). Nothing here
//! writes city state itself; in a connected game each submission travels to
//! the authority and back as a click's does.
use super::actions::{Action, Outcome};
use super::business_actions::{APARTMENT, RETAIL, edit, edit_terms, local_owner, owned_business};
use crate::fresh_city::{CommandAssets, Session};
use crate::live_host::Host;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub fn apply(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    action: &Action,
) -> Result<Outcome, String> {
    if let Some(error) = &host.failure {
        return Err(format!("the session has stopped: {error}"));
    }
    match action {
        Action::AuctionLeave => super::auction_actions::leave(host, session, assets),
        Action::Buy { category, amount } => {
            property_offer(host, session, assets, *category, *amount, false)
        }
        Action::Offer { category, amount } => {
            property_offer(host, session, assets, *category, *amount, true)
        }
        Action::Build {
            category,
            business,
            size,
            height,
            quality,
        } => super::construction_actions::build(
            session,
            assets,
            *category,
            *business,
            *size,
            *height,
            *quality,
            |session| host.complete_build_drag(session, assets),
        ),
        Action::Price {
            category,
            slot,
            steps,
        } => edit_terms(session, assets, *category, RETAIL, *steps, |increase| {
            edit::Action::Price {
                slot: *slot,
                increase,
            }
        }),
        Action::Stock {
            category,
            slot,
            steps,
        } => edit_terms(session, assets, *category, RETAIL, *steps, |increase| {
            edit::Action::Stock {
                slot: *slot,
                increase,
            }
        }),
        Action::Rent { category, steps } => {
            edit_terms(session, assets, *category, APARTMENT, *steps, |increase| {
                edit::Action::Rent { increase }
            })
        }
        Action::Sell { category } => operation(
            host,
            session,
            assets,
            *category,
            openmt2001::business_controls::Action::Trade,
        ),
        Action::Demolish { category } => operation(
            host,
            session,
            assets,
            *category,
            openmt2001::business_controls::Action::Demolish,
        ),
        Action::Convert { category, business } => {
            // The conversion list selects a business by its catalog label.
            let label = session
                .world
                .catalog
                .info
                .row(*business as usize)
                .map(|info| word(&info[..], 8))
                .ok_or("business type outside the catalog")?;
            operation(
                host,
                session,
                assets,
                *category,
                openmt2001::business_controls::Action::Convert {
                    selected_label: label,
                },
            )
        }
        Action::Card { button } => card(host, session, assets, *button),
        Action::CardTarget { category, building } => {
            super::card_actions::target(session, assets, *category, *building)
        }
        Action::Rights { category } => super::business_actions::rights(session, *category),
        Action::Chat { text } => chat(session, text),
    }
}

/// The Lease/Sell panel (utility_report.rs): open it with the amount
/// initialized, step the amount with its arrows, then Confirm.
fn property_offer(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    amount: Option<u32>,
    owned_by_other: bool,
) -> Result<Outcome, String> {
    let owner = session.world.categories[category as usize][5];
    let local = local_owner(session)?;
    let refusal = match (owned_by_other, owner) {
        (false, 0) => None,
        (false, _) => Some(format!("block {category} is owned by player {owner}")),
        (true, 0) => Some(format!("block {category} has no owner")),
        (true, _) if owner == local => Some(format!("block {category} is already ours")),
        (true, _) => None,
    };
    if let Some(reason) = refusal {
        return Ok(Outcome::Refused(reason));
    }
    let panel = openmt2001::property_offer::Panel::default();
    let inspection = match host.inspect_property_offer(session, assets, category, panel, true) {
        Ok(inspection) => inspection,
        Err(error) => return Ok(Outcome::Refused(format!("panel: {error}"))),
    };
    let mut panel = inspection.panel;
    if panel.visible == 0 || panel.action_visible == 0 {
        return Ok(Outcome::Refused(
            "the property panel shows no offer action".into(),
        ));
    }
    if let Some(amount) = amount {
        // Each arrow click is one panel step, clamped to the panel's range,
        // and the worker re-inspects the panel after it (adjust_property_amount).
        let target = amount as f32;
        let mut clicks = 0;
        while panel.amount_visible != 0 && panel.amount != target && clicks < 10_000 {
            let increase = panel.amount < target;
            let delta = if increase { panel.step } else { -panel.step };
            let next = (panel.amount + delta).max(panel.minimum).min(panel.maximum);
            if next == panel.amount || (increase && next > target) || (!increase && next < target) {
                break;
            }
            panel.amount = next;
            clicks += 1;
            panel = match host.inspect_property_offer(session, assets, category, panel, false) {
                Ok(inspection) => inspection.panel,
                Err(error) => return Ok(Outcome::Refused(format!("panel: {error}"))),
            };
        }
    }
    let offered = panel.amount;
    match host.property_offer(session, assets, category, panel) {
        Ok(result) if result.submitted => Ok(Outcome::Applied(format!(
            "offer {offered} on block {category}"
        ))),
        Ok(_) => Ok(Outcome::Refused(format!(
            "offer {offered} on block {category} was not admitted"
        ))),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

/// The building panel's Sell/Takeover, Demolish and Convert buttons
/// (BusinessOperation).
fn operation(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    action: openmt2001::business_controls::Action,
) -> Result<Outcome, String> {
    let Some((building, business)) = owned_business(session, category, None)? else {
        return Ok(Outcome::Refused(format!(
            "no business of ours on block {category}"
        )));
    };
    match host.business_operation(session, assets, building, action) {
        Ok(true) => Ok(Outcome::Applied(format!(
            "business {business} (building {building})"
        ))),
        Ok(false) => Ok(Outcome::Refused(format!(
            "business {business} (building {building}): not submitted"
        ))),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

/// The event card entry and panel buttons (card_panel.rs, Card). A card
/// failure stops the windowed session too.
fn card(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    button: Option<u32>,
) -> Result<Outcome, String> {
    if host.status(session).card.is_none() {
        host.human_card(session, assets, openmt2001::session::cards::Action::Open)?;
    }
    let Some(panel) = host.status(session).card else {
        return Ok(Outcome::Refused("no card to open".into()));
    };
    let button = match button {
        Some(button) if panel.buttons[button as usize] => button,
        Some(button) => {
            return Ok(Outcome::Refused(format!(
                "card {} button {button} is disabled (buttons {:?})",
                panel.card, panel.buttons
            )));
        }
        None => match panel.buttons.iter().position(|&enabled| enabled) {
            Some(button) => button as u32,
            None => {
                return Ok(Outcome::Refused(format!(
                    "card {} has no enabled button",
                    panel.card
                )));
            }
        },
    };
    host.human_card(
        session,
        assets,
        openmt2001::session::cards::Action::Button { event: 12, button },
    )?;
    Ok(Outcome::Applied(format!(
        "card {} button {button}",
        panel.card
    )))
}

/// The chat panel's send to every opponent (chat_panel.rs, Chat).
fn chat(session: &mut Session<'_>, text: &str) -> Result<Outcome, String> {
    let Some(connection) = &session.connected else {
        return Ok(Outcome::Refused("chat needs a connected game".into()));
    };
    let mut recipients = openmt2001::network::chat::Recipients::default();
    recipients.all();
    match connection
        .worker
        .submit_chat(text.as_bytes().to_vec(), Some(recipients))?
    {
        true => Ok(Outcome::Applied(format!(
            "{} bytes to everyone",
            text.len()
        ))),
        false => Ok(Outcome::Refused("the chat queue dropped the line".into())),
    }
}
