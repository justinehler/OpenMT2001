//! The original 48c800 held-card request and its deferred 33 inbox reply.
use crate::{event_cards, pe::PeImage, player_manager, player_messages};

pub(super) fn restore(
    card: u32,
    manager: &mut player_manager::Manager,
    deck: &mut event_cards::Deck,
    messages: &mut player_messages::Context,
    image: &PeImage<'_>,
    day: u32,
    retained_runtime: bool,
) -> Result<(), String> {
    let player = manager
        .players
        .last_mut()
        .ok_or("held-card player missing")?;
    let reference = player_manager::word(&player.bytes, 0x21c);
    // Engine extensions replace receiver/inbox state and validate the original
    // constructor references. Preserve their allocation-free native prepass.
    if retained_runtime {
        return deck.draw_specific(card, |dealt, _| {
            event_cards::lifecycle::receive(player, reference, dealt)
        });
    }
    let mut args = None;
    event_cards::human::request(player, reference, Some(card), |call, _| match call {
        event_cards::human::Call::Send(request) => {
            args = Some(request);
            Ok(())
        }
        _ => Err("held-card request produced a non-message action".into()),
    })?;
    let mut broadcast = None;
    messages.produce(
        args.ok_or("held-card request missing")?,
        manager,
        |route, packet| {
            if route != player_messages::Route::Broadcast {
                return Err("held-card request did not reach the deck".into());
            }
            broadcast = Some(*packet);
            Ok(())
        },
    )?;
    if let Some(packet) = broadcast {
        deck.broadcast(&packet, day, image, |card, _| {
            messages
                .reply(
                    &packet,
                    0x33,
                    [card, 0x5f5e0ff, 0x5f5e0ff, 0x5f5e0ff],
                    manager,
                    |_, _| Err("held-card reply requires a local player inbox".into()),
                )
                .map(|_| ())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
