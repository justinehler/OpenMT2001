//! Business actions shared by local and connected headless runs.
use super::actions::{Action, Outcome};
#[cfg(feature = "native")]
pub(super) use crate::business_edit as edit;
use crate::fresh_city::{CommandAssets, Session};
#[cfg(not(feature = "native"))]
#[path = "../business_edit.rs"]
mod edit;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// The local human's owner byte (roster slot + 1), as category +5 and
/// business +0a store it.
pub(super) fn local_owner(session: &Session<'_>) -> Result<u8, String> {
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
pub(super) const RETAIL: u32 = 0;
pub(super) const APARTMENT: u32 = 1;

/// The first active building on `category` whose live business the local
/// human owns, optionally of one class: (building index, business index).
pub(super) fn owned_business(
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

/// Find a live foreign business; Session rechecks landlord and panel permissions.
pub(super) fn foreign_business(
    session: &Session<'_>,
    category: u32,
) -> Result<Option<(usize, usize)>, String> {
    let owner = local_owner(session)?;
    Ok(session
        .world
        .buildings
        .iter()
        .enumerate()
        .filter(|(_, b)| b[0x3f] != 0 && word(&b[..], 0x40) == 0x617628 + category * 380)
        .find_map(|(building, b)| {
            let business = word(&b[..], 0x1c) as usize;
            session
                .world
                .ledgers
                .businesses
                .get(business)
                .filter(|row| row[0x21c] != 0 && row[0xa] != owner && word(&row[..], 0) <= 1)
                .map(|_| (building, business))
        }))
}

/// The adjustment arrows and Apply (business_edit.rs, EditBusiness).
pub(super) fn edit_terms(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    class: u32,
    steps: i32,
    arrow: impl Fn(bool) -> edit::Action,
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
    let target = edit::Target { building, business };
    let product = match arrow(steps > 0) {
        edit::Action::Price { slot, .. } => Some((slot, false)),
        edit::Action::Stock { slot, .. } => Some((slot, true)),
        _ => None,
    };
    let before = session.world.ledgers.businesses[business];
    let mut edit = |action| edit::edit(session, assets, target, action);
    if let Err(error) = edit(edit::Action::Refresh) {
        return Ok(Outcome::Refused(error));
    }
    for _ in 0..steps.unsigned_abs() {
        if let Err(error) = edit(arrow(steps > 0)) {
            return Ok(Outcome::Refused(error));
        }
    }
    match edit(edit::Action::Apply) {
        Ok(after) => {
            let mut detail =
                format!("{steps:+} clicks on business {business} (building {building}), submitted");
            if let Some((slot, stock)) = product {
                if stock {
                    let quantity =
                        |row: &[u8], at| i16::from_le_bytes(row[at..at + 2].try_into().unwrap());
                    detail.push_str(&format!(
                        ", product {slot}, pending_before={}, pending_after={}, applied_before={}, applied_after={}, dirty={}",
                        quantity(&before, 0x1e0 + slot * 2), quantity(&after, 0x1e0 + slot * 2),
                        quantity(&before, 0x1b8 + slot * 2), quantity(&after, 0x1b8 + slot * 2), after[0x208]
                    ));
                } else {
                    detail.push_str(&format!(
                    ", product {slot}, pending_before_bits={:#010x}, pending_after_bits={:#010x}, applied_before_bits={:#010x}, applied_after_bits={:#010x}, dirty={}",
                    word(&before, 0x1ec + slot * 4), word(&after, 0x1ec + slot * 4),
                    word(&before, 0x1c4 + slot * 4), word(&after, 0x1c4 + slot * 4), after[0x208]
                ));
                }
            } else if class == APARTMENT {
                detail.push_str(&format!(
                    ", pending_before_bits={:#010x}, pending_after_bits={:#010x}, applied_before_bits={:#010x}, applied_after_bits={:#010x}, dirty={}",
                    word(&before, 0x204), word(&after, 0x204),
                    word(&before, 0x1dc), word(&after, 0x1dc), after[0x208]
                ));
            }
            if session.connected.is_none() {
                let identity = word(&after, 0x210);
                for (_, outer, admission, _, command) in session.live_commands.snapshot()? {
                    if let openmt2001::live_commands::Command::Terms(terms) = command
                        && terms.business_index == identity
                    {
                        detail.push_str(&format!(
                            ", queue_due_total={outer}, admission_due_total={admission}"
                        ));
                    }
                }
            }
            Ok(Outcome::Applied(detail))
        }
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

pub(super) fn validate_local(script: &super::actions::Script) -> Result<(), String> {
    for timed in &script.actions {
        if !matches!(
            timed.action,
            Action::Buy { .. }
                | Action::Offer { .. }
                | Action::PropertySell { .. }
                | Action::Price { .. }
                | Action::Stock { .. }
                | Action::Rent { .. }
                | Action::AuctionLeave
                | Action::AuctionBid { .. }
                | Action::AuctionPass
                | Action::Sell { .. }
                | Action::Takeover { .. }
                | Action::Demolish { .. }
                | Action::Convert { .. }
                | Action::Build { .. }
                | Action::Card { .. }
                | Action::CardTarget { .. }
                | Action::Rights { .. }
        ) {
            return Err(format!(
                "--actions line {}: {} is unsupported in a local run; only buy, offer, property-sell, price, stock, rent, sell, takeover, demolish, convert, build, card, card-target, rights, auction-leave, auction-bid and auction-pass are supported",
                timed.line,
                timed.action.name()
            ));
        }
    }
    let auction = script.actions.iter().any(|t| t.action.is_auction());
    let ordinary = script.actions.iter().any(|t| !t.action.is_auction());
    if auction && ordinary {
        return Err("local auction actions cannot share a script with other actions".into());
    }
    Ok(())
}

pub(super) fn apply_local(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    action: &Action,
) -> Result<Outcome, String> {
    match action {
        Action::Buy { category, amount } => super::property_actions::local(
            session,
            assets,
            *category,
            *amount,
            super::property_actions::Owner::City,
        ),
        Action::Offer { category, amount } => super::property_actions::local(
            session,
            assets,
            *category,
            *amount,
            super::property_actions::Owner::Other,
        ),
        Action::PropertySell { category } => super::property_actions::local(
            session,
            assets,
            *category,
            None,
            super::property_actions::Owner::Ours,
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
        Action::Takeover { category } => {
            let Some((building, business)) = foreign_business(session, *category)? else {
                return Ok(Outcome::Refused(format!(
                    "no foreign business on block {category}"
                )));
            };
            operation_on(
                session,
                assets,
                building,
                business,
                openmt2001::business_controls::Action::Trade,
            )
        }
        Action::Sell { category } => operation(
            session,
            assets,
            *category,
            openmt2001::business_controls::Action::Trade,
        ),
        Action::Demolish { category } => operation(
            session,
            assets,
            *category,
            openmt2001::business_controls::Action::Demolish,
        ),
        Action::Convert { category, business } => {
            let label = session
                .world
                .catalog
                .info
                .row(*business as usize)
                .map(|info| word(&info[..], 8))
                .ok_or("business type outside the catalog")?;
            operation(
                session,
                assets,
                *category,
                openmt2001::business_controls::Action::Convert {
                    selected_label: label,
                },
            )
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
            |session| {
                let styles = session
                    .era_styles
                    .get(openmt2001::building_styles::bank(
                        session.world.clock.calendar[2],
                    ))
                    .ok_or("build era outside original parameter banks")?;
                let choices = openmt2001::build_panel::placement_choices(
                    &mut session.build_random_state,
                    styles.qualities.each_ref().map(Vec::len),
                )?;
                if session.tutorial_state == 1 {
                    session.dispatch_session_event("TutorialEvent", 88, assets, false)?;
                }
                Ok(choices)
            },
        ),
        Action::Card { button } => super::card_actions::card(session, assets, *button),
        Action::CardTarget { category, building } => {
            super::card_actions::target(session, assets, *category, *building)
        }
        Action::Rights { category } => rights(session, *category),
        _ => Err(format!("{} is unsupported in a local run", action.name())),
    }
}

/// Use the same selection guards, affordability check, pending flag and queued
/// command producer as the building panel. Presentation calls have no window
/// in a local headless run.
pub(super) fn operation(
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
    operation_on(session, assets, building, business, action)
}

pub(super) fn operation_on(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    building: usize,
    business: usize,
    action: openmt2001::business_controls::Action,
) -> Result<Outcome, String> {
    match session.business_operation(building, action, assets.image, [false; 2], |call| {
        use openmt2001::business_controls::Call;
        match call {
            Call::Ui { .. } | Call::Disable(_) | Call::ClearConversionSelection => Ok(()),
            other => Err(format!(
                "unresolved building operation presentation {other:?}"
            )),
        }
    }) {
        Ok(true) => {
            let mut detail = format!("business {business} (building {building})");
            for (_, outer, admission, _, command) in session.live_commands.snapshot()? {
                if let openmt2001::live_commands::Command::Demolish(command) = command
                    && usize::from(command.building) == building
                {
                    detail.push_str(&format!(", amount_bits={:#010x}, queue_due_total={outer}, admission_due_total={admission}", command.amount.to_bits()));
                } else if let openmt2001::live_commands::Command::SellBusiness(command) = command
                    && command.business as usize == business
                {
                    detail.push_str(&format!(
                        ", queue_due_total={outer}, admission_due_total={admission}"
                    ));
                } else if let openmt2001::live_commands::Command::Takeover(command) = command
                    && command.building as usize == building
                {
                    detail.push_str(&format!(
                        ", queue_due_total={outer}, admission_due_total={admission}"
                    ));
                } else if let openmt2001::live_commands::Command::Convert(command) = command
                    && command.building as usize == building
                {
                    detail.push_str(&format!(
                        ", kind={}, queue_due_total={outer}, admission_due_total={admission}",
                        command.kind
                    ));
                }
            }
            Ok(Outcome::Applied(detail))
        }
        Ok(false) => Ok(Outcome::Refused(format!(
            "business {business} (building {building}): not submitted"
        ))),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

/// The property-rights button's current owner/rights/pending checks and producer.
pub(super) fn rights(session: &mut Session<'_>, category: u32) -> Result<Outcome, String> {
    let before = session.inspect_property_rights(category, 0)?;
    if !before.activate_visible {
        return Ok(Outcome::Refused(format!(
            "rights activation is disabled on block {category}"
        )));
    }
    session.activate_property_rights(category, 0)?;
    let mut detail = format!(
        "rights on block {category}, pending={}",
        session.world.categories[category as usize][0x6d]
    );
    for (_, due, admission, _, command) in session.live_commands.snapshot()? {
        if let openmt2001::live_commands::Command::Auction { descriptor } = command
            && word(descriptor, 4) == 25
            && word(descriptor, 20) == category
        {
            detail.push_str(&format!(
                ", queue_due_total={due}, admission_due_total={admission}"
            ));
        }
    }
    Ok(Outcome::Applied(detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takeover_script_uses_landlord_permission_and_delayed_building_command() {
        use openmt2001::{business_permissions as permissions, business_takeover, local_commands};
        let script = super::super::actions::Script::parse("10000 takeover 30").unwrap();
        assert!(validate_local(&script).is_ok());
        let mut input = permissions::Inputs {
            building_present: true,
            business_class: Some(0),
            business_kind: 12,
            business_owner: 20,
            category_owner: 10,
            current_player: 10,
            category_reserved: 0,
            pending: [0; 3],
        };
        assert_eq!(
            permissions::evaluate(&input).trade,
            Some(permissions::Trade::Takeover)
        );
        input.category_owner = 20;
        assert_eq!(permissions::evaluate(&input).trade, None);
        input.category_owner = 10;
        input.pending[2] = 1;
        assert_eq!(permissions::evaluate(&input).trade, None);
        let mut packet = [0; 24];
        business_takeover::Command { building: 31 }.write_packet(&mut packet);
        let mut queue = local_commands::Queue::default();
        queue
            .submit(packet, 10000, true, |_| {
                panic!("takeover applied at submission")
            })
            .unwrap();
        let mut applied = vec![];
        for tick in [10001, 10024, 10025] {
            queue
                .drain(&mut [tick, tick], |packet| {
                    applied.push((tick, word(packet, 4), word(packet, 20)));
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(applied, [(10025, 21, 31)]);
    }

    #[test]
    fn local_auction_leave_scripts_have_one_frame_boundary() {
        let parse = super::super::actions::Script::parse;
        assert!(validate_local(&parse("10000 auction-leave").unwrap()).is_ok());
        assert!(validate_local(&parse("10000 auction-leave\n10000 demolish 30").unwrap()).is_err());
        assert!(
            validate_local(&parse("10000 auction-leave\n10000 rent 30 -1").unwrap())
                .unwrap_err()
                .contains("cannot share a script")
        );
        assert!(
            validate_local(&parse("10000 auction-leave\n10000 stock 30 0 -1").unwrap())
                .unwrap_err()
                .contains("cannot share a script")
        );
    }

    #[test]
    fn local_actions_reject_unsupported_commands_before_running() {
        let script =
            super::super::actions::Script::parse("10000 rent 30 +1\n20000 chat hello").unwrap();
        assert_eq!(
            validate_local(&script).unwrap_err(),
            "--actions line 2: chat is unsupported in a local run; only buy, offer, property-sell, price, stock, rent, sell, takeover, demolish, convert, build, card, card-target, rights, auction-leave, auction-bid and auction-pass are supported"
        );
        assert!(
            validate_local(
                &super::super::actions::Script::parse(
                    "10000 price 30 0 +1\n20000 stock 30 0 -1\n30000 rent 30 +1\n40000 demolish 30\n50000 convert 30 12\n60000 sell 30"
                )
                .unwrap()
            )
            .is_ok()
        );
    }
}
