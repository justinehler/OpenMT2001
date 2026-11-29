//! Command12/15 during4810e0, before the demand/accounting rebuild.
use crate::live_commands::{self, Command, Event};

///485520 uses the same registry classes for ownership and business refreshes.
/// Retain the established zero-detail and checked positive-detail support;
/// scene assembly materializes the final owner/business after the load stream.
pub(super) fn appearance(
    models: &crate::building_models::Models,
    building: usize,
    row: &[u8; 916],
) -> Result<(), String> {
    //4450a0 returns before485520 for buildings without a bound model.
    if crate::player_manager::word(row, 0x4c) != 1 {
        return Ok(());
    }
    let model = models
        .appearance_candidates
        .get(&building)
        .ok_or("saved immediate business action lacks prepared appearance model")?;
    if super::checked_positive_sale_appearance(model, row[8]) {
        Ok(())
    } else if model.renderer_candidates.is_empty() && model.renderer_templates.is_empty() {
        crate::save::restore::activate_zero_model_appearance(
            building,
            crate::save::restore::AppearanceAlias::Business(
                crate::player_manager::word(row, 0x1c) as usize
            ),
            row,
        )
    } else {
        Err("saved immediate business action appearance has unverified renderer identity".into())
    }
}

/// Keep the live charge, binding, ownership and inbox consumers. Presentation
/// observes completed stores; unsupported synchronous callbacks remain errors.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    command: &Command,
    city: &mut crate::level_startup::City,
    roster: &mut crate::level_startup::Roster,
    counts: &mut crate::player_metrics::BusinessCounts,
    utilities: &mut crate::economy::Utilities,
    messages: &mut crate::player_messages::Context,
    clock: &crate::clock::Clock,
    image: &crate::pe::PeImage<'_>,
    mut presentation: Option<&mut Vec<crate::economy::AccountPosting>>,
    mut appearance: impl FnMut(usize, &[u8; 916]) -> Result<(), String>,
) -> Result<(), String> {
    let current = roster
        .manager
        .players
        .iter()
        .position(|p| p.reference == roster.status.current_player);
    let mut event = |event| match event {
        Event::AccountPosted(posting) => {
            if current == Some(posting.player)
                && posting.amount != 0.
                && let Some(calls) = presentation.as_deref_mut()
            {
                calls.push(posting);
            }
            Ok(())
        }
        Event::RefreshInterface => Ok(()),
        other => Err(format!(
            "saved immediate business callback {other:?} lacks load-stage owner"
        )),
    };
    let context = live_commands::Context {
        image,
        clock,
        accounting_enabled: false,
        notifications: false,
        tutorial_state: 0,
        network_enabled: false,
        network_override: false,
        utility_factor: city.settings.selected_income().multiplier,
    };
    let result = (|| match command {
        Command::Convert(command) => {
            let quote = crate::business_conversion::quote(
                command.building,
                command.kind,
                &city.categories,
                &city.buildings,
                &city.catalog.info,
                image,
            )?;
            let posting =
                crate::business_conversion::debit(command, quote, &mut city.ledgers.players)?;
            event(Event::AccountPosted(posting))?;
            // Both463960 and463560 refresh this building. The scene is
            // assembled after load; validate the final appearance against the
            // retained registry rather than constructing a second scene here.
            let mut refreshed = None;
            let result = live_commands::open(
                &command.opening(),
                city,
                roster,
                counts,
                utilities,
                messages,
                &context,
                |call| match call {
                    Event::Business(crate::business_binding::Call::RefreshBuilding {
                        building,
                    })
                    | Event::Detach(crate::business_detach::Call::RefreshBuilding { building }) => {
                        refreshed = Some(building);
                        Ok(())
                    }
                    other => event(other),
                },
            );
            result?;
            let building = refreshed.ok_or("saved conversion missed appearance refresh")?;
            appearance(
                building,
                city.buildings
                    .get(building)
                    .ok_or("saved conversion appearance leaves pool")?,
            )
        }
        Command::Takeover(command) => {
            let references: Vec<_> = roster.manager.players.iter().map(|p| p.reference).collect();
            let slots: Vec<_> = roster
                .manager
                .players
                .iter()
                .map(|p| p.bytes[0x1bc])
                .collect();
            crate::business_takeover::apply(
                command,
                &mut crate::business_takeover::World {
                    categories: &city.categories,
                    buildings: &mut city.buildings,
                    businesses: &mut city.ledgers.businesses,
                    players: &mut city.ledgers.players,
                    player_references: &references,
                    player_slots: &slots,
                    age: &mut counts.age,
                },
                &crate::business_takeover::Controls {
                    accounting: false,
                    ownership_tick: clock.timing[1],
                    network: messages.network,
                    current_player: current,
                },
                image,
                |call, world| match call {
                    crate::business_takeover::Call::AccountPosted(posting) => {
                        event(Event::AccountPosted(posting))
                    }
                    crate::business_takeover::Call::BuildingAppearance(building) => appearance(
                        building,
                        world
                            .buildings
                            .get(building)
                            .ok_or("saved takeover appearance leaves pool")?,
                    ),
                    crate::business_takeover::Call::Message(args) => {
                        for (account, player) in
                            world.players.iter().zip(&mut roster.manager.players)
                        {
                            account.write_runtime(&mut player.bytes)?;
                        }
                        live_commands::player_message(
                            args,
                            &mut roster.manager,
                            messages,
                            &mut event,
                        )
                    }
                    crate::business_takeover::Call::RefreshInterface
                    | crate::business_takeover::Call::BuildingPanel(_) => Ok(()),
                },
            )
        }
        _ => Err("saved business consumer received another command family".into()),
    })();
    // Keep the live account owner in sync before the next saved command.
    let published = roster.publish_accounts(city);
    result.and(published)
}
