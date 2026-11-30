//! Check peer-controlled references before any consumer stores or callbacks.
//! Do not rerun UI/AI placement, quoting or refurbishment admission here.
use super::{Command, Runtime};
use crate::{
    network::commands::{Request, Targets},
    pe::PeImage,
    player_manager::word,
};

impl Runtime<'_> {
    pub(super) fn connected_command(&self, command: &Command, image: &PeImage<'_>) -> bool {
        let owner_exists =
            |owner: u32| owner != 0 && owner as usize <= self.roster.manager.players.len();
        let request = match command {
            Command::Demolish(c) => {
                // The wire owner is not retained in the native command. Resolve
                // the actual payer, exactly as the demolition consumer does.
                let Some(b) = self.city.buildings.get(usize::from(c.building)) else {
                    return false;
                };
                let business = word(b, 0x1c);
                let owner = if business == u32::MAX {
                    b[0x2d]
                } else {
                    let Some(business) = self.city.ledgers.businesses.get(business as usize) else {
                        return false;
                    };
                    business[0xa]
                };
                Request::demolition(0, owner, c)
            }
            Command::Open(c) => {
                // The native opener also replaces an existing business (AI
                // refurbishment). Only resolve storage here; admission owns
                // the empty-building versus replacement policy.
                return owner_exists(c.owner)
                    && Request::business_open(0, c).validate().is_ok()
                    && self
                        .city
                        .buildings
                        .get(c.building as usize)
                        .is_some_and(|b| b[0x3f] != 0 && word(b, 0) == c.building);
            }
            Command::Convert(c) => Request::conversion(0, c),
            Command::SellBusiness(c) => Request::business_sale(0, c),
            Command::Takeover(c) => {
                let Some(b) = self.city.buildings.get(c.building as usize) else {
                    return false;
                };
                let Some(offset) = word(b, 0x40).checked_sub(0x617628) else {
                    return false;
                };
                if !offset.is_multiple_of(380) {
                    return false;
                }
                let Some(category) = self.city.categories.get(offset as usize / 380) else {
                    return false;
                };
                Request::takeover(0, category[5], c)
            }
            Command::Terms(c) => {
                let Some(b) = self.city.ledgers.businesses.get(c.business_index as usize) else {
                    return false;
                };
                Request::terms(0, b[0xa], c)
            }
            Command::PropertyTransfer {
                category, owner, ..
            } => {
                return (0..52).contains(category)
                    && (*owner == 0 || owner_exists(u32::from(*owner)));
            }
            Command::Auction { descriptor: d } => {
                return match word(d, 4) {
                    0x16 => {
                        (0..52).contains(&i16::from_le_bytes([d[24], d[25]]))
                            && (d[26] == 0 || owner_exists(u32::from(d[26])))
                    }
                    0x19 => word(d, 20) < 52,
                    0x1d => {
                        word(d, 20) < 52
                            && (word(d, 24) == u32::MAX
                                || (word(d, 24) as usize) < self.roster.manager.players.len())
                    }
                    0x27..=0x2a => (d[0x15] as usize) < self.roster.manager.players.len(),
                    _ => false,
                };
            }
            Command::EventCard(c) => {
                if !owner_exists(c.player.wrapping_add(1))
                    || c.card >= crate::event_cards::COUNT as u32
                {
                    return false;
                }
                let Ok(row) = crate::event_cards::lifecycle::card_row(image, c.card) else {
                    return false;
                };
                if word(row, 12) != 6 {
                    return true;
                }
                return match word(row, 8) {
                    0 => self
                        .city
                        .ledgers
                        .businesses
                        .get(c.target as usize)
                        .is_some_and(|b| b[0x21c] != 0),
                    1 | 5 | 6 | 7 => (0..52).contains(&c.target),
                    2 | 3 | 4 | 8 => self.city.buildings.get(c.target as usize).is_some_and(|b| {
                        b[0x3f] != 0
                            && (word(b, 0x1c) == u32::MAX
                                || self
                                    .city
                                    .ledgers
                                    .businesses
                                    .get(word(b, 0x1c) as usize)
                                    .is_some_and(|b| b[0x21c] != 0))
                    }),
                    _ => false,
                };
            }
            // Status/removal and construction keep their existing admission.
            _ => return true,
        };
        owner_exists(u32::from(request.owner))
            && request.validate().is_ok()
            && Targets::new(
                &self.city.buildings,
                &self.city.ledgers.businesses,
                &self.city.categories,
            )
            .check(&request)
            .is_ok()
    }

    pub(super) fn connected_auction_phase(&self, d: &[u8; 52], image: &PeImage<'_>) -> bool {
        let c = &self.city.auction.controller;
        if c.reference == 0 || c.active_count == 0 {
            return false;
        }
        match word(d, 4) {
            0x1e => c.record[0x7d] != 0,
            0x20 => matches!(word(&c.record, 0x74), 3..=5),
            0x1f => {
                let action = word(d, 20);
                if action > 4 {
                    return false;
                }
                if action == 4 {
                    return matches!(
                        (word(&c.record, 0x74), word(d, 24)),
                        (0, 1) | (1, 2) | (2, 3 | 4) | (3 | 4, 5)
                    );
                }
                if action == 3 {
                    return (word(&c.record, 0x58) as usize) < self.roster.manager.players.len();
                }
                if action != 0 {
                    return true;
                }
                let slot = word(d, 24) as usize;
                let Some(player) = self.roster.manager.players.get(slot) else {
                    return false;
                };
                // AI valuation may deliberately borrow; human buttons use
                // 48a6d0 with the configured original credit allowance.
                if word(&player.bytes, 0x154) == 1 {
                    return true;
                }
                let Some(account) = self.city.ledgers.players.get(slot) else {
                    return false;
                };
                let Ok(allowance) = image.at(0x541c7c, 4) else {
                    return false;
                };
                crate::construction::affordable(
                    account.cash,
                    i32::from_le_bytes(allowance.try_into().unwrap()),
                    word(d, 28) as i32 as f32,
                    false,
                )
            }
            _ => false,
        }
    }
}
