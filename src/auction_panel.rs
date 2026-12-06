//! Auction panel state: the title contents (original 413de0: the lot's
//! category and colour, the high bidder's character and name, the price) and
//! the live panel state Host publishes. The binary's `auction_panel` module
//! draws it.

pub mod map_hover;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub category: u32,
    pub category_color: u32,
    pub character: u32,
    pub actor: Vec<u8>,
    pub price: u32,
}
impl Info {
    pub fn from_session(session: &crate::session::Session<'_>) -> Result<Self, String> {
        let record = &session.world.city.auction.controller.record;
        let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let category = word(4);
        let row = session
            .world
            .categories
            .get(category as usize)
            .ok_or("Auction title category outside pool")?;
        let player = session
            .roster
            .manager
            .players
            .get(word(0x5c) as usize)
            .ok_or("Auction high bidder outside roster")?;
        Ok(Self {
            category,
            category_color: u32::from_le_bytes(row[0x94..0x98].try_into().unwrap()),
            character: u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap()),
            actor: player.bytes[0x158..0x1b8].to_vec(),
            price: word(0x6c),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapBlock {
    pub category: usize,
    pub flags: u8,
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub color: u32,
    pub owner: Option<MapOwner>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapOwner {
    pub character: u32,
    pub remaining: i32,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footprint {
    /// Inclusive seven-by-seven grid bounds: x-min, z-min, x-max, z-max.
    pub grid: [u8; 4],
    pub character: Option<u32>,
    /// What 415220's hover caption (43e0a0's related-building branch) names;
    /// `None` for a building without a linked business.
    pub caption: Option<BuildingCaption>,
}

/// The business a hovered lot building names in the shared caption.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingCaption {
    /// The proprietor's name bytes up to their terminator; `None` when the
    /// business has no proprietor (the city).
    pub proprietor: Option<Vec<u8>>,
    /// The business type's name text id (type-catalog row, offset 4).
    pub name_text_id: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maps {
    pub blocks: Vec<MapBlock>,
    pub buildings: Vec<Footprint>,
    pub tick: u32,
}

impl Maps {
    /// 415220 traverses the auctioned category's building chain and colours
    /// occupied businesses by their proprietor, with grey for unowned space.
    pub fn from_records(
        categories: &[[u8; 0x17c]; 52],
        buildings: &[[u8; crate::building_pool::RECORD_SIZE]],
        businesses: &[[u8; 0x220]],
        players: &crate::player_manager::Manager,
        info: &crate::business_pool::BusinessCatalog,
        category: u32,
        current_player: u32,
    ) -> Result<Self, String> {
        let selected = categories
            .get(category as usize)
            .ok_or("Auction map category outside pool")?;
        let word = |row: &[u8], at| u32::from_le_bytes(row[at..at + 4].try_into().unwrap());
        let blocks = categories
            .iter()
            .enumerate()
            .map(|(category, row)| {
                let owner = if row[4] == 0 || row[5] == 0 {
                    None
                } else {
                    let slot = usize::try_from(i16::from(row[5] as i8) - 1)
                        .map_err(|_| "Navigator negative owner")?;
                    let player = players
                        .players
                        .get(slot)
                        .ok_or("Auction map owner outside roster")?;
                    Some(MapOwner {
                        character: word(&player.bytes, 0x150),
                        remaining: word(row, 0x7c) as i32,
                        current: player.reference == current_player,
                    })
                };
                Ok(MapBlock {
                    category,
                    flags: row[0x90],
                    center: [
                        f32::from_bits(word(row, 0xe0)),
                        f32::from_bits(word(row, 0xe4)),
                    ],
                    size: [
                        f32::from_bits(word(row, 0xd0)),
                        f32::from_bits(word(row, 0xd4)),
                    ],
                    color: word(row, 0x94),
                    owner,
                })
            })
            .collect::<Result<_, String>>()?;
        let mut footprints = Vec::new();
        let mut reference = word(selected, 0x15c);
        while reference != 0 {
            let offset = reference
                .checked_sub(0x591318)
                .ok_or("Auction building before pool")? as usize;
            if !offset.is_multiple_of(crate::building_pool::RECORD_SIZE)
                || footprints.len() >= buildings.len()
            {
                return Err("Invalid or cyclic auction building chain".into());
            }
            let building = buildings
                .get(offset / crate::building_pool::RECORD_SIZE)
                .ok_or("Auction building outside pool")?;
            let slot = word(building, 0x1c) as i32;
            let business = if slot == -1 {
                None
            } else {
                Some(
                    businesses
                        .get(usize::try_from(slot).map_err(|_| "Negative auction business slot")?)
                        .ok_or("Auction business outside pool")?,
                )
            };
            let owner = business.map_or(0, |business| business[0xa]);
            let player = if owner == 0 {
                None
            } else {
                Some(
                    players
                        .players
                        .get(usize::from(owner) - 1)
                        .ok_or("Auction business owner outside roster")?,
                )
            };
            let character = player.map(|player| word(&player.bytes, 0x150));
            // 43e0a0 reads the type's name id and, for a proprietor, the name
            // at player+158. A type outside the catalog names nothing.
            let caption = business.and_then(|business| {
                let row = info.row(word(business, 4) as usize)?;
                Some(BuildingCaption {
                    proprietor: player.map(|player| {
                        let name = &player.bytes[0x158..0x1b8];
                        name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())].to_vec()
                    }),
                    name_text_id: u32::from_le_bytes(row[4..8].try_into().unwrap()),
                })
            });
            footprints.push(Footprint {
                grid: building[4..8].try_into().unwrap(),
                character,
                caption,
            });
            reference = word(building, 0x44);
        }
        Ok(Self {
            blocks,
            buildings: footprints,
            tick: 0,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
/// Live auction panel state that Host publishes to the frontend each frame.
pub struct Auction {
    pub controls: crate::auction_controls::State,
    pub visible: bool,
    /// 414160 disables the textureless title-right child in network mode.
    pub hidden_bid_toggle_enabled: bool,
    /// Authoritative details858 voice/AI gate published with the live panel.
    pub bid_voice_gate: bool,
    pub info: Option<crate::auction_panel::Info>,
    pub participants: Vec<crate::auction_labels::Participant>,
    pub maps: Option<Maps>,
    /// 4661d0 inputs from the controller and its retained 464f60 position.
    pub spotlights: Vec<crate::auction_spotlights::Spotlight>,
    /// 0x466160 follows the smoothed position only while +0x58 is set.
    pub floor_marker_x: Option<u32>,
}

impl Auction {
    pub fn refresh_participants(
        &mut self,
        session: &crate::session::Session<'_>,
    ) -> Result<(), String> {
        self.participants = crate::auction_labels::participants(session)?;
        let mut maps = Maps::from_records(
            &session.world.categories,
            &session.world.buildings,
            &session.world.ledgers.businesses,
            &session.roster.manager,
            &session.world.catalog.info,
            u32::from_le_bytes(
                session.world.city.auction.controller.record[4..8]
                    .try_into()
                    .unwrap(),
            ),
            session.roster.status.current_player,
        )?;
        maps.tick = session.world.clock.timing[0] & 31;
        self.maps = Some(maps);
        self.floor_marker_x =
            (crate::player_manager::word(&session.world.city.auction.controller.record, 0x58)
                != u32::MAX)
                .then_some(session.world.city.auction.presentation.selected[0]);
        self.spotlights = crate::auction_spotlights::from_record(
            &session.world.city.auction.controller.record,
            session.roster.manager.players.len(),
            session.world.clock.timing[0],
            session.world.city.auction.presentation.selected[0],
        );
        Ok(())
    }
}

/// Applies one auction presentation call from the AI offer script to the live
/// panel state (moved from the game Host, #99).
pub fn action(
    call: crate::ai_messages::offers::auction::Call,
    auction: &mut Option<Auction>,
    omitted: &mut std::collections::BTreeSet<u32>,
    tutorial_state: u8,
    actor_events: &Option<std::sync::mpsc::Sender<crate::render_requests::auction::ActorEvent>>,
    bid_gate: &std::cell::Cell<bool>,
) -> Result<u32, String> {
    use crate::ai_messages::offers::auction::Call;
    let auction = auction
        .as_mut()
        .ok_or("Auction presentation action arrived without a prepared scene")?;
    match call {
        Call::ShowPanel(0x565b9c) => {
            auction.visible = true;
            // 4140b0 resets the hidden bid-voice/AI gate on panel reopen.
            bid_gate.set(false);
            auction.bid_voice_gate = false;
            if let Some(sender) = actor_events {
                sender
                    .send(crate::render_requests::auction::ActorEvent::BidVoiceGate(
                        false,
                    ))
                    .map_err(|_| "Auction actor renderer disconnected".to_owned())?;
            }
        }
        Call::ShowPanel(0x565b94) => (), // Original top panel is part of the renderer.
        Call::ShowPanel(address @ (0x565ba4 | 0x565ba0)) => {
            omitted.insert(address);
        }
        Call::ShowPanel(address) => return Err(format!("Unmapped auction panel{address:08x}")),
        Call::ParticipantEffect { participant, kind } => {
            if let Some(sender) = actor_events {
                sender
                    .send(crate::render_requests::auction::ActorEvent::Effect { participant, kind })
                    .map_err(|_| "Auction actor renderer disconnected".to_owned())?;
            } else {
                omitted.insert(0x465980);
            }
        }
        Call::Tutorial(_) if tutorial_state == 1 => {
            return Err("Auction tutorial event needs its tutorial session".into());
        }
        Call::Tutorial(_) => (),
        Call::RefreshTurn(_) => {
            // Invalidate the old text; the host refreshes from the completed
            // controller after the simulation releases its mutable borrow.
            auction.participants.clear();
        }
        Call::WithdrawNotice(participant) => {
            if let Some(sender) = actor_events {
                sender
                    .send(crate::render_requests::auction::ActorEvent::WithdrawNotice(
                        participant,
                    ))
                    .map_err(|_| "Auction actor renderer disconnected".to_owned())?;
            } else {
                omitted.insert(0x464769);
            }
        }
    }
    Ok(0)
}

#[cfg(test)]
mod map_tests {
    use super::*;

    #[test]
    fn building_captions_name_the_business_type_and_proprietor_or_the_city() {
        let put =
            |row: &mut [u8], at, value: u32| row[at..at + 4].copy_from_slice(&value.to_le_bytes());
        let mut categories = [[0; 0x17c]; 52];
        put(
            &mut categories[7],
            0x15c,
            0x591318 + 2 * crate::building_pool::RECORD_SIZE as u32,
        );
        let mut buildings = vec![[0; crate::building_pool::RECORD_SIZE]; 3];
        // Chain: building 2 -> 1 -> 0. Building 2 has a city business, 1 a
        // business of an uncatalogued type, 0 no business.
        put(
            &mut buildings[2],
            0x44,
            0x591318 + crate::building_pool::RECORD_SIZE as u32,
        );
        put(&mut buildings[1], 0x44, 0x591318);
        put(&mut buildings[2], 0x1c, 0);
        put(&mut buildings[1], 0x1c, 1);
        put(&mut buildings[0], 0x1c, u32::MAX);
        let mut businesses = vec![[0; 0x220]; 2];
        put(&mut businesses[0], 4, 1);
        put(
            &mut businesses[1],
            4,
            crate::business_pool::BUSINESS_INFO_COUNT as u32,
        );
        let mut rows = [[0; crate::business_pool::BUSINESS_INFO_SIZE];
            crate::business_pool::BUSINESS_INFO_COUNT];
        put(&mut rows[1], 4, 412);
        let info = crate::business_pool::BusinessCatalog::from_rows(rows);
        let players = crate::player_manager::Manager {
            bytes: [0; 0x28],
            players: vec![],
        };
        let maps = Maps::from_records(&categories, &buildings, &businesses, &players, &info, 7, 1)
            .unwrap();
        assert_eq!(
            maps.buildings
                .iter()
                .map(|b| b.caption.clone())
                .collect::<Vec<_>>(),
            [
                Some(BuildingCaption {
                    proprietor: None,
                    name_text_id: 412
                }),
                None,
                None
            ]
        );
    }

    #[test]
    fn live_map_records_follow_the_lot_chain_and_business_proprietors() {
        let mut categories = [[0; 0x17c]; 52];
        for row in &mut categories {
            row[0x90] = 1;
        }
        let put =
            |row: &mut [u8], at, value: u32| row[at..at + 4].copy_from_slice(&value.to_le_bytes());
        let lot = &mut categories[7];
        lot[0x90] = 0;
        lot[4] = 1;
        lot[5] = 1;
        put(lot, 0x7c, 48);
        put(lot, 0x94, 0xff22bb44);
        for (at, value) in [(0xd0, 80f32), (0xd4, 60.), (0xe0, 120.), (0xe4, -90.)] {
            put(lot, at, value.to_bits());
        }
        put(
            lot,
            0x15c,
            0x591318 + crate::building_pool::RECORD_SIZE as u32,
        );
        let mut buildings = vec![[0; crate::building_pool::RECORD_SIZE]; 2];
        buildings[1][4..8].copy_from_slice(&[0, 2, 2, 5]);
        put(&mut buildings[1], 0x44, 0x591318);
        buildings[0][4..8].copy_from_slice(&[4, 0, 6, 1]);
        put(&mut buildings[0], 0x1c, u32::MAX);
        let mut businesses = vec![[0; 0x220]];
        businesses[0][0xa] = 1;
        put(&mut businesses[0], 4, 2);
        let mut rows = [[0; crate::business_pool::BUSINESS_INFO_SIZE];
            crate::business_pool::BUSINESS_INFO_COUNT];
        put(&mut rows[2], 4, 777);
        let info = crate::business_pool::BusinessCatalog::from_rows(rows);
        let mut player = crate::player_manager::Player {
            reference: 1,
            bytes: vec![0; 0x650],
            auxiliaries: vec![],
        };
        put(&mut player.bytes, 0x150, 3);
        player.bytes[0x158..0x15f].copy_from_slice(b"Test Pl");
        // Stale bytes after the terminator are not part of the name.
        player.bytes[0x15f] = 0;
        player.bytes[0x160..0x163].copy_from_slice(b"Old");
        let players = crate::player_manager::Manager {
            bytes: [0; 0x28],
            players: vec![player],
        };
        let maps = Maps::from_records(&categories, &buildings, &businesses, &players, &info, 7, 1)
            .unwrap();
        assert_eq!(maps.blocks.iter().filter(|b| b.flags & 1 == 0).count(), 1);
        assert_eq!(
            maps.blocks[7],
            MapBlock {
                category: 7,
                flags: 0,
                center: [120., -90.],
                size: [80., 60.],
                color: 0xff22bb44,
                owner: Some(MapOwner {
                    character: 3,
                    remaining: 48,
                    current: true
                }),
            }
        );
        assert_eq!(
            maps.buildings,
            [
                Footprint {
                    grid: [0, 2, 2, 5],
                    character: Some(3),
                    caption: Some(BuildingCaption {
                        proprietor: Some(b"Test Pl".to_vec()),
                        name_text_id: 777
                    }),
                },
                Footprint {
                    grid: [4, 0, 6, 1],
                    character: None,
                    caption: None,
                }
            ]
        );
        // Utilities have no category building chain, even if the city has buildings.
        assert!(
            Maps::from_records(&categories, &buildings, &businesses, &players, &info, 8, 1)
                .unwrap()
                .buildings
                .is_empty()
        );
        put(&mut buildings[0], 0x44, 0x591318);
        assert!(
            Maps::from_records(&categories, &buildings, &businesses, &players, &info, 7, 1)
                .unwrap_err()
                .contains("cyclic")
        );
    }
}
