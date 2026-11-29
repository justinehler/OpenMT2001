//! 46b4d0's ordered probes, using the engine's execution-disabled 47c630.
use crate::{
    pe::PeImage,
    player_manager::{Player, put, word},
};

pub trait Planner {
    fn random_block(
        &mut self,
        player: &mut Player,
        profiles: &mut [[u8; 0x650]],
        roster: &[(u32, u8, u32)],
        kind: u32,
    ) -> Result<i32, String>;
}

pub struct World<'a, 'data> {
    pub image: &'a PeImage<'data>,
    pub parameters: crate::building_parameters::BuildingKinds,
    pub categories: &'a [[u8; 380]; 52],
    pub buildings: &'a [[u8; 916]],
    pub catalog: &'a crate::business_pool::BusinessCatalog,
    pub products: &'a [[[u32; 2]; 6]; 45],
    pub commodities: &'a [[u8; 28]; 32],
    pub residents: &'a crate::economy::ResidentAccounts,
    pub components: &'a mut [f32; 4],
    pub hour: i32,
    pub mode: u32,
    pub allowance: i32,
    pub discount: f32,
    pub affordability_override: bool,
}
impl World<'_, '_> {
    fn probe(
        &mut self,
        player: &mut Player,
        profiles: &mut [[u8; 0x650]],
        references: &[u32],
        player_count: i32,
    ) -> Result<bool, String> {
        // Execute=0 cannot reach proposal insertion or category-count updates.
        // Only the quote components and player planning/RNG stores are live.
        let mut counts = [0; 52 * 45];
        let mut identity = 0;
        let mut world = crate::ai_actions::retained::World {
            building_parameters: self.parameters,
            categories: self.categories,
            buildings: self.buildings,
            catalog: self.catalog,
            products: self.products,
            commodities: self.commodities,
            residents: self.residents,
            player_references: references,
            player_count,
            category_counts: &mut counts,
            proposal_identity: &mut identity,
            construction_components: self.components,
            hour: self.hour,
            mode: self.mode,
            allowance: self.allowance,
            affordability_override: self.affordability_override,
            discount: self.discount,
            proposal_prior: [0; 104],
        };
        crate::ai_actions::retained::choose(
            player,
            profiles,
            self.image,
            crate::ai_actions::Input {
                execute: 0,
                style_override: 0,
                style: 0,
            },
            &mut crate::ai_actions::Planning::default(),
            &mut world,
            |call, _, _| {
                eprintln!(
                    "Original AI planning diagnostic {:08x}: {:?}",
                    call.address,
                    &call.arguments[..call.count]
                );
                Ok(())
            },
        )
    }
}
impl Planner for World<'_, '_> {
    fn random_block(
        &mut self,
        player: &mut Player,
        profiles: &mut [[u8; 0x650]],
        roster: &[(u32, u8, u32)],
        kind: u32,
    ) -> Result<i32, String> {
        if player.bytes.len() < 0x1434 {
            return Err("AI block selection player truncated".into());
        }
        // Owner codes index native manager slots, which need not match the
        // compact Vec's order. Kind 2 accounts do not enter the demand divisor.
        let mut references = [0; 6];
        for &(reference, slot, _) in roster {
            *references
                .get_mut(slot as usize)
                .ok_or("AI planner owner leaves manager slots")? = reference;
        }
        let player_count = roster.iter().filter(|p| p.2 != 2).count() as i32;
        let mut choices = Vec::new();
        for id in 0..52 {
            if crate::ai_targets::undevelopable(self.image, id)? {
                continue;
            }
            let old = word(&player.bytes, 0xb68);
            put(&mut player.bytes, 0xb68, id);
            put(&mut player.bytes, 0xb90, kind);
            // The requested kind remains selected after each probe.
            let result = self.probe(player, profiles, &references, player_count);
            put(&mut player.bytes, 0xb68, old);
            if !result? {
                continue;
            }
            let category = &self.categories[id as usize];
            let owned = match word(category, 0x78) {
                2 => true,
                1 => category[5]
                    .checked_sub(1)
                    .and_then(|slot| roster.iter().find(|owner| owner.1 == slot))
                    .is_some_and(|owner| owner.1 == player.bytes[0x1bc]),
                _ => false,
            };
            if owned && category[0x6c] == 0 {
                choices.push(id as i32);
            }
        }
        if choices.is_empty() {
            return Ok(-1);
        }
        let index = crate::ai_actions::planning::random(player, choices.len() as u32)?;
        Ok(choices[index as usize])
    }
}
