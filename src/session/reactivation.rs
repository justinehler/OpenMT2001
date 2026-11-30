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
                |size| {
                    let reference = self.allocation_next;
                    self.allocation_next = self
                        .allocation_next
                        .checked_add(
                            (size as u32)
                                .checked_add(0xfff)
                                .ok_or("AI list allocation overflow")?
                                & !0xfff,
                        )
                        .ok_or("AI list arena overflow")?;
                    Ok(reference)
                },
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
                            image
                                .item(crate::game_data::ai::VALUATION_LIMITS)?
                                .final_percent,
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
        bytes
    }

    #[test]
    fn negotiation_restarts_only_with_an_active_controller() {
        let bytes = image_bytes();
        let source = PeImage::parse(&bytes).unwrap();
        let data = crate::game_data::testing::authored_offers(
            &source,
            crate::game_data::ai_behaviour::OfferParameters {
                auction_cash: 0.0,
                auction_margin: 1.0,
                retry_chance_scale: 0.0,
                retry_premium_scale: 0.0,
                takeover_cash: 0.0,
            },
        )
        .unwrap();
        let image = PeImage::with_game_data(&bytes, &data).unwrap();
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
