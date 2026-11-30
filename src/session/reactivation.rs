//! Original478ea0 computer-player reset, ownership refresh and auction restart.
use super::Session;
use crate::{
    ai_messages::offers::{self, auction, auction::valuation},
    pe::PeImage,
    player_manager::{Player, word},
};

impl Session<'_> {
    /// Reactivate computer players in roster order, completing all three
    /// original478ea0 steps for each player before moving to the next.
    /// Promotion (451c37) passes false to skip inactive players; save load
    /// (4bbd8e) passes true because it checks only the player's kind.
    pub fn reactivate_computer_players(
        &mut self,
        image: &PeImage<'_>,
        include_inactive: bool,
    ) -> Result<(), String> {
        self.roster.publish_accounts(&self.world.city)?;
        for slot in 0..self.roster.manager.players.len() {
            let (before, rest) = self.roster.manager.players.split_at_mut(slot);
            let (player, after) = rest.split_first_mut().unwrap();
            if word(&player.bytes, 0x154) != 1 || (!include_inactive && player.bytes[0x10] == 0) {
                continue;
            }
            player.reset_ai(image, &mut self.world.ai_demand.ready, &mut |reference| {
                self.roster.ai_ownership.lists.remove(&reference);
                Ok(())
            })?;
            crate::ai_ownership::maintain_player(
                &mut self.roster.ai_ownership,
                player,
                &self.world.categories,
                &self.world.buildings,
                &self.world.ledgers.businesses,
                image,
                &self.world.catalog.info,
                |size| allocate_ownership(&mut self.allocation_next, size),
            )?;
            // Read the controller after reset and ownership maintenance,
            // matching478eaf. Negotiation with a null packet cannot send a
            // command:477be0 only rebuilds this player's auction budget.
            let city = &self.world.city;
            let commodity_active = city.commodities.resident_inputs().map(|c| c.active);
            let scoring = valuation::scoring::World {
                image,
                categories: &city.categories,
                buildings: &city.buildings,
                businesses: &city.ledgers.businesses,
                catalog: &city.catalog.info,
                railroad_income: &self.population.properties.totals,
                loan_status: &city.objective.cash_statuses,
                hour: self.world.clock.hour() as i32,
                residents: &city.ledgers.residents,
                commodity_active: &commodity_active,
                before,
                after,
            };
            restart_negotiation(
                player,
                &city.auction,
                &city.objective.cash_statuses,
                image,
                |call, player| match call {
                    offers::Call::AuctionBudget => {
                        let mut amount = 0;
                        let extended = valuation::evaluate(
                            player,
                            1,
                            city.auction.offer_view().map(|a| a.category),
                            image.f32_at(0x5250e0)?,
                            &mut amount,
                            |call, player| scoring.dispatch(call, player),
                        )?;
                        Ok(offers::Reply {
                            amount,
                            extended,
                            value: 0,
                        })
                    }
                    offers::Call::CategoryValue(category) => {
                        let category = city
                            .categories
                            .get(category as usize)
                            .ok_or("offer value category unresolved")?;
                        Ok(offers::Reply {
                            extended: offers::execution::category_value(category, image)?,
                            ..Default::default()
                        })
                    }
                    _ => Err("unexpected computer reactivation negotiation call".into()),
                },
            )?;
        }
        Ok(())
    }
}

fn allocate_ownership(next: &mut u32, size: usize) -> Result<u32, String> {
    let reference = *next;
    *next = next
        .checked_add(
            u32::try_from(size)
                .map_err(|_| "AI list allocation size overflow")?
                .checked_add(0xfff)
                .ok_or("AI list allocation overflow")?
                & !0xfff,
        )
        .ok_or("AI list arena overflow")?;
    Ok(reference)
}

fn restart_negotiation(
    player: &mut Player,
    auction: &auction::State,
    statuses: &[u8; 6],
    image: &PeImage<'_>,
    callback: impl FnMut(offers::Call, &mut Player) -> Result<offers::Reply, String>,
) -> Result<(), String> {
    let controller = &auction.controller;
    if controller.reference != 0 && (controller.record[0x7d] != 0 || controller.record[0x7c] != 0) {
        // Kind1 invokes477be0 directly; kind0 would add4779b0's13c5 gate.
        offers::predecision(
            player,
            1,
            0,
            auction.offer_view(),
            statuses,
            image,
            callback,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_manager::put;

    fn image_bytes() -> Vec<u8> {
        let mut bytes = vec![0; 0x300];
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 0x40);
        bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
        bytes[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        bytes[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        bytes[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0x74, 0x400000);
        put(&mut bytes, 0x84, 0x125000);
        put(&mut bytes, 0x88, 0x200);
        put(&mut bytes, 0x8c, 0x100);
        put(&mut bytes, 0x278, 1f32.to_bits());
        bytes
    }

    #[test]
    fn session_save_exhausted_cursor_can_rebuild_ai_ownership() {
        use crate::session_save::{Output, native_player_allocations};
        let mut player = Player {
            reference: 0x20000000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        player.bytes[0x10] = 1;
        put(&mut player.bytes, 0x154, 1);
        put(&mut player.bytes, 0x21c, 0x20002000);
        put(&mut player.bytes, 0x210, 0x20003000);
        let mut record = Output(Vec::new());
        record.word(1);
        let mut manager = [0; 40];
        put(&mut manager, 8, 1);
        put(&mut manager, 16, player.reference);
        record.0.extend_from_slice(&manager);
        record.word(player.reference);
        record.word(player.reference);
        record.blob(&player.bytes).unwrap();
        record.word(3);
        // A surviving inbox beyond the constructors must also be reserved.
        for reference in [0x20002000, 0x20003000, 0x20008000] {
            record.word(reference);
            record.0.extend_from_slice(&[0; 48]);
        }
        let mut runtime = vec![0; 36];
        put(&mut runtime, 32, 0xfffff000);
        let mut bytes = Output(Vec::new());
        bytes.word(0x80000);
        bytes.blob(&[0; 48]).unwrap();
        bytes.word(0x40);
        bytes.blob(&player.bytes[4..444]).unwrap();
        bytes.word(u32::MAX);
        bytes.word(0);
        let records: Vec<_> = (1..=13)
            .map(|tag| {
                (
                    tag,
                    match tag {
                        2 => record.0.clone(),
                        3 => runtime.clone(),
                        _ => vec![],
                    },
                )
            })
            .collect();
        crate::save::extension::append(&mut bytes.0, &records).unwrap();
        let saved = crate::save::SaveFile::parse(&bytes.0).unwrap();
        // There is no smaller arena-end constant: the live allocator uses
        // checked DWORD addition. A normal page allocation can reach this
        // cursor; only the following page overflows.
        let mut reachable = 0xffffe000;
        assert_eq!(
            crate::ai_runtime::allocate(&mut reachable, 0x1000).unwrap(),
            0xffffe000
        );
        assert_eq!(reachable, 0xfffff000);
        assert!(crate::ai_runtime::allocate(&mut reachable, 0x1000).is_err());
        let allocations = native_player_allocations(&saved).unwrap().unwrap();
        let mut next = allocations.reserve_runtime(0x20004000);
        // Use the real ownership maintenance and the reactivation allocator.
        let mut image_bytes = image_bytes();
        image_bytes.resize(0x140200, 0);
        put(&mut image_bytes, 0x84, 0);
        put(&mut image_bytes, 0x88, 0x140000);
        put(&mut image_bytes, 0x8c, 0x200);
        let image = PeImage::parse(&image_bytes).unwrap();
        let mut categories = [[0; 380]; 52];
        put(&mut categories[0], 0x84, 1f32.to_bits());
        let mut buildings = vec![[0; 916]; 600];
        put(&mut buildings[0], 0x40, 0x617628);
        let mut businesses = vec![[0; 544]; 600];
        businesses[0][10] = 1;
        businesses[0][0x21c] = 1;
        put(&mut businesses[0], 0x20, 1f32.to_bits());
        let catalog = crate::business_pool::BusinessCatalog::from_pe(&image).unwrap();
        let mut storage = crate::ai_ownership::Storage::default();
        crate::ai_ownership::maintain_player(
            &mut storage,
            &mut player,
            &categories,
            &buildings,
            &businesses,
            &image,
            &catalog,
            |size| allocate_ownership(&mut next, size),
        )
        .expect("an exhausted saved cursor must not prevent native AI rebuilding");
        let reference = word(&player.bytes, 0xb3c);
        assert_eq!(reference, 0x20008030);
        assert!(next <= 0xfffff000);
        assert_eq!(storage.lists[&reference].len(), 1);
    }

    #[test]
    fn negotiation_restarts_only_with_an_active_controller() {
        let bytes = image_bytes();
        let image = PeImage::parse(&bytes).unwrap();
        //478ea0 accepts either flag;477be0 itself requires7d, so an
        // announcement-only controller (7c) leaves the AI unchanged.
        for (reference, announcement, active, restart) in [
            (0, 1, 1, false),
            (1, 0, 0, false),
            (1, 1, 0, false),
            (1, 0, 1, true),
            (1, 1, 1, true),
            (1, 2, 3, true),
        ] {
            let mut auction = auction::State::default();
            auction.controller.reference = reference;
            auction.controller.record[0x7c] = announcement;
            auction.controller.record[0x7d] = active;
            put(&mut auction.controller.record, 4, 12);
            let mut player = Player {
                reference: 0x10000000,
                bytes: vec![0; 0x1e50],
                auxiliaries: vec![],
            };
            put(&mut player.bytes, 0xb68, 6);
            put(&mut player.bytes, 0xcb8, 777);
            // A restart must bypass4779b0's already-prepared gate.
            player.bytes[0x13c5] = 1;
            let before = player.bytes.clone();
            let mut calls = Vec::new();
            restart_negotiation(
                &mut player,
                &auction,
                &[0; 6],
                &image,
                |call, player| match call {
                    offers::Call::AuctionBudget => {
                        calls.push(0);
                        assert_eq!(word(&player.bytes, 0xb68), 12);
                        Ok(offers::Reply {
                            amount: 600,
                            ..Default::default()
                        })
                    }
                    offers::Call::CategoryValue(category) => {
                        calls.push(1);
                        assert_eq!(category, 12);
                        assert_eq!(word(&player.bytes, 0xb68), 6);
                        Ok(offers::Reply {
                            extended: crate::x87::Sum::from_i32(100),
                            ..Default::default()
                        })
                    }
                    other => panic!("unexpected restart call: {other:?}"),
                },
            )
            .unwrap();
            if restart {
                assert_eq!(calls, [0, 1]);
                assert_eq!(word(&player.bytes, 0xcb8), 600);
                assert_eq!(player.bytes[0xcb4], 1);
                assert_eq!(player.bytes[0x13c4], 1);
                assert_eq!(player.bytes[0x13c5], 1);
                assert_eq!(word(&player.bytes, 0xb68), 6);
            } else {
                assert!(calls.is_empty());
                assert_eq!(player.bytes, before);
            }
        }
    }
}
