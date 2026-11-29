//! Command1a at the native queue position, before the post-load rebuild.
use crate::{economy, event_cards, live_commands};

/// Apply effects at the saved queue position (0x4810e0 -> 0x41bdf0).
/// Targeted sound precedes the effect even during load (0x41bf6c); retain it
/// for the attached Host, while ownership and inbox changes remain synchronous.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    command: &event_cards::lifecycle::Command,
    deck: &mut event_cards::Deck,
    city: &mut crate::level_startup::City,
    roster: &mut crate::level_startup::Roster,
    counts: &mut crate::player_metrics::BusinessCounts,
    utilities: &mut economy::Utilities,
    messages: &mut crate::player_messages::Context,
    clock: &crate::clock::Clock,
    image: &crate::pe::PeImage<'_>,
    mut presentation: Option<&mut Vec<super::Presentation>>,
    mut appearance: impl FnMut(usize, &[u8; 916]) -> Result<(), String>,
) -> Result<(), String> {
    let current = roster
        .manager
        .players
        .iter()
        .position(|player| player.reference == roster.status.current_player)
        .ok_or("saved event card current player leaves roster")?;
    if command.player as usize >= roster.manager.players.len() || command.card >= 83 {
        return Err("saved event card player or card leaves pool".into());
    }
    let row = event_cards::lifecycle::card_row(image, command.card)?;
    if row[0x10] != 0 && command.player as usize != current && presentation.is_none() {
        return Err("saved rival event card lacks retained presentation owner".into());
    }
    if crate::player_manager::word(row, 12) == 6 && presentation.is_none() {
        return Err("saved targeted event card lacks retained presentation owner".into());
    }
    let active: Vec<_> = roster
        .manager
        .players
        .iter()
        .map(|p| p.bytes[0x10])
        .collect();
    let result = live_commands::event_card(
        command,
        deck,
        &mut event_cards::effects::World {
            accounts: &mut city.ledgers.players,
            active: &active,
            businesses: &mut city.ledgers.businesses,
            buildings: &mut city.buildings,
            categories: &city.categories,
            counts,
            current,
        },
        &mut event_cards::targeted::Context {
            image,
            catalog: &city.catalog.info,
            products: &city.catalog.products,
            commodities: &city.commodities.rows,
            residents: &mut city.ledgers.residents,
            tick: clock.timing[1],
            // 4b9f20 sets 8b22dc before reading the full save. This is
            // independent of the cleared 801dec demand-callback gate.
            accounting: true,
            network: false,
            network_override: false,
        },
        utilities,
        |call, world| match call {
            live_commands::Event::AccountPosted(posting) => {
                if posting.player == current
                    && posting.amount != 0.
                    && let Some(calls) = presentation.as_deref_mut()
                {
                    calls.push(posting.into());
                }
                Ok(())
            }
            live_commands::Event::EventCardTargeted(call) => {
                use event_cards::targeted::Call;
                let retained = match call {
                    Call::Sound { actor_is_current } => {
                        super::Presentation::TargetedSound { actor_is_current }
                    }
                    Call::BuildingAppearance { building } => {
                        appearance(
                            building,
                            world
                                .buildings
                                .get(building)
                                .ok_or("saved card appearance leaves building pool")?,
                        )?;
                        super::Presentation::BuildingAppearance { building }
                    }
                    Call::RefreshInterface => super::Presentation::RefreshInterface,
                    Call::Message { from, to, building } => {
                        // The producer reads live player accounts/context and writes
                        // the real inbox before the next saved action (0x41bf6c..0x41c231).
                        for (account, player) in
                            world.accounts.iter().zip(&mut roster.manager.players)
                        {
                            account.write_runtime(&mut player.bytes)?;
                        }
                        return live_commands::player_message(
                            [from as i32, to as i32, 0x2e, building, 0, 0, 0, -999],
                            &mut roster.manager,
                            messages,
                            |call| {
                                Err(format!(
                                    "saved card message requires external route {call:?}"
                                ))
                            },
                        );
                    }
                    Call::AccountPosted(_) => {
                        return Err("saved card posting bypassed account consumer".into());
                    }
                };
                presentation
                    .as_deref_mut()
                    .ok_or("saved targeted event card lost presentation owner")?
                    .push(retained);
                Ok(())
            }
            other => Err(format!(
                "saved event card callback {other:?} lacks load-stage owner"
            )),
        },
    );
    let published = roster.publish_accounts(city);
    let notice = result?;
    published?;
    // 41c877..41c966 tests the final effect-specific notification gate after
    // all mutations. Capture actor text now, before the next saved action,
    // and use the same modal request/timeout/dismissal path as live dispatch.
    if notice.enabled {
        let request = crate::prompt_queue::card_request(
            image,
            &roster.manager.players[notice.player].bytes,
            notice,
        )?;
        presentation
            .ok_or("saved rival event card lost presentation owner")?
            .push(super::Presentation::EventCardNotice(Box::new(request)));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
