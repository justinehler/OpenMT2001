//! Original adjustment-arrow writes and submission over the retained city.
use openmt2001::session::{CommandAssets, Session};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Price { slot: usize, increase: bool },
    Stock { slot: usize, increase: bool },
    Rent { increase: bool },
    Apply,
}
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub building: usize,
    pub business: usize,
}

/// Move one pending price or rent by an arrow step (0x419d3c, 0x40cbd5).
fn monetary_step(record: &mut [u8; 544], at: usize, increase: bool, apartment: bool) {
    let current = f32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    let value = openmt2001::economy::adjust_price(current, increase, apartment);
    record[at..at + 4].copy_from_slice(&value.to_le_bytes());
    record[0x208] = 1;
}

pub fn edit(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    target: Target,
    action: Action,
) -> Result<[u8; 544], String> {
    edit_steps(session, assets, target, action, 1)
}

/// `edit` for an arrow held across redraws: `steps` identical pulses applied
/// in order to one draft. A pulse that cannot apply after the first ends the
/// batch with what was done; the first pulse reports its error as `edit` does.
pub fn edit_steps(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    target: Target,
    action: Action,
    steps: u32,
) -> Result<[u8; 544], String> {
    let steps = steps.max(1);
    let building = session
        .world
        .buildings
        .get(target.building)
        .ok_or("adjustment building leaves city")?;
    let record = session
        .world
        .ledgers
        .businesses
        .get(target.business)
        .ok_or("adjustment business leaves city")?;
    let player = session
        .roster
        .manager
        .players
        .iter()
        .find(|player| player.reference == session.roster.status.current_player)
        .map(|player| i32::from(player.bytes[0x1bc]))
        .ok_or("Current player is not in the live roster")?;
    if building[0x3f] == 0
        || record[0x21c] == 0
        || u32::from_le_bytes(building[0x1c..0x20].try_into().unwrap()) as usize != target.business
        || usize::from(u16::from_le_bytes(record[8..10].try_into().unwrap())) != target.building
        || i32::from(record[0xa]) != player + 1
    {
        return Err("Business is no longer active and owned by the current player".into());
    }
    let mut draft = *record;
    let kind = u32::from_le_bytes(record[4..8].try_into().unwrap()) as usize;
    let info = session
        .world
        .catalog
        .info
        .row(kind)
        .ok_or("adjustment catalog leaves city")?;
    match action {
        Action::Refresh => return Ok(draft),
        Action::Price { slot, increase } | Action::Stock { slot, increase } => {
            if record[..4] != [0; 4] || slot >= usize::from(info[0x4c]) || slot >= 6 {
                return Err("Adjustment target is not a retail product".into());
            }
            if matches!(action, Action::Price { .. }) {
                for _ in 0..steps {
                    monetary_step(&mut draft, 0x1ec + slot * 4, increase, false);
                }
            } else {
                let at = 0x1e0 + slot * 2;
                let catalog = session.world.catalog.products[kind].map(|p| p[0]);
                for step in 0..steps {
                    let mut next = draft;
                    let old = i16::from_le_bytes(next[at..at + 2].try_into().unwrap());
                    let quantity = if increase {
                        old.wrapping_add(1)
                    } else {
                        old.wrapping_sub(1)
                    };
                    match openmt2001::economy::adjust_stock_target(
                        &mut next,
                        building[..64].try_into().unwrap(),
                        f32::from_le_bytes(info[0x58..0x5c].try_into().unwrap()),
                        &catalog,
                        f32::from_bits(session.world.catalog.products[kind][slot][1]),
                        slot,
                        quantity,
                    ) {
                        Ok(()) => draft = next,
                        Err(error) if step == 0 => return Err(error),
                        Err(_) => break,
                    }
                }
            }
        }
        Action::Rent { increase } => {
            if record[..4] != [1, 0, 0, 0] {
                return Err("Rent adjustment requires an apartment".into());
            }
            for _ in 0..steps {
                monetary_step(&mut draft, 0x204, increase, true);
            }
        }
        Action::Apply => {
            // Original464060 clears dirty before scheduling all of this player's
            // pending records. The normal queue applies their terms25 ticks later.
            let mut commands = Vec::new();
            openmt2001::economy::submit_business_terms(
                &mut session.world.ledgers.businesses,
                player,
                |command, _| {
                    commands.push(command);
                    Ok(())
                },
            )?;
            for command in commands {
                session.submit_command(
                    openmt2001::live_commands::Command::Terms(command),
                    assets,
                    |event| Err(format!("Immediate adjustment callback requires {event:?}")),
                )?;
            }
            return Ok(session.world.ledgers.businesses[target.business]);
        }
    }
    session.world.ledgers.businesses[target.business] = draft;
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn price_arrow_submission_keeps_active_price_until_delayed_dispatch() {
        let mut businesses = vec![[0; 544]; 600];
        for index in [31, 32, 33] {
            let row = &mut businesses[index];
            row[0x21c] = 1;
            row[0xa] = if index == 33 { 2 } else { 1 };
            row[0x210..0x214].copy_from_slice(&(index as u32).to_le_bytes());
            row[0x1c4..0x1c8].copy_from_slice(&11f32.to_le_bytes());
            row[0x1ec..0x1f0].copy_from_slice(&11f32.to_le_bytes());
            monetary_step(row, 0x1ec, true, false);
        }
        let pending = 11.1f32.to_bits();
        let mut queue = openmt2001::economy::LocalBusinessCommands::default();
        queue
            .submit_pending(&mut businesses, 0, 10000, |_, _| {
                panic!("applied on submit")
            })
            .unwrap();
        assert_eq!(businesses[31][0x208], 0);
        assert_eq!(
            businesses[32][0x208], 0,
            "Apply submits every dirty record of the player"
        );
        assert_eq!(
            businesses[33][0x208], 1,
            "another player's pending edit is untouched"
        );
        let mut seen = Vec::new();
        for tick in [10001, 10024, 10025, 10026] {
            queue
                .drain(&mut [tick, tick], |command| {
                    assert_eq!(command.terms.prices[0].to_bits(), pending);
                    seen.push((tick, command.business_index));
                    Ok(())
                })
                .unwrap();
            if tick < 10025 {
                assert!(seen.is_empty());
            }
        }
        assert_eq!(seen, [(10025, 31), (10025, 32)]);
        assert_eq!(businesses[31][0x1c4..0x1c8], 11f32.to_le_bytes());
        monetary_step(&mut businesses[31], 0x1ec, false, false);
        assert_eq!(businesses[31][0x1ec..0x1f0], 11f32.to_le_bytes());
        businesses[31][0x1ec..0x1f0].copy_from_slice(&0.1f32.to_le_bytes());
        monetary_step(&mut businesses[31], 0x1ec, false, false);
        assert_eq!(businesses[31][0x1ec..0x1f0], 0.1f32.to_le_bytes());
    }

    #[test]
    fn stock_arrow_submission_keeps_active_target_until_delayed_dispatch() {
        let mut businesses = vec![[0; 544]; 600];
        let row = &mut businesses[31];
        row[0x21c] = 1;
        row[0xa] = 1;
        row[0x210..0x214].copy_from_slice(&31u32.to_le_bytes());
        row[0x1b8..0x1ba].copy_from_slice(&3i16.to_le_bytes());
        row[0x1e0..0x1e2].copy_from_slice(&3i16.to_le_bytes());
        let mut building = [0; 64];
        building[8] = 1;
        openmt2001::economy::adjust_stock_target(row, &building, 10.0, &[0, u32::MAX], 1.0, 0, 2)
            .unwrap();
        assert_eq!(&row[0x1e0..0x1e2], &2i16.to_le_bytes());
        assert_eq!(&row[0x1b8..0x1ba], &3i16.to_le_bytes());
        let mut queue = openmt2001::economy::LocalBusinessCommands::default();
        queue
            .submit_pending(&mut businesses, 0, 10000, |_, _| {
                panic!("applied on submit")
            })
            .unwrap();
        assert_eq!(businesses[31][0x208], 0);
        let mut seen = Vec::new();
        for tick in [10001, 10024, 10025, 10026] {
            queue
                .drain(&mut [tick, tick], |command| {
                    assert_eq!(command.terms.stock_targets[0], 2);
                    seen.push((tick, command.business_index));
                    Ok(())
                })
                .unwrap();
            if tick < 10025 {
                assert!(seen.is_empty());
            }
        }
        assert_eq!(seen, [(10025, 31)]);
        assert_eq!(&businesses[31][0x1b8..0x1ba], &3i16.to_le_bytes());
    }

    #[test]
    fn rent_arrow_submits_pending_charge_and_preserves_active_until_dispatch() {
        let mut businesses = vec![[0; 544]; 600];
        let row = &mut businesses[31];
        row[..4].copy_from_slice(&1u32.to_le_bytes());
        row[0x21c] = 1;
        row[0xa] = 1;
        row[0x210..0x214].copy_from_slice(&31u32.to_le_bytes());
        row[0x1dc..0x1e0].copy_from_slice(&0.4f32.to_le_bytes());
        row[0x204..0x208].copy_from_slice(&0.4f32.to_le_bytes());
        monetary_step(row, 0x204, true, true);
        assert_eq!(&row[0x204..0x208], &0.5f32.to_le_bytes());
        assert_eq!(&row[0x1dc..0x1e0], &0.4f32.to_le_bytes());
        let mut queue = openmt2001::economy::LocalBusinessCommands::default();
        queue
            .submit_pending(&mut businesses, 0, 10000, |_, _| {
                panic!("rent applied before its delay")
            })
            .unwrap();
        assert_eq!(businesses[31][0x208], 0);
        let mut applied = Vec::new();
        for tick in [10001, 10024, 10025, 10026] {
            queue
                .drain(&mut [tick, tick], |command| {
                    assert_eq!(command.terms.rent.to_bits(), 0.5f32.to_bits());
                    applied.push((tick, command.business_index));
                    Ok(())
                })
                .unwrap();
            if tick < 10025 {
                assert!(applied.is_empty());
            }
        }
        assert_eq!(applied, [(10025, 31)]);
        assert_eq!(&businesses[31][0x1dc..0x1e0], &0.4f32.to_le_bytes());
        businesses[31][0x204..0x208].copy_from_slice(&0.1f32.to_le_bytes());
        monetary_step(&mut businesses[31], 0x204, false, true);
        assert_eq!(&businesses[31][0x204..0x208], &0.1f32.to_le_bytes());
    }

    #[test]
    #[ignore = "requires original business adjustment arrow fixture"]
    fn matches_native_monetary_arrows() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_BUSINESS_EDIT")).unwrap();
        assert_eq!(&bytes[..8], b"MTBEDT01");
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 12 + count * 1092);
        for (i, case) in bytes[12..].as_chunks::<1092>().0.iter().enumerate() {
            let apartment = case[0] != 0;
            let increase = case[1] != 0;
            let slot = usize::from(case[2]);
            let mut record: [u8; 544] = case[4..548].try_into().unwrap();
            monetary_step(
                &mut record,
                if apartment { 0x204 } else { 0x1ec + slot * 4 },
                increase,
                apartment,
            );
            assert_eq!(record.as_slice(), &case[548..], "case {i}");
        }
    }
}
