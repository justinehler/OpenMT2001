//! Check peer-controlled references before any consumer stores or callbacks.
//! Do not rerun UI/AI placement, quoting or refurbishment admission here.
use super::{Command, Runtime};
use crate::{network::commands::Request, pe::PeImage, player_manager::word};

impl Runtime<'_> {
    pub(super) fn connected_command(&self, command: &Command, image: &PeImage<'_>) -> bool {
        let owner_exists =
            |owner: u32| owner != 0 && owner as usize <= self.roster.manager.players.len();
        let owner_or_city = |owner: u8| owner == 0 || owner_exists(u32::from(owner));
        let building = |id: u32| self.city.buildings.get(id as usize);
        let business = |id: u32| self.city.ledgers.businesses.get(id as usize);
        let category = |b: &[u8; 0x394]| {
            word(b, 0x40)
                .checked_sub(0x617628)
                .filter(|offset| offset.is_multiple_of(380))
                .and_then(|offset| self.city.categories.get(offset as usize / 380))
        };
        // Admission checks ownership and producer policy. At delayed apply the
        // native consumers use the current rows, including changed owners and
        // same-kind conversions. Only check storage they will actually access.
        match command {
            Command::OutcomeNotice { player, reason } => {
                (*player == -1 && *reason == 2)
                    || (*player >= 0 && (*player as usize) < self.roster.manager.players.len())
            }
            Command::Eliminate { slot } => *slot < self.roster.manager.players.len(),
            Command::Demolish(c) => {
                (0..52).contains(&c.category)
                    && c.amount.is_finite()
                    && building(u32::from(c.building)).is_some_and(|b| {
                        word(b, 0x1c) == u32::MAX
                            || business(word(b, 0x1c)).is_some_and(|b| owner_or_city(b[0xa]))
                    })
            }
            Command::Open(c) => {
                owner_exists(c.owner)
                    && Request::business_open(0, c).validate().is_ok()
                    && building(c.building).is_some_and(|b| {
                        category(b).is_some()
                            && (word(b, 0x1c) == u32::MAX || business(word(b, 0x1c)).is_some())
                    })
            }
            Command::Convert(c) => {
                owner_exists(c.owner)
                    && Request::conversion(0, c).validate().is_ok()
                    && building(c.building).is_some_and(|b| {
                        category(b).is_some()
                            && (word(b, 0x1c) == u32::MAX || business(word(b, 0x1c)).is_some())
                    })
            }
            Command::SellBusiness(c) => business(c.business).is_some_and(|b| {
                owner_or_city(b[0xa])
                    && building(u32::from(u16::from_le_bytes([b[8], b[9]]))).is_some()
                    && word(b, 4) < 45
            }),
            Command::Takeover(c) => building(c.building).is_some_and(|b| {
                // 451264 returns before resolving the landlord for an empty
                // building, or before resolving the business for city land.
                word(b, 0x1c) == u32::MAX
                    || category(b).is_some_and(|category| {
                        category[5] == 0
                            || (owner_or_city(category[5])
                                && business(word(b, 0x1c)).is_some_and(|b| {
                                    owner_or_city(b[0xa])
                                        && building(u32::from(u16::from_le_bytes([b[8], b[9]])))
                                            .is_some()
                                        && word(b, 4) < 45
                                }))
                    })
            }),
            Command::Terms(c) => {
                business(c.business_index).is_some()
                    && c.terms.rent.is_finite()
                    && c.terms.prices.iter().all(|price| price.is_finite())
            }
            Command::PropertyTransfer {
                category, owner, ..
            } => (0..52).contains(category) && (*owner == 0 || owner_exists(u32::from(*owner))),
            Command::Auction { descriptor: d } => match word(d, 4) {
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
            },
            Command::EventCard(c) => {
                if !owner_exists(c.player.wrapping_add(1))
                    || c.card >= crate::event_cards::COUNT as u32
                {
                    return false;
                }
                let Ok(row) = crate::event_cards::lifecycle::card(image, c.card) else {
                    return false;
                };
                if row.effect() != 6 {
                    return true;
                }
                match row.operand() as u32 {
                    0 => self
                        .city
                        .ledgers
                        .businesses
                        .get(c.target as usize)
                        .is_some(),
                    1 | 5 | 6 | 7 => (0..52).contains(&c.target),
                    subtype @ (2 | 3 | 4 | 8) => {
                        building(c.target as u32).is_some_and(|b| {
                            let id = word(b, 0x1c);
                            id == u32::MAX
                                || business(id).is_some_and(|b| {
                                    // Promotion only writes its modifiers. Stock
                                    // and takeover also dereference the catalog,
                                    // and restock/takeover resolve a linked building.
                                    subtype == 2
                                        || (word(b, 4) < 45
                                            && (subtype == 4
                                                || building(u32::from(u16::from_le_bytes([
                                                    b[8], b[9],
                                                ])))
                                                .is_some())
                                            && (subtype == 4 || owner_or_city(b[0xa])))
                                })
                        })
                    }
                    _ => false,
                }
            }
            // Construction keeps its existing admission.
            _ => true,
        }
    }

    pub(super) fn connected_auction_phase(&self, d: &[u8; 52]) -> bool {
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
                    // progress::update is the sole phase producer: opening
                    // 0->1->2; a winner 2->3 or no-sale/tied passes 2->4;
                    // result timeouts 3/4->5, followed by delayed kind 32.
                    return matches!(
                        (word(&c.record, 0x74), word(d, 24)),
                        (0, 1) | (1, 2) | (2, 3 | 4) | (3 | 4, 5)
                    );
                }
                if action == 3 {
                    return (word(&c.record, 0x58) as usize) < self.roster.manager.players.len();
                }
                // The UI checks affordability before submission. Cash may
                // change while the command is in transit; native apply accepts
                // the retained signed amount and rotates the turn regardless.
                true
            }
            _ => false,
        }
    }
}
