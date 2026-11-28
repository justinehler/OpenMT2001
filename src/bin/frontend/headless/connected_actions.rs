//! Play a `--actions` script action for the local human through the entry
//! point the windowed interface uses for the same clicks: the session
//! worker's requests in `intro/scene_inputs.rs` (Build/BuildDrag,
//! PropertyOffer, BusinessOperation, EditBusiness, Card, Chat). Nothing here
//! writes city state itself; in a connected game each submission travels to
//! the authority and back as a click's does.
use super::actions::{Action, Outcome};
use crate::fresh_city::{CommandAssets, Session};
use crate::live_host::Host;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// The local human's owner byte (roster slot + 1), as category +5 and
/// business +0a store it.
fn local_owner(session: &Session<'_>) -> Result<u8, String> {
    session
        .roster
        .manager
        .players
        .iter()
        .find(|p| p.reference == session.roster.status.current_player)
        .map(|p| p.bytes[0x1bc].wrapping_add(1))
        .ok_or_else(|| "the local player is not in the roster".into())
}

/// Business record class word (+00): retail stores and apartments.
const RETAIL: u32 = 0;
const APARTMENT: u32 = 1;

/// The first active building on `category` whose live business the local
/// human owns, optionally of one class: (building index, business index).
fn owned_business(
    session: &Session<'_>,
    category: u32,
    class: Option<u32>,
) -> Result<Option<(usize, usize)>, String> {
    let owner = local_owner(session)?;
    let category_pointer = 0x617628 + category * 380;
    Ok(session
        .world
        .buildings
        .iter()
        .enumerate()
        .filter(|(_, b)| b[0x3f] != 0 && word(&b[..], 0x40) == category_pointer)
        .find_map(|(index, b)| {
            let business = word(&b[..], 0x1c) as usize;
            session
                .world
                .ledgers
                .businesses
                .get(business)
                .filter(|r| {
                    r[0x21c] != 0 && r[0xa] == owner && class.is_none_or(|c| word(&r[..], 0) == c)
                })
                .map(|_| (index, business))
        }))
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
        } => build(
            host, session, assets, *category, *business, *size, *height, *quality,
        ),
        Action::Price {
            category,
            slot,
            steps,
        } => edit_terms(session, assets, *category, RETAIL, *steps, |increase| {
            crate::business_edit::Action::Price {
                slot: *slot,
                increase,
            }
        }),
        Action::Stock {
            category,
            slot,
            steps,
        } => edit_terms(session, assets, *category, RETAIL, *steps, |increase| {
            crate::business_edit::Action::Stock {
                slot: *slot,
                increase,
            }
        }),
        Action::Rent { category, steps } => {
            edit_terms(session, assets, *category, APARTMENT, *steps, |increase| {
                crate::business_edit::Action::Rent { increase }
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

/// The planner (build_view.rs): pick a footprint the block admits, drag it
/// (BuildDrag), quote it, then confirm with the displayed quote.
#[allow(clippy::too_many_arguments)]
fn build(
    host: &mut Host,
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    business: u32,
    size: Option<[i32; 2]>,
    height: Option<i32>,
    quality: u8,
) -> Result<Outcome, String> {
    let index = category as usize;
    if session.planning_exits(index)? {
        return Ok(Outcome::Refused("the planner closes for this block".into()));
    }
    match crate::build_panel::Context::from_session(session, index)?.entry() {
        crate::build_panel::Entry::Open => (),
        crate::build_panel::Entry::Exit => {
            return Ok(Outcome::Refused("the planner closes for this block".into()));
        }
        crate::build_panel::Entry::Message { text, .. } => {
            return Ok(Outcome::Refused(format!(
                "the planner shows message {text}"
            )));
        }
    }
    let info = *session
        .world
        .catalog
        .info
        .row(business as usize)
        .ok_or("business type outside the catalog")?;
    if info[0x30] == 0 {
        return Ok(Outcome::Refused(format!(
            "business type {business} is not available"
        )));
    }
    let kind = word(&info, 0x0c);
    let (min_area, max_area, max_side) = (
        word(&info, 0x38) as i32,
        word(&info, 0x3c) as i32,
        word(&info, 0x40) as i32,
    );
    let height = height.unwrap_or(word(&info, 0x48) as i32);
    // Footprints the catalog admits, smallest first (the cheapest lot).
    let mut sizes: Vec<[i32; 2]> = match size {
        Some(size) => vec![size],
        None => (1..=6)
            .flat_map(|w| (1..=6).map(move |d| [w, d]))
            .filter(|&[w, d]| (min_area..=max_area).contains(&(w * d)) && w.max(d) <= max_side)
            .collect(),
    };
    sizes.sort_by_key(|&[w, d]| (w * d, w.abs_diff(d)));
    let occupancy: [u8; 49] = session.world.categories[index][0x9c..0xcd]
        .try_into()
        .unwrap();
    let mut chosen = None;
    'search: for [width, depth] in sizes {
        for x in 0..=7 - width {
            for y in 0..=7 - depth {
                let rectangle = [x, y, x + width - 1, y + depth - 1];
                if !openmt2001::building_pool::can_place(&occupancy, rectangle) {
                    continue;
                }
                let proposal = crate::build_panel::Request {
                    category: category as i32,
                    origin: [x, y],
                    size: [width, depth],
                    height,
                    packed_model: 0,
                    kind,
                    quality,
                    displayed_quote: 0.,
                    business,
                };
                match session.plan_build(&proposal, assets, false, |event| {
                    Err(format!(
                        "paused worker received immediate command effect {event:?}"
                    ))
                }) {
                    Ok(Some(quote)) if quote.placement_allowed && quote.preview.is_some() => {
                        chosen = Some(rectangle);
                        break 'search;
                    }
                    Ok(None) => return Ok(Outcome::Refused("the planner closed".into())),
                    Ok(Some(_)) => (),
                    Err(error) => return Ok(Outcome::Refused(error)),
                }
            }
        }
    }
    let Some(rectangle) = chosen else {
        return Ok(Outcome::Refused(format!(
            "no free lot on block {category} fits business {business}"
        )));
    };
    // BuildDrag: the completed footprint draws the placement choices.
    let choices = host.complete_build_drag(session, assets)?;
    let era = openmt2001::building_styles::bank(session.world.clock.calendar[2]);
    let variants = session
        .era_styles
        .get(era)
        .ok_or("build era outside the parameter banks")?
        .qualities[usize::from(quality)]
    .clone();
    let mut form = crate::build_panel::Form {
        category: category as i32,
        rectangle,
        height,
        quality: usize::from(quality),
        choices,
        variants,
        kind,
        business,
        displayed_quote: 0.,
    };
    let quote_request = match form.request(false, true, true)? {
        Ok(request) => request,
        Err(blocked) => return Ok(Outcome::Refused(format!("planner form: {blocked:?}"))),
    };
    let quote = match session.plan_build(&quote_request, assets, false, |event| {
        Err(format!(
            "paused worker received immediate command effect {event:?}"
        ))
    }) {
        Ok(Some(quote)) => quote,
        Ok(None) => return Ok(Outcome::Refused("the planner closed".into())),
        Err(error) => return Ok(Outcome::Refused(error)),
    };
    form.displayed_quote = quote.total;
    let request = match form.request(
        quote.category_locked,
        quote.affordable,
        quote.preview.is_some(),
    )? {
        Ok(request) => request,
        Err(blocked) => {
            return Ok(Outcome::Refused(format!(
                "confirm blocked ({blocked:?}) at quote {}",
                quote.total
            )));
        }
    };
    match session.plan_build(&request, assets, true, |event| {
        Err(format!(
            "paused worker received immediate command effect {event:?}"
        ))
    }) {
        Ok(Some(result)) if result.submitted => Ok(Outcome::Applied(format!(
            "business {business} at {rectangle:?} h{height} on block {category}, quote {}",
            result.total
        ))),
        Ok(Some(result)) => Ok(Outcome::Refused(format!(
            "not admitted at quote {} (locked {}, placement {}, affordable {})",
            result.total, result.category_locked, result.placement_allowed, result.affordable
        ))),
        Ok(None) => Ok(Outcome::Refused("the planner closed".into())),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

/// The adjustment arrows and Apply (business_edit.rs, EditBusiness).
fn edit_terms(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    class: u32,
    steps: i32,
    arrow: impl Fn(bool) -> crate::business_edit::Action,
) -> Result<Outcome, String> {
    let Some((building, business)) = owned_business(session, category, Some(class))? else {
        return Ok(Outcome::Refused(format!(
            "no {} of ours on block {category}",
            if class == APARTMENT {
                "apartment"
            } else {
                "store"
            }
        )));
    };
    let target = crate::business_edit::Target { building, business };
    let mut edit = |action| crate::business_edit::edit(session, assets, target, action);
    if let Err(error) = edit(crate::business_edit::Action::Refresh) {
        return Ok(Outcome::Refused(error));
    }
    for _ in 0..steps.unsigned_abs() {
        if let Err(error) = edit(arrow(steps > 0)) {
            return Ok(Outcome::Refused(error));
        }
    }
    match edit(crate::business_edit::Action::Apply) {
        Ok(_) => Ok(Outcome::Applied(format!(
            "{steps:+} clicks on business {business} (building {building}), applied"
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
