//! Original 4d7210/4d7650 adapters over the simulation's current records.
use crate::{
    business_pool::BusinessCatalog,
    player_manager::{Player, word},
    player_messages::Players,
};

/// Read the assignment allocation at invocation time. Fresh-roster reset and
/// script initialization share this storage through a RefCell, sequentially.
pub trait Ownership {
    fn assignments(&self, reference: u32, count: usize) -> Result<Vec<[u8; 28]>, String>;
}
impl Ownership for crate::ai_ownership::Storage {
    fn assignments(&self, reference: u32, count: usize) -> Result<Vec<[u8; 28]>, String> {
        if count == 0 {
            return Ok(vec![]);
        }
        self.lists
            .get(&reference)
            .and_then(|rows| rows.get(..count))
            .map(<[_]>::to_vec)
            .ok_or("AI stock assignment allocation unresolved".into())
    }
}
impl Ownership for std::cell::RefCell<crate::ai_ownership::Storage> {
    fn assignments(&self, reference: u32, count: usize) -> Result<Vec<[u8; 28]>, String> {
        self.try_borrow()
            .map_err(|_| "AI stock assignment storage is already borrowed")?
            .assignments(reference, count)
    }
}

/// Callback-scoped world input, never retained across simulation ticks.
pub trait Context {
    fn random_block(
        &mut self,
        player: &mut Player,
        profiles: &mut [[u8; 0x650]],
        roster: &[(u32, u8, u32)],
        kind: u32,
    ) -> Result<i32, String>;
    fn catalog(&self) -> &BusinessCatalog;
    fn set_stock(&mut self, player: &Player, factor: f32) -> Result<(), String>;
}

pub struct World<'a, const N: usize = 916> {
    pub planner: Option<&'a mut dyn super::planning::Planner>,
    pub catalog: &'a BusinessCatalog,
    pub ownership: &'a dyn Ownership,
    pub products: &'a [[[u32; 2]; 6]; 45],
    pub buildings: &'a [[u8; N]],
    pub businesses: &'a mut [[u8; 544]],
}
impl<const N: usize> Context for World<'_, N> {
    fn catalog(&self) -> &BusinessCatalog {
        self.catalog
    }
    fn random_block(
        &mut self,
        player: &mut Player,
        profiles: &mut [[u8; 0x650]],
        roster: &[(u32, u8, u32)],
        kind: u32,
    ) -> Result<i32, String> {
        self.planner
            .as_mut()
            .ok_or("AI block selection requires the live planner")?
            .random_block(player, profiles, roster, kind)
    }
    fn set_stock(&mut self, player: &Player, factor: f32) -> Result<(), String> {
        let bytes = player
            .bytes
            .get(..0xb48)
            .ok_or("AI stock player truncated")?;
        let count = u16::from_le_bytes([bytes[0xb46], bytes[0xb47]]) as usize;
        for assignment in self.ownership.assignments(word(bytes, 0xb3c), count)? {
            if assignment[0] == 0 {
                continue;
            }
            let record = self
                .businesses
                .get_mut(word(&assignment, 4) as usize)
                .ok_or("AI stock business leaves pool")?;
            let kind = word(record, 4) as usize;
            let info = self
                .catalog
                .row(kind)
                .ok_or("AI stock kind leaves catalog")?;
            let building = self
                .buildings
                .get(i16::from_le_bytes([record[8], record[9]]) as usize)
                .and_then(|row| row.get(..64))
                .ok_or("AI stock building leaves pool")?;
            let building: &[u8; 64] = building
                .try_into()
                .map_err(|_| "AI stock building truncated")?;
            let volume = (i32::from(building[7]) - i32::from(building[5]) + 1)
                .wrapping_mul(i32::from(building[6]) - i32::from(building[4]) + 1)
                .wrapping_mul(i32::from(building[8]));
            let rate = f32::from_bits(word(info, 0x58));
            // 4610b0 truncates capacity before the adapter's factor multiply.
            let capacity = crate::building_binding::initial_stock_count(volume, rate)?;
            let mut requested = crate::x87::Sum::from_i32(capacity);
            requested.mul_f32(factor)?;
            let quantity = requested.ftol_low_word() as i16;
            if quantity < 0 {
                continue;
            }
            // Use the same 464240 implementation as daily AI stock management.
            let products = &self.products[kind];
            let commodities: Vec<_> = products
                .iter()
                .take(usize::from(info[0x4c]))
                .map(|p| p[0])
                .collect();
            crate::economy::adjust_stock_target(
                record,
                building,
                rate,
                &commodities,
                f32::from_bits(products[0][1]),
                0,
                quantity,
            )?;
        }
        Ok(())
    }
}

pub(super) fn dispatch(
    profile: &[u8; 0x650],
    players: &mut impl Players,
    world: Option<&mut dyn Context>,
    id: u32,
    values: &[f64],
) -> Result<Option<f64>, String> {
    let world = world.ok_or("AI selection callback requires the live world")?;
    match id {
        19 => {
            let choices: Vec<_> = world
                .catalog()
                .rows()
                .iter()
                .enumerate()
                .filter_map(|(kind, row)| (row[0x30] != 0).then_some(kind))
                .collect();
            if choices.is_empty() {
                return Ok(Some(-1.));
            }
            let player = super::setup::linked_player(profile, players)?;
            if player.bytes.len() < 0x230 {
                return Err("AI selection player truncated".into());
            }
            let index = crate::ai_actions::planning::random(player, choices.len() as u32)?;
            Ok(Some(choices[index as usize] as f64))
        }
        20 => {
            let factor = crate::economy::ftol_low_word(values[0]) as f32;
            world.set_stock(super::setup::linked_player(profile, players)?, factor)?;
            Ok(None)
        }
        _ => Err("unknown AI selection binding".into()),
    }
}

pub(super) fn random_block(
    profiles: &mut [[u8; 0x650]],
    players: &mut impl Players,
    world: &mut Option<&mut dyn Context>,
    index: usize,
    kind: f64,
) -> Result<Option<f64>, String> {
    let mut roster = Vec::new();
    while let Some(player) = players.get(roster.len()) {
        roster.push((
            player.reference,
            *player.bytes.get(0x1bc).ok_or("AI block owner truncated")?,
            word(&player.bytes, 0x154),
        ));
    }
    let player = super::setup::linked_player(&profiles[index], players)?;
    if player.bytes.len() < 0xb94 {
        return Err("AI block player truncated".into());
    }
    // 46b4d0 stores this only for a category that reaches a probe; the planner
    // adapter sets it there, so a fully blocked map leaves the prior intact.
    let kind = crate::economy::ftol_low_word(kind) as u32;
    world
        .as_mut()
        .ok_or("AI block callback requires the live world")?
        .random_block(player, profiles, &roster, kind)
        .map(|value| Some(f64::from(value)))
}
