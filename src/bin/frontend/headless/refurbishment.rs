//! Headless evidence for replacements of already linked businesses.
use openmt2001::level_startup::City;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Linked {
    business: u32,
    kind: u32,
    owner: u8,
}

fn linked(building: &[u8; 916], businesses: &[[u8; 544]]) -> Option<Linked> {
    if word(building, 0x14) != 4 {
        return None;
    }
    let business = word(building, 0x1c);
    let row = businesses.get(business as usize)?;
    Some(Linked {
        business,
        kind: word(row, 4),
        owner: row[0xa],
    })
}

/// Opt-in failure setup at the first eligible shared tick after a lower bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Setup {
    slot: usize,
    tick: u32,
}
impl Setup {
    pub fn parse(text: &str) -> Result<Self, String> {
        let (slot, tick) = text
            .split_once(':')
            .ok_or("--failing-ai-business takes SLOT:TICK")?;
        let slot = super::number(slot)? as usize;
        if slot > 5 {
            return Err("failing AI business needs slot 0 to 5".into());
        }
        Ok(Self {
            slot,
            tick: super::number(tick)?,
        })
    }

    fn apply(
        self,
        session: &mut crate::fresh_city::Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Option<(usize, Linked)>, String> {
        let tick = session.world.clock.timing[0];
        let city = &mut session.world.city;
        let roster = &mut session.roster;
        let player = roster
            .manager
            .players
            .get_mut(self.slot)
            .ok_or("failing AI slot absent from roster")?;
        if player.bytes.len() < 0x1e50 || word(&player.bytes, 0x154) != 1 {
            return Err("failing business setup requires an AI slot".into());
        }
        let owner = (self.slot + 1) as u8;
        let Some((building, previous, category)) =
            city.buildings.iter().enumerate().find_map(|(id, row)| {
                let current = linked(row, &city.ledgers.businesses)?;
                let business = &city.ledgers.businesses[current.business as usize];
                let category = word(row, 0x40).checked_sub(0x617628)? as usize / 380;
                let block = city.categories.get(category)?;
                let grid: &[u8; 49] = block[0x9c..0xcd].try_into().unwrap();
                let vacant = (0..5).any(|x| {
                    (0..5).any(|y| openmt2001::building_pool::can_place(grid, [x, y, x + 2, y + 2]))
                });
                (block[5] == owner
                    && block[0x6c] == 0
                    && vacant
                    && row[0x2d] == owner
                    && current.owner == owner
                    && current.kind != 44
                    && city
                        .catalog
                        .info
                        .row(current.kind as usize)
                        .is_some_and(|info| word(info, 0xc) == 0)
                    && business[0x21c] != 0
                    && u16::from_le_bytes(business[8..10].try_into().unwrap()) as usize == id)
                    .then_some((id, current, category))
            })
        else {
            return Ok(None);
        };
        let business = previous.business;
        // Give the real ranking pass an unlocked owned plot with room, rather
        // than whichever completed or auction-locked target the AI last used.
        put(&mut player.bytes, 0xb68, category as u32);
        player.bytes[0xb4c..0xb4e].copy_from_slice(&(tick.wrapping_add(125) as u16).to_le_bytes());
        let chains = openmt2001::building_pool::category_chains(
            &city.categories,
            &city.buildings,
            0x591318,
        )?;
        openmt2001::ai_business::rebuild_category_counts(
            &mut roster.category_counts,
            &chains,
            &city.buildings,
            &city.ledgers.businesses,
        )?;
        // Refresh the ordinary ownership view on replicas too. Only the authority
        // ticks the AI in connected play; this setup makes the same business fail
        // everywhere without writing a proposal or submitting any command.
        let next = &mut session.allocation_next;
        openmt2001::ai_ownership::maintain_player(
            &mut roster.ai_ownership,
            player,
            &city.categories,
            &city.buildings,
            &city.ledgers.businesses,
            image,
            &city.catalog.info,
            |size| {
                let reference = *next;
                let size = u32::try_from(size)
                    .map_err(|_| "AI setup allocation size overflow")?
                    .checked_add(15)
                    .ok_or("AI setup allocation alignment overflow")?
                    & !15;
                *next = next
                    .checked_add(size)
                    .ok_or("AI setup allocation arena exhausted")?;
                if reference == 0 {
                    return Err("AI setup allocation begins at null".into());
                }
                Ok(reference)
            },
        )?;
        let character = word(&player.bytes, 0x150) as usize;
        let difficulty = word(&player.bytes, 0x13f4) as usize;
        let offset = character
            .checked_mul(0x650)
            .and_then(|n| {
                difficulty
                    .checked_mul(36)
                    .and_then(|d| n.checked_add(0x5bd + d))
            })
            .ok_or("AI setup profile offset overflow")?;
        let age = *roster
            .profiles
            .as_flattened()
            .get(offset)
            .ok_or("AI setup maintenance profile missing")?;
        let entries = roster
            .ai_ownership
            .lists
            .get_mut(&word(&player.bytes, 0xb3c))
            .ok_or("AI setup ownership allocation missing")?;
        let day = city
            .catalog
            .info
            .row(previous.kind as usize)
            .ok_or("AI setup business kind missing")?[0x5c]
            < 18;
        // Model a retired development kind: the existing shop remains live,
        // but the real ranker must choose among other eligible businesses.
        city.catalog
            .info
            .row_mut(previous.kind as usize)
            .ok_or("AI setup business kind missing")?[0x30] = 0;
        mark_failure(player, entries, business, age, day)?;
        eprintln!(
            "[failing AI business] tick={tick} player={owner} building={building} business={business} kind={} grade=5 age={age} retired_kind=1",
            previous.kind
        );
        Ok(Some((building, previous)))
    }
}

fn mark_failure(
    player: &mut openmt2001::player_manager::Player,
    entries: &mut [[u8; 28]],
    business: u32,
    age: u8,
    day: bool,
) -> Result<(), String> {
    let entry = entries
        .iter_mut()
        .find(|row| row[0] != 0 && word(*row, 4) == business)
        .ok_or("AI setup business absent from ownership list")?;
    put(entry, 0xc, 5);
    put(entry, 0x10, u32::from(age));
    player.bytes[0xb58] = u8::from(day);
    // Retain this seeded grade until the requested maintenance decision reads it.
    // Later scheduled performance refreshes resume normally.
    let flags = (word(&player.bytes, 0x220) & !0x20) | 8;
    put(&mut player.bytes, 0x220, flags);
    Ok(())
}

pub(super) struct Failure {
    pending: Option<Setup>,
    watching: Option<(usize, Linked)>,
    last_diagnostic: Option<u32>,
}
impl Failure {
    pub fn new(setup: Option<Setup>) -> Self {
        Self {
            pending: setup,
            watching: None,
            last_diagnostic: None,
        }
    }
    pub fn before_frame(
        &mut self,
        session: &mut crate::fresh_city::Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<(), String> {
        if let Some(setup) = self.pending
            && session.world.clock.timing[0] >= setup.tick
        {
            if let Some(watching) = setup.apply(session, image)? {
                self.watching = Some(watching);
                self.pending = None;
            }
        }
        Ok(())
    }
    fn observe(
        &mut self,
        buildings: &[[u8; 916]],
        businesses: &[[u8; 544]],
    ) -> Option<(usize, Linked, Linked)> {
        let (building, previous) = self.watching?;
        let current = linked(buildings.get(building)?, businesses)?;
        if current.owner != previous.owner
            || current.business == previous.business
            || businesses.get(previous.business as usize)?[0x21c] != 0
            || businesses.get(current.business as usize)?[0x21c] == 0
        {
            return None;
        }
        self.watching = None;
        Some((building, previous, current))
    }
    pub fn after_frame(&mut self, session: &crate::fresh_city::Session<'_>) {
        let city = &session.world.city;
        let tick = session.world.clock.timing[0];
        if let Some((_, previous)) = self.watching
            && tick.is_multiple_of(5000)
            && self.last_diagnostic != Some(tick)
        {
            self.last_diagnostic = Some(tick);
            let player = &session.roster.manager.players[usize::from(previous.owner) - 1];
            let entry = session
                .roster
                .ai_ownership
                .lists
                .get(&word(&player.bytes, 0xb3c))
                .and_then(|rows| {
                    rows.iter()
                        .find(|row| row[0] != 0 && word(*row, 4) == previous.business)
                });
            let grade = entry.map(|row| (word(row, 0xc), word(row, 0x10)));
            let offers = (0..10)
                .filter(|i| word(&player.bytes, 0x248 + i * 0x68 + 0x10) == 6)
                .count();
            eprintln!(
                "[AI failure decision] tick={tick} player={} grade_age={grade:?} flags={:#x} disabled={} stopped={} paused={} offers={} replacements={offers}",
                previous.owner,
                word(&player.bytes, 0x220),
                player.bytes[0x1400],
                player.bytes[0x1403],
                player.bytes[0x1df8],
                player.bytes[0x1404]
            );
        }
        if let Some((building, previous, current)) =
            self.observe(&city.buildings, &city.ledgers.businesses)
        {
            eprintln!(
                "[business replacement] tick={tick} player={} building={building} old_business={} old_kind={} business={} kind={}",
                current.owner, previous.business, previous.kind, current.business, current.kind
            );
        }
    }
    pub fn finish(&self) -> Result<(), String> {
        if self.pending.is_some() {
            Err("run ended before an existing AI business could be marked failing".into())
        } else if self.watching.is_some() {
            Err("AI did not replace the seeded failing business".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refurbishment_observer_ignores_empty_and_pending_buildings() {
        let mut building = [0; 916];
        let mut business = [0; 544];
        put(&mut building, 0x14, 4);
        put(&mut building, 0x1c, u32::MAX);
        assert_eq!(linked(&building, &[business]), None);
        put(&mut building, 0x1c, 0);
        put(&mut business, 4, 17);
        business[0xa] = 3;
        assert_eq!(
            linked(&building, &[business]),
            Some(Linked {
                business: 0,
                kind: 17,
                owner: 3
            })
        );
        put(&mut building, 0x14, 3);
        assert_eq!(linked(&building, &[business]), None);
    }

    #[test]
    fn failing_ai_setup_observes_replacement_once_and_requires_it_before_success() {
        let mut building = [0; 916];
        put(&mut building, 0x14, 4);
        put(&mut building, 0x1c, 0);
        let mut businesses = [[0; 544]; 2];
        for (kind, business) in businesses.iter_mut().enumerate() {
            put(business, 4, kind as u32);
            business[0xa] = 3;
            business[0x21c] = 1;
        }
        let previous = linked(&building, &businesses).unwrap();
        let mut failure = Failure {
            pending: None,
            watching: Some((0, previous)),
            last_diagnostic: None,
        };
        assert!(failure.finish().is_err());
        assert!(failure.observe(&[building], &businesses).is_none());
        put(&mut businesses[0], 4, 17);
        assert!(
            failure.observe(&[building], &businesses).is_none(),
            "in-place conversion is not replacement"
        );
        put(&mut building, 0x1c, 1);
        assert!(
            failure.observe(&[building], &businesses).is_none(),
            "the old business must be removed"
        );
        businesses[0][0x21c] = 0;
        assert_eq!(
            failure.observe(&[building], &businesses),
            Some((
                0,
                previous,
                Linked {
                    business: 1,
                    kind: 1,
                    owner: 3
                }
            ))
        );
        assert!(failure.observe(&[building], &businesses).is_none());
        assert!(failure.finish().is_ok());
        assert!(Failure::new(None).finish().is_ok());
        assert!(
            Failure::new(Some(Setup {
                slot: 2,
                tick: 10000
            }))
            .finish()
            .is_err()
        );
    }
    #[test]
    fn failing_ai_setup_seeds_only_the_selected_active_business_and_schedules_maintenance() {
        let mut player = openmt2001::player_manager::Player {
            reference: 0x10010000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        put(&mut player.bytes, 0x220, 0x130);
        let mut entries = [[0; 28]; 3];
        for (id, entry) in entries.iter_mut().enumerate() {
            entry[0] = 1;
            put(entry, 4, id as u32);
        }
        let before = entries;
        mark_failure(&mut player, &mut entries, 1, 3, true).unwrap();
        assert_eq!(entries[0], before[0]);
        assert_eq!(entries[2], before[2]);
        assert_eq!(word(&entries[1], 0xc), 5);
        assert_eq!(word(&entries[1], 0x10), 3);
        assert_eq!(word(&player.bytes, 0x220), 0x118);
        assert_eq!(player.bytes[0xb58], 1);
        assert!(mark_failure(&mut player, &mut entries, 9, 3, true).is_err());
        entries[1][0] = 0;
        assert!(mark_failure(&mut player, &mut entries, 1, 3, true).is_err());
    }

    #[test]
    fn failing_ai_setup_validates_slot_and_tick() {
        assert_eq!(
            Setup::parse("2:10000").unwrap(),
            Setup {
                slot: 2,
                tick: 10000
            }
        );
        for input in ["6:10000", "2", "x:1", "2:NaN", "2:1:1"] {
            assert!(Setup::parse(input).is_err(), "{input}");
        }
    }
}
