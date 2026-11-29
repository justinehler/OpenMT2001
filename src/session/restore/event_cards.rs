//! Command1a at the native queue position, before the post-load rebuild.
use crate::{economy, event_cards, live_commands};

/// Use the live financial and utility consumers. Targeted cards always call
/// sound before their effect; rival notices can enter a modal. Those branches
/// still need a synchronous load presentation owner and must not be postponed.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    command: &event_cards::lifecycle::Command,
    deck: &mut event_cards::Deck,
    city: &mut crate::level_startup::City,
    roster: &mut crate::level_startup::Roster,
    counts: &mut crate::player_metrics::BusinessCounts,
    utilities: &mut economy::Utilities,
    clock: &crate::clock::Clock,
    image: &crate::pe::PeImage<'_>,
    mut presentation: Option<&mut Vec<economy::AccountPosting>>,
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
    if crate::player_manager::word(row, 12) == 6 {
        return Err(
            "saved immediate targeted event card requires synchronous sound and appearance owners"
                .into(),
        );
    }
    //41c877 suppresses the notice for the current actor, irrespective of the
    // card table's notice byte. Check before releasing the card or posting cash.
    if row[0x10] != 0 && command.player as usize != current {
        return Err("saved immediate rival event card requires synchronous modal owner".into());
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
            accounting: false,
            network: false,
            network_override: false,
        },
        utilities,
        |call, _| match call {
            live_commands::Event::AccountPosted(posting) => {
                if posting.player == current
                    && posting.amount != 0.
                    && let Some(calls) = presentation.as_deref_mut()
                {
                    calls.push(posting);
                }
                Ok(())
            }
            other => Err(format!(
                "saved event card callback {other:?} lacks load-stage owner"
            )),
        },
    );
    let published = roster.publish_accounts(city);
    result.and(published)
}

#[cfg(test)]
pub(super) mod tests;
