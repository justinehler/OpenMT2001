//! Command11 during 4810e0, using the live allocation, binding and stock owners.
use crate::live_commands::{self, Event};

/// 4450a0 reaches 485520 only for a bound ordinary building. Checked detail
/// identities retain their registry templates; scene assembly uses the final
/// owner/business selectors to materialize their draws after the load stream.
pub(super) fn appearance(
    models: &crate::building_models::Models,
    building: usize,
    row: &[u8; 916],
) -> Result<(), String> {
    let word = |at| crate::player_manager::word(row, at);
    if word(0x4c) != 1 || (word(0x1c) != u32::MAX && !matches!(word(0x24), 0 | 1)) {
        return Ok(());
    }
    let model = models.appearance_candidates.get(&building).ok_or_else(|| {
        format!("saved opening building {building} lacks prepared appearance model")
    })?;
    if super::checked_positive_sale_appearance(model, row[8]) {
        Ok(())
    } else if model.renderer_candidates.is_empty() && model.renderer_templates.is_empty() {
        crate::save::restore::activate_zero_model_appearance(
            building,
            crate::save::restore::AppearanceAlias::Business(word(0x1c) as usize),
            row,
        )
    } else {
        Err(format!(
            "saved opening building {building} appearance has unverified renderer identity: model {:#010x}, height {}, details {:?}",
            model.descriptor,
            row[8],
            model
                .renderer_candidates
                .iter()
                .map(|entry| entry.descriptor)
                .collect::<Vec<_>>()
        ))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    command: &crate::business_open::Command,
    city: &mut crate::level_startup::City,
    roster: &mut crate::level_startup::Roster,
    counts: &mut crate::player_metrics::BusinessCounts,
    utilities: &mut crate::economy::Utilities,
    messages: &mut crate::player_messages::Context,
    clock: &crate::clock::Clock,
    image: &crate::pe::PeImage<'_>,
    notices: &mut crate::notifications::Queue,
    mut presentation: Option<&mut Vec<crate::economy::AccountPosting>>,
    mut appearance: impl FnMut(usize, &[u8; 916]) -> Result<(), String>,
) -> Result<(), String> {
    let row = city
        .buildings
        .get(command.building as usize)
        .ok_or("saved opening building leaves pool")?;
    if row[0x3f] == 0 {
        return Err("saved opening requires active prepared building".into());
    }
    let current = roster
        .manager
        .players
        .iter()
        .position(|player| player.reference == roster.status.current_player)
        .ok_or("saved opening current player unresolved")?;
    let local = roster.manager.players[current].bytes[0x1bc];
    let context = live_commands::Context {
        image,
        clock,
        // 8b22dc and 801dec remain clear until the post-load rebuild.
        accounting_enabled: false,
        notifications: false,
        tutorial_state: 0,
        network_enabled: false,
        network_override: false,
        utility_factor: city.settings.selected_income().multiplier,
    };
    let mut refreshed = Vec::new();
    let result = live_commands::open(
        command,
        city,
        roster,
        counts,
        utilities,
        messages,
        &context,
        |event| match event {
            Event::AccountPosted(posting) => {
                if posting.player == current
                    && posting.amount != 0.
                    && let Some(calls) = presentation.as_deref_mut()
                {
                    calls.push(posting);
                }
                Ok(())
            }
            Event::Business(crate::business_binding::Call::RefreshBuilding { building })
            | Event::Detach(crate::business_detach::Call::RefreshBuilding { building }) => {
                refreshed.push(building);
                Ok(())
            }
            Event::ConstructionNotice {
                building,
                owner,
                structure_kind,
                business,
                business_kind,
                category,
            } => {
                notices.push(
                    [
                        u32::MAX,
                        owner,
                        1,
                        building,
                        structure_kind,
                        business,
                        business_kind,
                        category,
                        u32::MAX,
                        u32::MAX,
                    ],
                    local,
                );
                Ok(())
            }
            Event::RefreshInterface => Ok(()),
            other => Err(format!(
                "saved opening callback {other:?} lacks load-stage owner"
            )),
        },
    );
    let published = roster.publish_accounts(city);
    result?;
    published?;
    if refreshed.last().copied() != Some(command.building as usize) {
        return Err("saved opening missed 4450a0 appearance refresh".into());
    }
    for building in refreshed {
        appearance(
            building,
            city.buildings
                .get(building)
                .ok_or("saved opening appearance leaves building pool")?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
