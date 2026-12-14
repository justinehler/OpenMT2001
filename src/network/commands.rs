//! Bounded remote command qualification (0x450490 -> 0x451720 -> 0x450a30).
//!
//! Kinds below are hexadecimal. A **bound participant** is the peer bound to
//! the acting human's compact gameplay row; only the **current authority** may
//! act for an AI row. Authority-only permissions follow promotion during host
//! migration, not the original host's peer number. No command request may act
//! for an arbitrary human row merely because it comes from the authority.
//!
//! Ordinary payloads exclude the common 20-byte native header (kind +4,
//! size +8, Total due +12, delayed byte +16). **Auction envelope** means a
//! complete 52-byte descriptor plus a separate u32 announcement delay (56 bytes);
//! its delayed flag is retained. Kind 16 has two distinct qualified schemas.
//!
//! | Kind / family | Qualified payload | Who may submit / limits | Original reference |
//! |---|---|---|---|
//! | 09 player status / result | player i32, status u32 (8 bytes) | Authority only: bankrupt 0, weakest link 1, objective winner 2, departed/quit 3, last survivor 4; tie is player -1, status 2, owner 0 | 0x489500; producers 0x4895b0, 0x4899e0, 0x489df0, 0x450670, 0x4896e0 |
//! | 0a player removal | zero-based player u32 (4 bytes) | Authority only; follows the player's status | 0x48cc50; removal 0x48ca40 |
//! | 0f construction | category/rectangle/height, variation/business/kind, quality/owner, quote components (`construction::Command::packet`, 40 bytes) | Bound participant, or authority for AI; retained quote, authority admits occupancy | 0x4517f2; consumer 0x450ffe |
//! | 10 demolition | category i8, padding u8, building u16, amount f32 (8 bytes) | Bound participant, or authority for AI; linked business owner (building owner if unlinked), not landlord; retained quote | 0x48ad20; consumer 0x451458 |
//! | 11 business open | kind/building/owner u32, stock_argument u8, `padding[3]` (16 bytes) | Bound building owner, or authority for AI refurbishment of its own linked business; authority alone generates pending-world completions, including remote humans' buildings | 0x48ad80; consumer 0x45110e..0x451263 |
//! | 12 conversion | kind/building/owner u32 (12 bytes) | Bound participant, or authority for AI; linked business owner | 0x48adf0 |
//! | 13 business sale | business u32, zero-based player u8, `padding[3]` (8 bytes) | Bound business owner, or authority for AI | 0x48ae60; consumer 0x451366 |
//! | 15 takeover | building u32 (4 bytes) | Bound category landlord as buyer, or authority for AI | 0x445300; consumer 0x451264 |
//! | 16 property transfer (short) | amount i32, category i16, new owner u8 (7 bytes) | Bound new owner, or authority for AI | 0x450a30, case 16 |
//! | 16 property transfer (auction) | Auction envelope | Authority only, request owner 0 | 0x451720 / 0x450a30 |
//! | 18 business terms | business u32, stock `i16[6]`, prices `f32[6]`, rent f32 (44 bytes) | Bound business owner, or authority for AI | 0x461c40 |
//! | 19 building rights | Auction envelope | Authority control with owner 0; otherwise bound category landlord, or authority for AI, requesting for its own row in delayed +25 form | 0x4050d0 / 0x445cc0; 0x450a30, case 0x19 |
//! | 1a event card | card u32, zero-based player u32, target i32 (12 bytes) | Bound participant, or authority for AI; validated card/target | 0x41bc90; AI evaluation 0x470b80 |
//! | 1d auction / offer admission | Auction envelope | Authority control with owner 0; otherwise bound accepting owner, or authority for AI, acting for its own row (bidder word names proposer) | 0x48b350, choice 0; admission 0x465330 |
//! | 1e announcement / 20 closure | Auction envelope, delayed flag set | Authority only, request owner 0 | 0x451720 / 0x4644e0 |
//! | 1f bid 0 / pass 1 / withdraw 2 | Auction envelope, immediate, no additional delay; action/participant/amount words | Bound participant, or authority for AI; authority may also withdraw (action 2) a disconnected human | 0x464610; departure withdrawal 0x464f60 |
//! | 1f control actions 3..4 | Auction envelope, immediate, no additional delay | Authority only, request owner 0 | 0x464610 |
//! | 27..2a auction notifications | Addressed 48-byte inbox descriptor padded to an auction envelope, immediate, no additional delay | Authority only, request owner 0 | 0x451720 / 0x450a30 |
//! | Player messages (signed kind >= 21) | `player_messages::Packet` (48 bytes), sender/recipient/kind/args | Any admitted peer, but a client's sender must be its bound human row; clients send to authority, which routes locally, broadcasts, or forwards only to the recipient's peer | 0x48cab0 / 0x451720 / 0x4e2590 / 0x450a30 |
//! | Category-ready | Internal runtime event, no remote request decoder | Allowed in the connected queue; generated locally by the property/auction lifecycle | 0x450a30 |
//! | Qualified command request kinds (complete) | Ordinary: 09, 0a, 0f..13, 15, 16, 18, 1a; auction envelope: 16, 19, 1d..20, 27..2a | Schema and acting-row checks below apply before admission | 0x451720 / 0x450a30 |
//! | Other command kinds / schemas | No qualified decoder | Unsupported as command requests; other live command variants are refused by the connected queue drain | 0x450a30 |
//!
//! The kind-08 tick ceiling is separate authority-only connection control
//! (`Message::CommandDeadline`), not a queued command request (0x481680).
//! Migration is an ordered authority transition, not another qualified command
//! kind. The queue drain in `session::tick` permits the gameplay variants above,
//! including `OutcomeNotice`, `Eliminate`, and local `CategoryReady`.
//!
//! Player messages use a separate envelope, so their signed-kind >= 0x21 rule
//! does not qualify those kinds as ordinary command requests. Property offers
//! use kinds 0x22/0x23 and replies 0x24/0x26; the authority's broadcaster turns a
//! city offer into kind 0x1d or 0x16. Auction notifications can also use the
//! player-message path. These transport rules do not establish full gameplay
//! coverage for every inbox kind. The submitting gameplay caller still owns its
//! original quote/offer policy; a wire owner is never authority.
mod auction;
mod quotes;
pub use quotes::Quotes;

/// Player messages one `poll` takes before the city must route them.
const RECEIVED_MESSAGES: usize = 64;

/// Literal passed to the returning native warning dialog (0x450a30).
pub const LATE_MESSAGE: u32 = 0x539efc;

use super::{Connection, Error, Message, Owner, Result, SLOTS, SessionBinding, Transfer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Monotonic per gameplay peer, independent of the transport sequence.
    pub serial: u64,
    /// Original one-based compact gameplay owner, never a lobby row/token.
    pub owner: u8,
    pub kind: u32,
    pub payload: Vec<u8>,
}
/// Status 3 of kind 9: the player's connection ended (0x450670).
pub const DEPARTED: u32 = 3;
/// The statuses the authority sends: bankrupt 0 (0x4895b0), weakest link 1
/// (0x4899e0), objective winner 2 (0x489df0), departed 3 (0x450670) and last
/// survivor 4 (0x4896e0). The presenter 0x48b560 shows each one.
pub const STATUSES: std::ops::RangeInclusive<u32> = 0..=4;
/// Status 2 of kind 9 for a tie. 0x489df0 resolves equal best excess (or a
/// single reached row that is inactive) to winner -1 and still sends it; its
/// participant word is an i32, so -1 crosses the network like any winner.
pub const TIE: i32 = -1;
impl Request {
    /// Kind 9 status `(participant, status)` (0x489500, 28 native bytes). The
    /// owner is the participant's compact owner, or 0 for a tie.
    pub fn player_status(serial: u64, participant: i32, status: u32) -> Self {
        let mut payload = participant.to_le_bytes().to_vec();
        payload.extend_from_slice(&status.to_le_bytes());
        Self {
            serial,
            owner: (participant as u8).wrapping_add(1),
            kind: 0x09,
            payload,
        }
    }
    pub fn player_status_payload(&self) -> Result<(i32, u32)> {
        if self.kind != 0x09 || self.payload.len() != 8 {
            return Err(Error::Unsupported);
        }
        let participant = crate::player_manager::word(&self.payload, 0) as i32;
        let status = crate::player_manager::word(&self.payload, 4);
        let named = (0..SLOTS as i32).contains(&participant)
            && i32::from(self.owner) == participant + 1
            && STATUSES.contains(&status);
        if !named && !self.is_tie() {
            return Err(Error::Row);
        }
        Ok((participant, status))
    }
    /// A kind 9 objective result with no winner (see `TIE`).
    fn is_tie(&self) -> bool {
        self.kind == 0x09
            && self.owner == 0
            && self.payload == [TIE.to_le_bytes(), 2u32.to_le_bytes()].concat()
    }
    /// The compact owner row a non-auction request acts for is admitted. A
    /// tie names no player.
    fn owner_admitted(&self, owners: &[Option<u8>]) -> bool {
        self.is_tie()
            || owners
                .get(usize::from(self.owner).wrapping_sub(1))
                .is_some()
    }
    /// Kind 10 removal of one player (0x48cc50, 24 native bytes).
    pub fn player_removal(serial: u64, player: u8) -> Self {
        Self {
            serial,
            owner: player.wrapping_add(1),
            kind: 0x0a,
            payload: u32::from(player).to_le_bytes().to_vec(),
        }
    }
    pub fn player_removal_payload(&self) -> Result<usize> {
        if self.kind != 0x0a || self.payload.len() != 4 {
            return Err(Error::Unsupported);
        }
        let player = crate::player_manager::word(&self.payload, 0);
        if player >= SLOTS as u32 || u32::from(self.owner) != player + 1 {
            return Err(Error::Row);
        }
        Ok(player as usize)
    }
    pub fn demolition(serial: u64, owner: u8, command: &crate::demolition::Command) -> Self {
        Self {
            serial,
            owner,
            kind: 0x10,
            payload: command.packet()[20..].to_vec(),
        }
    }
    pub fn demolition_payload(&self) -> Result<crate::demolition::Command> {
        if self.kind != 0x10 || self.payload.len() != 8 {
            return Err(Error::Unsupported);
        }
        let mut packet = [0; 28];
        packet[4..8].copy_from_slice(&0x10u32.to_le_bytes());
        packet[20..].copy_from_slice(&self.payload);
        let command = crate::demolition::Command::from_packet(&packet).map_err(|_| Error::Row)?;
        if !(0..52).contains(&command.category)
            || !(1..=6).contains(&self.owner)
            || !command.amount.is_finite()
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn business_open(serial: u64, command: &crate::business_open::Command) -> Self {
        let mut packet = [0; 36];
        command.write_packet(&mut packet);
        Self {
            serial,
            owner: command.owner as u8,
            kind: 0x11,
            payload: packet[20..].to_vec(),
        }
    }
    pub fn business_open_payload(&self) -> Result<crate::business_open::Command> {
        if self.kind != 0x11 || self.payload.len() != 16 {
            return Err(Error::Unsupported);
        }
        let mut packet = [0; 36];
        packet[4..8].copy_from_slice(&0x11u32.to_le_bytes());
        packet[20..].copy_from_slice(&self.payload);
        let command =
            crate::business_open::Command::from_packet(&packet).map_err(|_| Error::Row)?;
        if command.kind >= 45
            || !(1..=6).contains(&command.owner)
            || command.owner != u32::from(self.owner)
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn conversion(serial: u64, command: &crate::business_conversion::Command) -> Self {
        let mut packet = [0; 32];
        command.write_packet(&mut packet);
        Self {
            serial,
            owner: command.owner as u8,
            kind: 0x12,
            payload: packet[20..].to_vec(),
        }
    }
    pub fn conversion_payload(&self) -> Result<crate::business_conversion::Command> {
        if self.kind != 0x12 || self.payload.len() != 12 {
            return Err(Error::Unsupported);
        }
        let command = crate::business_conversion::Command {
            kind: crate::player_manager::word(&self.payload, 0),
            building: crate::player_manager::word(&self.payload, 4),
            owner: crate::player_manager::word(&self.payload, 8),
        };
        if command.kind >= 45
            || !(1..=6).contains(&self.owner)
            || command.owner != u32::from(self.owner)
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn business_sale(serial: u64, command: &crate::business_sale::Command) -> Self {
        let mut packet = [0; 28];
        command.write_packet(&mut packet);
        Self {
            serial,
            owner: command.player.wrapping_add(1),
            kind: 0x13,
            payload: packet[20..].to_vec(),
        }
    }
    pub fn business_sale_payload(&self) -> Result<crate::business_sale::Command> {
        if self.kind != 0x13 || self.payload.len() != 8 {
            return Err(Error::Unsupported);
        }
        let command = crate::business_sale::Command {
            business: crate::player_manager::word(&self.payload, 0),
            player: self.payload[4],
        };
        if !(1..=6).contains(&self.owner) || command.player != self.owner - 1 {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn takeover(serial: u64, owner: u8, command: &crate::business_takeover::Command) -> Self {
        let mut packet = [0; 24];
        command.write_packet(&mut packet);
        Self {
            serial,
            owner,
            kind: 0x15,
            payload: packet[20..].to_vec(),
        }
    }
    pub fn takeover_payload(&self) -> Result<crate::business_takeover::Command> {
        if self.kind != 0x15 || self.payload.len() != 4 {
            return Err(Error::Unsupported);
        }
        if !(1..=6).contains(&self.owner) {
            return Err(Error::Row);
        }
        Ok(crate::business_takeover::Command {
            building: crate::player_manager::word(&self.payload, 0),
        })
    }
    pub fn terms(serial: u64, owner: u8, command: &crate::economy::PendingBusinessTerms) -> Self {
        let mut payload = command.business_index.to_le_bytes().to_vec();
        for value in command.terms.stock_targets {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        for value in command.terms.prices {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        payload.extend_from_slice(&command.terms.rent.to_le_bytes());
        Self {
            serial,
            owner,
            kind: 0x18,
            payload,
        }
    }
    pub fn terms_payload(&self) -> Result<crate::economy::PendingBusinessTerms> {
        if self.kind != 0x18 || self.payload.len() != 44 {
            return Err(Error::Unsupported);
        }
        let command = crate::economy::PendingBusinessTerms {
            business_index: crate::player_manager::word(&self.payload, 0),
            terms: crate::economy::BusinessTerms {
                stock_targets: std::array::from_fn(|i| {
                    i16::from_le_bytes([self.payload[4 + i * 2], self.payload[5 + i * 2]])
                }),
                prices: std::array::from_fn(|i| {
                    f32::from_bits(crate::player_manager::word(&self.payload, 16 + i * 4))
                }),
                rent: f32::from_bits(crate::player_manager::word(&self.payload, 40)),
            },
        };
        if !(1..=6).contains(&self.owner)
            || !command.terms.rent.is_finite()
            || command.terms.prices.iter().any(|price| !price.is_finite())
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn construction(serial: u64, command: &crate::construction::Command) -> Self {
        Self {
            serial,
            owner: command.owner as u8,
            kind: 0x0f,
            payload: command.packet()[20..].to_vec(),
        }
    }
    pub fn event_card(serial: u64, command: &crate::event_cards::lifecycle::Command) -> Self {
        let payload = [command.card, command.player, command.target as u32]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        Self {
            serial,
            owner: command.player.wrapping_add(1) as u8,
            kind: 0x1a,
            payload,
        }
    }
    pub fn event_card_payload(&self) -> Result<crate::event_cards::lifecycle::Command> {
        if self.kind != 0x1a || self.payload.len() != 12 {
            return Err(Error::Unsupported);
        }
        let command = crate::event_cards::lifecycle::Command {
            card: crate::player_manager::word(&self.payload, 0),
            player: crate::player_manager::word(&self.payload, 4),
            target: crate::player_manager::word(&self.payload, 8) as i32,
        };
        // 41bc90 submits only a validated target, never the -1 sentinel.
        // Category/building/business targets all fit the native 600-row pools.
        if command.card >= crate::event_cards::COUNT as u32
            || !(1..=6).contains(&self.owner)
            || command.player != u32::from(self.owner - 1)
            || !(0..crate::building_pool::COUNT as i32).contains(&command.target)
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub fn construction_payload(&self) -> Result<crate::construction::Command> {
        if self.kind != 0x0f || self.payload.len() != 40 {
            return Err(Error::Unsupported);
        }
        let mut packet = [0; 60];
        packet[4..8].copy_from_slice(&0x0fu32.to_le_bytes());
        packet[20..].copy_from_slice(&self.payload);
        let command = crate::construction::Command::from_packet(&packet).map_err(|_| Error::Row)?;
        if !(0..52).contains(&command.category)
            || !(1..=6).contains(&self.owner)
            || command.owner as u8 != self.owner
            || !crate::building_pool::can_place(&[0; 49], command.rectangle.map(i32::from))
            || command.height < 0
            || command.kind >= 3
            || command.business >= 45
            || !(0..3).contains(&command.quality)
            || command.components.iter().any(|value| !value.is_finite())
        {
            return Err(Error::Row);
        }
        Ok(command)
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.is_auction() {
            return self.auction_payload().map(|_| ());
        }
        match self.kind {
            0x09 => self.player_status_payload().map(|_| ()),
            0x0a => self.player_removal_payload().map(|_| ()),
            0x0f => self.construction_payload().map(|_| ()),
            0x10 => self.demolition_payload().map(|_| ()),
            0x11 => self.business_open_payload().map(|_| ()),
            0x12 => self.conversion_payload().map(|_| ()),
            0x13 => self.business_sale_payload().map(|_| ()),
            0x15 => self.takeover_payload().map(|_| ()),
            0x18 => self.terms_payload().map(|_| ()),
            0x1a => self.event_card_payload().map(|_| ()),
            0x16 => self.transfer_payload().map(|_| ()),
            _ => Err(Error::Unsupported),
        }
    }
    pub fn transfer(serial: u64, transfer: Transfer) -> Self {
        let mut payload = transfer.amount.to_le_bytes().to_vec();
        payload.extend_from_slice(&i16::from(transfer.category).to_le_bytes());
        payload.push(transfer.owner);
        Self {
            serial,
            owner: transfer.owner,
            kind: 0x16,
            payload,
        }
    }
    pub fn transfer_payload(&self) -> Result<Transfer> {
        if self.kind != 0x16 || self.payload.len() != 7 {
            return Err(Error::Unsupported);
        }
        let amount =
            i32::from_le_bytes(self.payload[..4].try_into().map_err(|_| Error::Truncated)?);
        let category = i16::from_le_bytes(
            self.payload[4..6]
                .try_into()
                .map_err(|_| Error::Truncated)?,
        );
        if !(0..52).contains(&category)
            || !(1..=6).contains(&self.owner)
            || self.payload[6] != self.owner
        {
            return Err(Error::Row);
        }
        Ok(Transfer {
            category: category as u8,
            owner: self.owner,
            amount,
            due: 0,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub order: u64,
    pub due: u32,
    pub request: Request,
}
/// Minted by the worker after Owner::receive admits the ordered frame. It can
/// only be consumed against the same completed world and adopted connection.
#[derive(Debug)]
pub struct Ingress {
    pub(super) binding: SessionBinding,
    pub(super) connection: Connection,
    pub(super) message: Message,
}
/// One item of the worker's ordered gameplay channel.
#[derive(Debug)]
pub enum Gameplay {
    /// Validated standby tail, queued as a client before the promotion marker.
    Adopted {
        binding: SessionBinding,
        commit: Commit,
    },
    Authority {
        binding: SessionBinding,
        slot: u8,
    },
    Ceiling {
        binding: SessionBinding,
        tick: u32,
    },
    Frame(Box<Ingress>),
    /// Every old-authority frame precedes this role transition. Include all
    /// known departures so the new authority cannot grant past their removal.
    Promoted {
        binding: SessionBinding,
        departed: [bool; SLOTS],
    },
    /// The connection ended. Every complete frame it delivered precedes this,
    /// as 0x4e2740 drains the receive FIFO before its disconnect table.
    Lost {
        binding: SessionBinding,
        connection: Connection,
    },
    /// Authority only: a reconnecting player or read-only spectator was admitted
    /// during play and awaits a clean tick-boundary deterministic world snapshot.
    SnapshotNeeded {
        binding: SessionBinding,
        connection: Connection,
    },
}

/// Read-only target records borrowed from the actual Session, including when
/// AI dispatch already holds the mutable category and business fields separately.
#[derive(Clone, Copy)]
pub struct Targets<'a> {
    pub buildings: &'a [[u8; 0x394]],
    pub businesses: &'a [[u8; 0x220]],
    /// Copied from the live categories before borrowing their mutable occupancy.
    pub category_owners: [u8; 52],
    /// Set where remote requests are admitted, to check the amounts they carry.
    pub quotes: Option<Quotes<'a>>,
}
impl Default for Targets<'_> {
    fn default() -> Self {
        Self {
            buildings: &[],
            businesses: &[],
            category_owners: [0; 52],
            quotes: None,
        }
    }
}
impl<'a> Targets<'a> {
    pub fn new(
        buildings: &'a [[u8; 0x394]],
        businesses: &'a [[u8; 0x220]],
        categories: &[[u8; 0x17c]; 52],
    ) -> Self {
        Self {
            buildings,
            businesses,
            category_owners: categories.map(|row| row[5]),
            quotes: None,
        }
    }
    fn business(&self, id: u32) -> Result<&[u8; 0x220]> {
        let row = self.businesses.get(id as usize).ok_or(Error::Row)?;
        if row[0x21c] == 0 {
            return Err(Error::Row);
        }
        let building_id = u32::from(u16::from_le_bytes([row[8], row[9]]));
        let building = self.building(building_id)?;
        if crate::player_manager::word(building, 0x14) != 4
            || crate::player_manager::word(building, 0x1c) != id
        {
            return Err(Error::Row);
        }
        Ok(row)
    }
    fn linked_business(&self, building: u32) -> Result<&[u8; 0x220]> {
        let row = self.building(building)?;
        let business = self.business(crate::player_manager::word(row, 0x1c))?;
        if u32::from(u16::from_le_bytes([business[8], business[9]])) != building {
            return Err(Error::Row);
        }
        Ok(business)
    }
    fn takeover_owner(&self, command: &crate::business_takeover::Command) -> Result<u8> {
        let row = self.building(command.building)?;
        let business = self.linked_business(command.building)?;
        // 451264 derives the buyer from the category landlord, not either
        // building/business owner and not a sender field in the native payload.
        let offset = crate::player_manager::word(row, 0x40)
            .checked_sub(0x617628)
            .ok_or(Error::Row)?;
        if !offset.is_multiple_of(380) {
            return Err(Error::Row);
        }
        let owner = *self
            .category_owners
            .get(offset as usize / 380)
            .ok_or(Error::Row)?;
        if !(1..=6).contains(&owner) || business[0xa] == owner {
            return Err(Error::Row);
        }
        Ok(owner)
    }
    fn building(&self, id: u32) -> Result<&[u8; 0x394]> {
        let row = self.buildings.get(id as usize).ok_or(Error::Row)?;
        if row[0x3f] == 0 || crate::player_manager::word(row, 0) != id {
            return Err(Error::Row);
        }
        Ok(row)
    }
    fn demolition_owner(&self, command: &crate::demolition::Command) -> Result<u8> {
        let row = self.building(u32::from(command.building))?;
        let category = crate::player_manager::word(row, 0x40);
        if command.category < 0
            || category != 0x617628 + command.category as u32 * 380
            || crate::player_manager::word(row, 0x14) != 4
        {
            return Err(Error::Row);
        }
        // 451458 debits the linked business owner, not the category landlord.
        let business = crate::player_manager::word(row, 0x1c);
        if business == u32::MAX {
            return Ok(row[0x2d]);
        }
        let business = self.businesses.get(business as usize).ok_or(Error::Row)?;
        if business[0x21c] == 0 {
            return Err(Error::Row);
        }
        Ok(business[0xa])
    }
    /// An authorized request whose target no longer matches it: the business
    /// changed hands or closed, the building was removed or rebuilt, the
    /// category's landlord changed. An honest peer meets this when another
    /// commit lands in the 25-tick window between its request and admission.
    /// Building rights are the exception: 0x451720 routes kind 25 through its
    /// default arm and 0x450a30 case 25 starts the wait without testing the
    /// landlord, so a raced request still applies on every peer, clearing the
    /// requester's pending +0x6d like any other.
    fn stale(&self, request: &Request, refurbishment: bool) -> bool {
        request.kind != 0x19 && self.check(request, refurbishment).is_err()
    }
    /// An amount no honest peer can have sent. `owners` names the rows that
    /// have a human behind them.
    fn dishonest(&self, request: &Request, owners: &[Option<u8>]) -> Result<bool> {
        let Some(quotes) = &self.quotes else {
            return Ok(false);
        };
        let honest = match request.kind {
            0x0f => quotes.construction(&request.construction_payload()?),
            0x10 => quotes.demolition(&request.demolition_payload()?, self.buildings),
            0x18 => quotes.terms(&request.terms_payload()?, self.businesses),
            // Only the authority's broadcaster transfers property directly.
            0x16 if !request.is_auction() => false,
            0x1d if request.is_auction() && request.owner != 0 => {
                let (descriptor, additional) = request.auction_payload()?;
                let bidder = crate::player_manager::word(&descriptor, 24) as usize;
                let human = matches!(owners.get(bidder), Some(Some(_)));
                quotes.acceptance(&descriptor, additional, human)
            }
            _ => true,
        };
        if !honest {
            eprintln!(
                "[multiplayer] Dropped command {} for player {}: its amount matches no quote.",
                request.serial, request.owner
            );
        }
        Ok(!honest)
    }
    /// A city or owner offer (kinds 34 and 35) whose amount the property panel
    /// cannot send. Other messages, and bad categories, are left to routing.
    fn dishonest_offer(&self, packet: &crate::player_messages::Packet) -> bool {
        let Some(quotes) = &self.quotes else {
            return false;
        };
        let kind = crate::player_manager::word(packet, 4);
        let category = crate::player_manager::word(packet, 0x18);
        let amount = crate::player_manager::word(packet, 0x1c) as i32;
        let dishonest = matches!(kind, 0x22 | 0x23)
            && category < 52
            && !quotes.offer(category, amount, kind == 0x22);
        if dishonest {
            eprintln!(
                "[multiplayer] Dropped an offer from player {}: its amount is not one the panel sends.",
                u32::from(packet[0x14]) + 1
            );
        }
        dishonest
    }
    fn check(&self, request: &Request, refurbishment: bool) -> Result<()> {
        match request.kind {
            0x10 => {
                if self.demolition_owner(&request.demolition_payload()?)? != request.owner {
                    return Err(Error::Peer);
                }
            }
            0x11 => {
                let command = request.business_open_payload()?;
                let row = self.building(command.building)?;
                // Completion/AI opening acts for the building's gameplay owner.
                if row[0x2d] != request.owner {
                    return Err(Error::Peer);
                }
                if crate::player_manager::word(row, 0x14) != 4 {
                    return Err(Error::Row);
                }
                if crate::player_manager::word(row, 0x1c) != u32::MAX {
                    // 469bf0 action 6 uses kind 17 with stock_argument=0.
                    // 463560 removes the old business only at delayed apply.
                    // Pending-world completions still require an empty building.
                    if !refurbishment || command.stock_argument != 0 {
                        return Err(Error::Row);
                    }
                    if self.linked_business(command.building)?[0xa] != request.owner {
                        return Err(Error::Peer);
                    }
                }
            }
            0x12 => {
                let command = request.conversion_payload()?;
                let business = self.linked_business(command.building)?;
                if business[0xa] != request.owner {
                    return Err(Error::Peer);
                }
                // A prior conversion may already have selected this kind by
                // admission. 0x450a30 still charges and reopens it. The live
                // building link and current owner must continue to match.
            }
            0x13 => {
                let command = request.business_sale_payload()?;
                if self.business(command.business)?[0xa] != request.owner {
                    return Err(Error::Peer);
                }
            }
            0x15 => {
                if self.takeover_owner(&request.takeover_payload()?)? != request.owner {
                    return Err(Error::Peer);
                }
            }
            0x18 => {
                let command = request.terms_payload()?;
                if self.business(command.business_index)?[0xa] != request.owner {
                    return Err(Error::Peer);
                }
            }
            // A landlord may request building rights only for its own row.
            0x19 if request.owner != 0 => {
                let (descriptor, _) = request.auction_payload()?;
                let category = crate::player_manager::word(&descriptor, 20) as usize;
                if self.category_owners.get(category) != Some(&request.owner) {
                    return Err(Error::Peer);
                }
            }
            _ => (),
        }
        Ok(())
    }
}

/// Simulation-thread command adapter. All simulation storage is borrowed from
/// the actual Session; this object owns neither a shadow queue nor a clock.
pub struct Adapter {
    /// Receive-time prefix awaiting the Session's live consumer, never timed
    /// work in either clock domain. Local producers can emit a whole batch.
    #[cfg(feature = "lua4")]
    ready: std::collections::VecDeque<crate::live_commands::Command>,
    /// The native dispatcher blocks receipt until this warning is acknowledged.
    pub late_notice: super::synchronization::sample::Dialogs,
    binding: SessionBinding,
    host: bool,
    spectator: bool,
    promotion: bool,
    local_peer: u8,
    authority: u8,
    owners: Vec<Option<u8>>,
    next_request: u64,
    requests: [Option<u64>; SLOTS],
    next_commit: u64,
    next_enqueued: u64,
    deadline: u32,
    inherited_deadline: Option<u32>,
    pending_local: std::collections::VecDeque<(Request, bool)>,
    received_messages: std::collections::VecDeque<crate::player_messages::Packet>,
    /// Peers whose connection ended; each is removed once.
    departed: [bool; SLOTS],
    /// Tick when each disconnected peer was first observed for reconnect grace.
    departed_tick: [Option<u32>; SLOTS],
    /// How many ticks to hold a disconnected player's seat before eliminating it.
    /// Zero preserves immediate elimination on departure.
    reconnect_grace_ticks: u32,
    /// Departed peers whose players still await their status and removal.
    departures: std::collections::VecDeque<u8>,
    /// Reconnecting players or spectators awaiting a clean-tick world snapshot.
    pending_snapshots: std::collections::VecDeque<Connection>,
    #[cfg(feature = "lua4")]
    pending_departure: Option<PendingDeparture>,
    /// This peer's own requests the authority dropped, whose producers' local
    /// pending flags still await release (`release_dropped`).
    dropped: std::collections::VecDeque<Request>,
}
/// How long a production host holds a disconnected player's seat before
/// eliminating them, so they can reconnect mid-match: 60 seconds of 25 Hz
/// logic ticks.
pub const RECONNECT_GRACE_TICKS: u32 = 25 * 60;
/// Retain both commit identities and the publication cursor across errors.
/// A locally enqueued command must only be published again, never enqueued twice.
#[cfg(feature = "lua4")]
struct PendingDeparture {
    commits: [Commit; 2],
    published: usize,
    enqueued: bool,
}
impl Adapter {
    pub fn new(
        binding: SessionBinding,
        host: bool,
        local_peer: u8,
        owners: Vec<Option<u8>>,
    ) -> Result<Self> {
        let authority = 0;
        if owners.is_empty()
            || owners.len() > SLOTS
            || owners.first() != Some(&Some(authority))
            || local_peer as usize >= SLOTS
            || host != (local_peer == authority)
        {
            return Err(Error::Row);
        }
        let mut seen = [false; SLOTS];
        for peer in owners.iter().flatten().copied() {
            let entry = seen.get_mut(peer as usize).ok_or(Error::Peer)?;
            if *entry {
                return Err(Error::Peer);
            }
            *entry = true;
        }
        if !seen[local_peer as usize] {
            return Err(Error::Peer);
        }
        Ok(Self {
            #[cfg(feature = "lua4")]
            ready: Default::default(),
            late_notice: Default::default(),
            binding,
            host,
            spectator: false,
            promotion: false,
            local_peer,
            authority,
            owners,
            next_request: 0,
            requests: [None; SLOTS],
            next_commit: 0,
            next_enqueued: 0,
            deadline: 25,
            inherited_deadline: None,
            pending_local: Default::default(),
            received_messages: Default::default(),
            departed: [false; SLOTS],
            departed_tick: [None; SLOTS],
            reconnect_grace_ticks: 0,
            departures: Default::default(),
            pending_snapshots: Default::default(),
            #[cfg(feature = "lua4")]
            pending_departure: None,
            dropped: Default::default(),
        })
    }
    /// Construct a lockstep adapter for a reconnected player or read-only
    /// spectator from the authority's `SnapshotHeader`.
    pub fn from_snapshot(
        binding: SessionBinding,
        header: &super::snapshot_transfer::SnapshotHeader,
    ) -> Result<Self> {
        header.validate()?;
        let spectator = super::is_spectator_slot(header.slot);
        Ok(Self {
            #[cfg(feature = "lua4")]
            ready: Default::default(),
            late_notice: Default::default(),
            binding,
            host: false,
            spectator,
            promotion: false,
            local_peer: header.slot,
            authority: header.authority,
            owners: header.owners.clone(),
            next_request: header.next_request,
            requests: [None; SLOTS],
            next_commit: header.next_commit,
            next_enqueued: header.next_commit,
            deadline: header.deadline,
            inherited_deadline: None,
            pending_local: Default::default(),
            received_messages: Default::default(),
            departed: [false; SLOTS],
            departed_tick: [None; SLOTS],
            reconnect_grace_ticks: 0,
            departures: Default::default(),
            pending_snapshots: Default::default(),
            #[cfg(feature = "lua4")]
            pending_departure: None,
            dropped: Default::default(),
        })
    }
    pub fn deadline(&self) -> u32 {
        self.deadline
    }
    pub fn is_host(&self) -> bool {
        self.host
    }
    pub fn is_spectator(&self) -> bool {
        self.spectator
    }
    pub fn authority_peer(&self) -> u8 {
        self.authority
    }
    pub fn next_commit(&self) -> u64 {
        self.next_commit
    }
    pub fn next_enqueued(&self) -> u64 {
        self.next_enqueued
    }
    /// Hold disconnected players' seats for `ticks` before eliminating them so
    /// they can reconnect mid-match. Zero eliminates immediately (default).
    pub fn set_reconnect_grace_ticks(&mut self, ticks: u32) {
        self.reconnect_grace_ticks = ticks;
    }
    /// Hold a lost player's seat for [`RECONNECT_GRACE_TICKS`], which every
    /// production host does: without it a player who loses their connection is
    /// eliminated on the very next maintenance pass, before Reconnect can work.
    pub fn hold_seats_for_reconnect(&mut self) {
        self.set_reconnect_grace_ticks(RECONNECT_GRACE_TICKS);
    }
    /// True while a reconnecting player or spectator is waiting for a snapshot
    /// at the current clean tick boundary.
    pub fn has_pending_snapshots(&self) -> bool {
        !self.pending_snapshots.is_empty()
    }
    /// Next peer awaiting a clean-tick-boundary world snapshot.
    pub fn next_snapshot_request(&self) -> Option<Connection> {
        self.pending_snapshots.front().copied()
    }
    /// Deliver a deterministic world snapshot captured at clean tick boundary
    /// `tick` to `connection`, queueing it on the ordered gameplay stream before
    /// any subsequent commits or deadlines.
    pub fn deliver_snapshot(
        &mut self,
        worker: &super::lobby::worker::Handle,
        connection: Connection,
        tick: u32,
        lobby: super::lobby::Snapshot,
        bytes: Vec<u8>,
    ) -> std::result::Result<(), String> {
        if !self.host {
            return Err(Error::Peer.to_string());
        }
        worker.validate_binding(self.binding)?;
        if bytes.len() > super::snapshot_transfer::MAX_SNAPSHOT_BYTES {
            return Err(Error::Oversized.to_string());
        }
        let slot = connection.slot();
        let next_request = if connection.is_spectator() {
            0
        } else {
            let idx = usize::from(slot);
            if idx >= SLOTS {
                return Err(Error::Peer.to_string());
            }
            self.departed[idx] = false;
            self.departed_tick[idx] = None;
            self.departures.retain(|&peer| peer != slot);
            self.requests[idx].map_or(0, |last| last.saturating_add(1))
        };
        let header = super::snapshot_transfer::SnapshotHeader {
            slot,
            authority: self.authority,
            tick,
            next_commit: self.next_commit,
            deadline: self.deadline,
            next_request,
            total_bytes: bytes.len() as u32,
            sha256: super::snapshot_transfer::sha256(&bytes),
            lobby,
            owners: self.owners.clone(),
        };
        header.validate().map_err(|e| e.to_string())?;
        self.pending_snapshots
            .retain(|&pending| pending != connection);
        worker.send_snapshot(self.binding, connection, header, bytes)
    }
    /// Refuse a pending snapshot request (e.g., if the match just ended) and
    /// drop the waiting link cleanly without disrupting active players.
    pub fn reject_snapshot(
        &mut self,
        worker: &super::lobby::worker::Handle,
        connection: Connection,
    ) -> std::result::Result<(), String> {
        self.pending_snapshots
            .retain(|&pending| pending != connection);
        worker.reject_connection(connection)
    }
    /// Consume the ordered handoff after all preceding client frames applied.
    pub fn take_promotion(&mut self) -> bool {
        std::mem::take(&mut self.promotion)
    }
    #[cfg(feature = "lua4")]
    fn receive_promotion(
        &mut self,
        binding: SessionBinding,
        departed: [bool; SLOTS],
    ) -> Result<()> {
        if binding != self.binding {
            return Err(Error::World);
        }
        if self.host
            || departed[usize::from(self.local_peer)]
            || !departed[usize::from(self.authority)]
        {
            return Err(Error::Peer);
        }
        // Retain the disconnect table with the handoff. Status/removal still
        // waits for promote(), after old-host synchronization is drained.
        for (slot, absent) in departed.into_iter().enumerate() {
            if absent && slot != usize::from(self.authority) {
                self.retain_departure(slot);
            }
        }
        // Preserve removal order: skipped candidates precede the old host.
        self.retain_departure(usize::from(self.authority));
        self.promotion = true;
        Ok(())
    }
    /// Become the authority without changing peer numbers, commit order or the
    /// already-granted ceiling. Connection migration is handled separately.
    pub fn promote(&mut self) {
        self.inherited_deadline = Some(self.deadline);
        self.authority = self.local_peer;
        self.host = true;
    }
    /// Only a promoted client behind an inherited ceiling must wait. A normal
    /// grant at g leaves deadline = g + 25 and does not delay decisions at g
    /// (0x451720, 0x481680).
    fn commit_deferred(&self, tick: u32) -> bool {
        self.inherited_deadline
            .is_some_and(|deadline| u64::from(tick) + 25 <= u64::from(deadline))
    }
    /// The authority has seen the connection of this player's peer end.
    pub fn connection_ended(&self, player: usize) -> bool {
        matches!(self.owners.get(player), Some(Some(peer)) if self.departed[usize::from(*peer)])
    }
    /// Original periodic dispatch skips kind1 AI when networked. Only the
    /// authority runs those controllers; outgoing commands still use the real
    /// network routing flags, independently of this controller-only gate.
    pub fn configure_players(&self, controls: &mut crate::player_tick::Controls) {
        controls.network_enabled = true;
        controls.network_override = self.host;
    }
    /// 47f5cf..47f616 gates only the AI event-receiver ticks on authority.
    /// The subsequent 470b80 bookkeeping/evaluation pass runs on every peer.
    pub fn configure_hourly(&self, controls: &mut crate::hourly::Controls) {
        controls.network_enabled = true;
        controls.network_override = self.host;
    }
    fn authorize(&self, peer: u8, request: &Request) -> Result<()> {
        if super::is_spectator_slot(peer) || usize::from(peer) >= SLOTS {
            return Err(Error::Peer);
        }
        if request.is_auction() {
            return self.authorize_auction(peer, request);
        }
        // Only the authority's disconnect table emits status and removal.
        if matches!(request.kind, 0x09 | 0x0a) {
            return Err(Error::Peer);
        }
        let player = usize::from(request.owner)
            .checked_sub(1)
            .ok_or(Error::Row)?;
        // AI rows have no connection. Only the authority may act for them;
        // remote peers can act only for their admitted compact human row.
        if !matches!(self.owners.get(player), Some(Some(p)) if *p == peer)
            && !(peer == self.authority && self.owners.get(player) == Some(&None))
        {
            return Err(Error::Peer);
        }
        if self.requests[peer as usize].is_some_and(|last| request.serial <= last) {
            return Err(Error::Sequence);
        }
        request.validate()?;
        Ok(())
    }
    /// Only the authority can submit for an AI row (authorize/authorize_local).
    /// Human requests and pending-world completions keep fresh-open validation.
    fn refurbishment(&self, request: &Request, completion: bool) -> bool {
        !completion
            && request.kind == 0x11
            && request
                .owner
                .checked_sub(1)
                .is_some_and(|slot| self.owners.get(usize::from(slot)) == Some(&None))
    }
    /// Client only sends a request. Authority assigns Total+25 exactly once,
    /// then its local queue consumes the very same commit as every client.
    pub fn request(
        &mut self,
        owner: &Owner,
        request: Request,
        tick: u32,
        targets: Targets<'_>,
    ) -> Result<Message> {
        owner.validate_binding(self.binding)?;
        self.authorize(self.local_peer, &request)?;
        targets.check(&request, self.refurbishment(&request, false))?;
        if self.host && self.commit_deferred(tick) {
            return Err(Error::Phase);
        }
        if self.host {
            self.commit(self.local_peer, request, tick)
        } else {
            Ok(Message::CommandRequest(request))
        }
    }
    fn next_serial(&mut self) -> Result<u64> {
        let serial = self.next_request;
        self.next_request = serial.checked_add(1).ok_or(Error::Exhausted)?;
        Ok(serial)
    }
    pub fn next_transfer(&mut self, transfer: Transfer) -> Result<Request> {
        let serial = self.next_serial()?;
        Ok(Request::transfer(serial, transfer))
    }
    pub fn next_construction(&mut self, command: &crate::construction::Command) -> Result<Request> {
        let serial = self.next_serial()?;
        Ok(Request::construction(serial, command))
    }
    fn commit(&mut self, peer: u8, request: Request, tick: u32) -> Result<Message> {
        self.authorize(peer, &request)?;
        self.commit_authorized(peer, request, tick)
    }
    fn commit_authorized(&mut self, peer: u8, request: Request, tick: u32) -> Result<Message> {
        #[cfg(feature = "lua4")]
        if self.pending_departure.is_some() {
            return Err(Error::Phase);
        }
        if !self.pending_snapshots.is_empty() {
            return Err(Error::Phase);
        }
        // 451720 adds authority Total+25 and any announcement delay once.
        // Flag-zero auction actions retain zero, the native immediate sentinel.
        let due = request.command_due(tick)?;
        let order = self.next_commit;
        self.next_commit = order.checked_add(1).ok_or(Error::Exhausted)?;
        self.requests[peer as usize] = Some(request.serial);
        Ok(Message::CommandCommit(Commit {
            order,
            due,
            request,
        }))
    }
    pub fn rejection(&self, ingress: &Ingress) -> Option<(Connection, u64)> {
        match &ingress.message {
            Message::CommandRequest(request) => Some((ingress.connection, request.serial)),
            _ => None,
        }
    }
    pub fn receive(
        &mut self,
        owner: &Owner,
        ingress: Ingress,
        tick: u32,
        targets: Targets<'_>,
    ) -> Result<Message> {
        if ingress.binding != self.binding {
            return Err(Error::World);
        }
        if super::is_spectator_slot(ingress.connection.slot()) {
            return Err(Error::Peer);
        }
        owner.validate_connection(self.binding, ingress.connection, !self.host)?;
        match ingress.message {
            Message::CommandRequest(request) if self.host => {
                // Row, serial and payload shape first: only a modified or
                // broken peer fails these, and the caller rejects it.
                let peer = ingress.connection.slot();
                self.authorize(peer, &request)?;
                // 0x451720 has no refusal: it applies and broadcasts. Here a
                // target that changed in flight drops the request instead,
                // and only its sender is told.
                // An unquotable amount is dropped the same way, so a sender's
                // pending demolition flag is released.
                if targets.stale(&request, self.refurbishment(&request, false))
                    || targets.dishonest(&request, &self.owners)?
                {
                    self.requests[usize::from(peer)] = Some(request.serial);
                    return Ok(Message::CommandDropped(request));
                }
                self.commit_authorized(peer, request, tick)
            }
            message @ (Message::CommandCommit(_)
            | Message::CommandDeadline { .. }
            | Message::CommandRejected { .. }
            | Message::CommandDropped(_))
                if !self.host =>
            {
                Ok(message)
            }
            Message::PlayerMessage(packet) => {
                // The original router does not check the sender byte against
                // the DirectPlay sender. Here a client may only speak for its
                // own admitted rows, the same rule as its command requests.
                if self.host {
                    let sender = usize::from(packet[0x14]);
                    let peer = ingress.connection.slot();
                    if !matches!(self.owners.get(sender), Some(Some(p)) if *p == peer) {
                        return Err(Error::Peer);
                    }
                }
                Ok(Message::PlayerMessage(packet))
            }
            _ => Err(Error::Tag),
        }
    }
    /// The next player message received from a peer, in arrival order. The
    /// Session routes it (0x451720) or applies it (0x450a30).
    pub fn next_player_message(&mut self) -> Option<crate::player_messages::Packet> {
        self.received_messages.pop_front()
    }
    /// The last poll may have left input queued behind a full message batch.
    pub fn player_message_batch_full(&self) -> bool {
        self.received_messages.len() >= RECEIVED_MESSAGES
    }
    fn drop_own(&mut self, request: Request) -> std::result::Result<(), String> {
        if self.dropped.len() >= 64 {
            return Err("Dropped command queue is full".into());
        }
        self.dropped.push_back(request);
        Ok(())
    }
    /// Release the local pending flag each dropped request's producer set on
    /// this peer: demolition +0x3c (0x4075e0 clears it), conversion +0x3d
    /// (0x407520), sale +0x3e (0x407660) and takeover +0x3e (0x451264), all
    /// on the target building. The original applies every such request, and its apply clears
    /// the flag; a dropped one leaves the same flag and no world change. A
    /// building-rights request is never dropped (`Targets::stale`).
    pub fn release_dropped(&mut self, buildings: &mut [[u8; 0x394]], businesses: &[[u8; 0x220]]) {
        while let Some(request) = self.dropped.pop_front() {
            let target = match request.kind {
                0x10 => request
                    .demolition_payload()
                    .map(|c| (usize::from(c.building), 0x3c)),
                0x12 => request
                    .conversion_payload()
                    .map(|c| (c.building as usize, 0x3d)),
                0x13 => request.business_sale_payload().and_then(|c| {
                    let row = businesses.get(c.business as usize).ok_or(Error::Row)?;
                    Ok((usize::from(u16::from_le_bytes([row[8], row[9]])), 0x3e))
                }),
                0x15 => request
                    .takeover_payload()
                    .map(|c| (c.building as usize, 0x3e)),
                _ => continue,
            };
            if let Ok((building, flag)) = target
                && let Some(row) = buildings.get_mut(building)
            {
                row[flag] = 0;
            }
        }
    }
    /// Carry one network-routed player message. A client sends every message
    /// to the authority (0x450490 client arm); the authority forwards a message
    /// for a remote human only to that human's peer (0x4e2590).
    #[cfg(feature = "lua4")]
    pub fn send_player_message(
        &self,
        worker: &super::lobby::worker::Handle,
        route: crate::player_messages::Route,
        packet: &crate::player_messages::Packet,
    ) -> std::result::Result<(), String> {
        use crate::player_messages::Route;
        if self.spectator {
            return Err(Error::Peer.to_string());
        }
        match route {
            Route::NetworkSend if !self.host => {
                worker.send_gameplay(self.binding, None, Message::PlayerMessage(*packet))
            }
            Route::NetworkRecipient { slot } if self.host => match self.owners.get(slot) {
                Some(Some(peer)) if *peer != self.local_peer => {
                    worker.send_player_message_to_peer(self.binding, *peer, *packet)
                }
                _ => Err(format!(
                    "Player message recipient {slot} has no remote peer"
                )),
            },
            other => Err(format!(
                "{} cannot send a player message by {other:?}",
                if self.host { "Authority" } else { "Client" }
            )),
        }
    }
    /// Admit a lost connection into the disconnect table once (0x4e0e00).
    /// Only the authority emits removals; a surviving client must promote
    /// before admitting its old authority's loss.
    pub fn lose(&mut self, binding: SessionBinding, connection: Connection) -> Result<()> {
        if binding != self.binding || connection.attempt != binding.attempt() {
            return Err(Error::World);
        }
        self.lose_peer(connection.slot())
    }
    fn lose_peer(&mut self, peer: u8) -> Result<()> {
        if !self.host || peer == self.authority {
            return Err(Error::Peer);
        }
        if usize::from(peer) >= SLOTS {
            return Err(Error::Peer);
        }
        self.retain_departure(usize::from(peer));
        Ok(())
    }
    fn retain_departure(&mut self, slot: usize) {
        if !self.departed[slot] {
            self.departed[slot] = true;
            self.departures.push_back(slot as u8);
        }
    }
    /// 0x4e2740 -> 0x450670 during play: for each departed peer's active
    /// player, the authority schedules kind 9 status `(player, 3)` and then
    /// kind 10 removal through the ordinary Total+25 schedule, applying them
    /// locally and on every remaining peer at the same tick. Removal releases
    /// ownership and deactivates the player; no computer takes it over.
    /// A promoted authority first clears the inherited client ceiling.
    #[cfg(feature = "lua4")]
    pub fn remove_departed(
        &mut self,
        worker: &super::lobby::worker::Handle,
        players: &[crate::player_manager::Player],
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
    ) -> std::result::Result<(), String> {
        if !self.host || self.departures.is_empty() {
            return Ok(());
        }
        worker.validate_binding(self.binding)?;
        let binding = self.binding;
        let mut eliminated = Vec::new();
        self.remove_departed_try_with(
            players,
            queue,
            categories,
            tick,
            |message| worker.try_send_gameplay(binding, None, message),
            &mut eliminated,
        )?;
        for peer in eliminated {
            let _ = worker.mark_seat_eliminated(binding, peer);
        }
        Ok(())
    }
    #[cfg(all(test, feature = "lua4"))]
    fn remove_departed_with(
        &mut self,
        players: &[crate::player_manager::Player],
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
        mut publish: impl FnMut(Message) -> std::result::Result<(), String>,
    ) -> std::result::Result<(), String> {
        let mut eliminated = Vec::new();
        self.remove_departed_try_with(
            players,
            queue,
            categories,
            tick,
            |message| publish(message).map(|()| true),
            &mut eliminated,
        )
    }
    /// Pause simulation while an unpublished pair holds its original due tick.
    /// Receive-time dispatch must still finish a retained late command first.
    #[cfg(feature = "lua4")]
    pub fn publication_blocked(&self) -> bool {
        self.pending_departure.is_some() && self.ready.is_empty()
    }
    fn has_due_departures(&self, tick: u32) -> bool {
        if self.departures.is_empty() {
            return false;
        }
        if self.reconnect_grace_ticks == 0 {
            return true;
        }
        self.departures.iter().any(|&peer| {
            self.departed_tick[usize::from(peer)]
                .is_some_and(|since| tick.saturating_sub(since) >= self.reconnect_grace_ticks)
        })
    }
    #[cfg(feature = "lua4")]
    fn remove_departed_try_with(
        &mut self,
        players: &[crate::player_manager::Player],
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
        mut publish: impl FnMut(Message) -> std::result::Result<bool, String>,
        eliminated: &mut Vec<u8>,
    ) -> std::result::Result<(), String> {
        if self.reconnect_grace_ticks > 0 {
            for &peer in &self.departures {
                self.departed_tick[usize::from(peer)].get_or_insert(tick);
            }
        }
        while let Some(&peer) = self.departures.front() {
            if !self.ready.is_empty() {
                return Ok(());
            }
            if self.pending_departure.is_some() {
                if !self.publish_departure(queue, categories, tick, &mut publish, eliminated)? {
                    return Ok(());
                }
                continue;
            }
            if self.reconnect_grace_ticks > 0 {
                if let Some(pos) = self.departures.iter().position(|&candidate| {
                    self.departed_tick[usize::from(candidate)].is_some_and(|since| {
                        tick.saturating_sub(since) >= self.reconnect_grace_ticks
                    })
                }) {
                    if pos > 0 {
                        let due_peer = self.departures.remove(pos).unwrap();
                        self.departures.push_front(due_peer);
                        continue;
                    }
                } else {
                    return Ok(());
                }
            }
            // Commands queued behind the inherited ceiling already hold lower
            // serials: they commit first, at the next maintenance (0x450430).
            // Reserving the pair ahead of them would refuse them as replays.
            if self.commit_deferred(tick) || !self.pending_local.is_empty() {
                return Ok(());
            }
            // Owners are unique, so a peer has at most one matching player.
            let player = self.owners.iter().enumerate().find_map(|(player, owner)| {
                (*owner == Some(peer)
                    && players
                        .get(player)
                        .is_some_and(|p| p.bytes.get(0x10).is_some_and(|active| *active != 0)))
                .then_some(player)
            });
            let Some(player) = player else {
                self.departures.pop_front();
                self.departed_tick[usize::from(peer)] = None;
                continue;
            };
            // Reserve the entire pair before changing any counters. Its due
            // tick and serials survive a failed enqueue or publish.
            let next_request = self
                .next_request
                .checked_add(2)
                .ok_or(Error::Exhausted)
                .map_err(|e| e.to_string())?;
            let next_commit = self
                .next_commit
                .checked_add(2)
                .ok_or(Error::Exhausted)
                .map_err(|e| e.to_string())?;
            let status = Request::player_status(self.next_request, player as i32, DEPARTED);
            let removal = Request::player_removal(self.next_request + 1, player as u8);
            let due = status.command_due(tick).map_err(|e| e.to_string())?;
            self.pending_departure = Some(PendingDeparture {
                commits: [
                    Commit {
                        order: self.next_commit,
                        due,
                        request: status,
                    },
                    Commit {
                        order: self.next_commit + 1,
                        due,
                        request: removal,
                    },
                ],
                published: 0,
                enqueued: false,
            });
            self.next_request = next_request;
            self.next_commit = next_commit;
            self.requests[usize::from(self.local_peer)] = Some(next_request - 1);
            if !self.publish_departure(queue, categories, tick, &mut publish, eliminated)? {
                return Ok(());
            }
        }
        Ok(())
    }
    #[cfg(feature = "lua4")]
    fn publish_departure(
        &mut self,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
        mut publish: impl FnMut(Message) -> std::result::Result<bool, String>,
        eliminated: &mut Vec<u8>,
    ) -> std::result::Result<bool, String> {
        while let Some(pending) = &self.pending_departure {
            let commit = pending.commits[pending.published].clone();
            if !pending.enqueued {
                // A retained commit can become late across a retry. Finish its
                // warning dispatch before admitting the pair's next command.
                if !self.ready.is_empty() {
                    return Ok(false);
                }
                self.enqueue(&commit, queue, categories, tick)
                    .map_err(|e| e.to_string())?;
                if let Some(pending) = &mut self.pending_departure {
                    pending.enqueued = true;
                }
            }
            if !publish(Message::CommandCommit(commit))? {
                return Ok(false);
            }
            if let Some(pending) = &mut self.pending_departure {
                pending.published += 1;
                pending.enqueued = false;
                if pending.published == pending.commits.len() {
                    self.pending_departure = None;
                    if let Some(peer) = self.departures.pop_front() {
                        self.departed_tick[usize::from(peer)] = None;
                        eliminated.push(peer);
                    }
                }
            }
        }
        Ok(true)
    }
    /// Kind8 shares commit ordering: it may only be published after the host
    /// has emitted every preceding commit to each ordered transport stream.
    pub fn advance_deadline(&self, tick: u32) -> Result<Message> {
        if !self.host {
            return Err(Error::Peer);
        }
        #[cfg(feature = "lua4")]
        if self.pending_departure.is_some() {
            return Err(Error::Phase);
        }
        if !self.pending_snapshots.is_empty() {
            return Err(Error::Phase);
        }
        // 481680 tests unsigned Total >= the published ceiling, independently
        // of the periodic-player and network-maintenance frequencies.
        if tick < self.deadline {
            return Err(Error::Phase);
        }
        Ok(Message::CommandDeadline {
            after: self.next_commit,
            tick: tick.checked_add(25).ok_or(Error::Exhausted)?,
        })
    }
    pub fn admit_deadline(&mut self, after: u64, tick: u32) -> Result<()> {
        if after != self.next_enqueued || tick <= self.deadline {
            return Err(Error::Sequence);
        }
        self.deadline = tick;
        Ok(())
    }
    #[cfg(feature = "lua4")]
    fn apply_deadline(
        &mut self,
        after: u64,
        deadline: u32,
        tick: u32,
        pause: &mut crate::pause::State,
        tasks: &mut [[u8; 20]],
    ) -> std::result::Result<(), String> {
        self.admit_deadline(after, deadline)
            .map_err(|e| e.to_string())?;
        if deadline > tick {
            pause.unpause(1, |change, _| {
                change.apply(tasks);
                Ok(())
            })?;
        }
        Ok(())
    }
    /// Route one local command. On the authority a construction must already
    /// have been admitted by `construction::admit` (0x4517f2), which reserved
    /// its rectangle or rejected it; it is neither checked nor reserved again
    /// here. A client sends it unchecked and the authority decides.
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    pub fn submit(
        &mut self,
        worker: &super::lobby::worker::Handle,
        command: crate::live_commands::Command,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        tick: u32,
    ) -> std::result::Result<(), String> {
        let request = match command {
            crate::live_commands::Command::Auction { descriptor } => {
                return self.submit_auction(worker, descriptor, 0, queue, categories, tick);
            }
            // 0x450490 from the authority's objective (0x489df0, 0x4896e0),
            // cash status (0x4895b0) and market share (0x4899e0) evaluators:
            // committed at Total+25 and applied on every peer at that tick.
            // A client never evaluates objectives, so it never gets here.
            crate::live_commands::Command::OutcomeNotice { player, reason } => {
                let serial = self.next_serial().map_err(|e| e.to_string())?;
                let request = Request::player_status(serial, player, reason);
                return self
                    .submit_request(worker, request, true, queue, categories, targets, tick);
            }
            crate::live_commands::Command::Eliminate { slot } => {
                let player = u8::try_from(slot).map_err(|_| "Removal names no player")?;
                let serial = self.next_serial().map_err(|e| e.to_string())?;
                let request = Request::player_removal(serial, player);
                return self
                    .submit_request(worker, request, true, queue, categories, targets, tick);
            }
            crate::live_commands::Command::Build(command) => self.next_construction(&command),
            crate::live_commands::Command::Demolish(command) => {
                let owner = targets
                    .demolition_owner(&command)
                    .map_err(|e| e.to_string())?;
                let serial = self.next_serial().map_err(|e| e.to_string())?;
                Ok(Request::demolition(serial, owner, &command))
            }
            crate::live_commands::Command::Open(command) => self
                .next_serial()
                .map(|serial| Request::business_open(serial, &command)),
            crate::live_commands::Command::Convert(command) => self
                .next_serial()
                .map(|serial| Request::conversion(serial, &command)),
            crate::live_commands::Command::SellBusiness(command) => self
                .next_serial()
                .map(|serial| Request::business_sale(serial, &command)),
            crate::live_commands::Command::Takeover(command) => {
                let owner = targets
                    .takeover_owner(&command)
                    .map_err(|e| e.to_string())?;
                self.next_serial()
                    .map(|serial| Request::takeover(serial, owner, &command))
            }
            crate::live_commands::Command::Terms(command) => {
                let owner = targets
                    .business(command.business_index)
                    .map_err(|e| e.to_string())?[0xa];
                self.next_serial()
                    .map(|serial| Request::terms(serial, owner, &command))
            }
            crate::live_commands::Command::EventCard(command) => self
                .next_serial()
                .map(|serial| Request::event_card(serial, &command)),
            crate::live_commands::Command::PropertyTransfer {
                category,
                owner,
                amount,
            } => {
                let category =
                    u8::try_from(category).map_err(|_| "Remote category outside byte range")?;
                self.next_transfer(Transfer {
                    category,
                    owner,
                    amount,
                    due: 0,
                })
            }
            _ => return Err(Error::Unsupported.to_string()),
        };
        let request = request.map_err(|e| e.to_string())?;
        self.submit_request(worker, request, false, queue, categories, targets, tick)
    }
    /// Only the authority's pending-world transition generates completions,
    /// including buildings owned by remote humans. Network requests still
    /// require the sending connection to own the command's gameplay owner.
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    pub fn submit_completion(
        &mut self,
        worker: &super::lobby::worker::Handle,
        command: &crate::business_open::Command,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        tick: u32,
    ) -> std::result::Result<(), String> {
        let serial = self.next_serial().map_err(|e| e.to_string())?;
        self.submit_request(
            worker,
            Request::business_open(serial, command),
            true,
            queue,
            categories,
            targets,
            tick,
        )
    }
    /// 470b80 evaluates AI cards on every peer, including selection and reset
    /// RNG draws. Only the authority emits the resulting command (450490).
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    pub fn submit_ai_card(
        &mut self,
        worker: &super::lobby::worker::Handle,
        command: crate::event_cards::lifecycle::Command,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        tick: u32,
    ) -> std::result::Result<(), String> {
        worker.validate_binding(self.binding)?;
        Request::event_card(0, &command)
            .validate()
            .map_err(|e| e.to_string())?;
        if self.owners.get(command.player as usize) != Some(&None) {
            return Err(Error::Peer.to_string());
        }
        if !self.host {
            return Ok(());
        }
        self.submit(
            worker,
            crate::live_commands::Command::EventCard(command),
            queue,
            categories,
            targets,
            tick,
        )
    }
    #[cfg(feature = "lua4")]
    fn authorize_local(&self, request: &Request, completion: bool) -> Result<()> {
        if self.spectator {
            return Err(Error::Peer);
        }
        if !completion {
            return self.authorize(self.local_peer, request);
        }
        // Authority-minted commands: business completions from the pending
        // world, and the status and removal its evaluators send.
        if !self.host || !matches!(request.kind, 0x09 | 0x0a | 0x11) {
            return Err(Error::Peer);
        }
        request.validate()?;
        if !request.owner_admitted(&self.owners) {
            return Err(Error::Row);
        }
        if self.requests[usize::from(self.authority)].is_some_and(|last| request.serial <= last) {
            return Err(Error::Sequence);
        }
        Ok(())
    }
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    fn submit_request(
        &mut self,
        worker: &super::lobby::worker::Handle,
        request: Request,
        completion: bool,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        tick: u32,
    ) -> std::result::Result<(), String> {
        worker.validate_binding(self.binding)?;
        self.authorize_local(&request, completion)
            .map_err(|e| e.to_string())?;
        targets
            .check(&request, self.refurbishment(&request, completion))
            .map_err(|e| e.to_string())?;
        if self.host
            && ((self.commit_deferred(tick)
                && request.command_due(tick).map_err(|e| e.to_string())? != 0)
                || self.pending_departure.is_some()
                || !self.pending_local.is_empty())
        {
            if self.pending_local.len() >= 64 {
                return Err("Authority command queue is full".into());
            }
            self.pending_local.push_back((request, completion));
            return Ok(());
        }
        let message = if self.host {
            self.commit_authorized(self.local_peer, request, tick)
                .map_err(|e| e.to_string())?
        } else {
            Message::CommandRequest(request)
        };
        if let crate::network::Message::CommandCommit(commit) = &message {
            self.enqueue(commit, queue, categories, tick)
                .map_err(|e| e.to_string())?;
        }
        worker.send_gameplay(self.binding, None, message)
    }
    /// Receive maintenance (0x450430 -> 0x450410 -> 0x4e2740): the 5 Hz
    /// wall-clock task has mask 0, so it runs while logic is paused. Its phase
    /// comes from the activity accumulator, never Total % 5 (0x4eb8b0).
    /// Borrow the actual Session queue/pause/tasks; no replacement timers.
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    pub fn pump(
        &mut self,
        worker: &super::lobby::worker::Handle,
        tick: u32,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        pause: &mut crate::pause::State,
        tasks: &mut [[u8; 20]],
    ) -> std::result::Result<(), String> {
        self.poll(worker, tick, queue, categories, targets, pause, tasks, true)
    }
    /// Keep client ingress and transport failures live between maintenance
    /// callbacks; the authority only stamps received decisions in maintenance.
    #[cfg(feature = "lua4")]
    #[allow(clippy::too_many_arguments)]
    pub fn poll(
        &mut self,
        worker: &super::lobby::worker::Handle,
        tick: u32,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        targets: Targets<'_>,
        pause: &mut crate::pause::State,
        tasks: &mut [[u8; 20]],
        maintenance: bool,
    ) -> std::result::Result<(), String> {
        while let Some(update) = worker.poll() {
            if let crate::network::lobby::worker::Update::Failed(error) = update {
                return Err(error);
            }
        }
        worker.validate_binding(self.binding)?;
        // Finish any interrupted publication before admitting later commands
        // or deadlines onto the same ordered stream. These commits already
        // have their due ticks; retrying does not stamp a received decision.
        let binding = self.binding;
        let mut eliminated = Vec::new();
        if !self.publish_departure(
            queue,
            categories,
            tick,
            |message| worker.try_send_gameplay(binding, None, message),
            &mut eliminated,
        )? {
            return Ok(());
        }
        for peer in eliminated {
            let _ = worker.mark_seat_eliminated(binding, peer);
        }
        if !self.ready.is_empty() {
            return Ok(());
        }
        // Hold this clean tick boundary while a reconnecting player or
        // spectator awaits a deterministic world snapshot.
        if self.host && !self.pending_snapshots.is_empty() {
            return Ok(());
        }
        // A promoted client may inherit a ceiling farther ahead than its own
        // +25. Normal grants permit stamping on the grant tick itself.
        if self.host && (!maintenance || self.commit_deferred(tick)) {
            return Ok(());
        }
        while let Some((request, completion)) = self.pending_local.pop_front() {
            self.authorize_local(&request, completion)
                .map_err(|e| e.to_string())?;
            // Commits applied since submission may have moved its target.
            if targets.stale(&request, self.refurbishment(&request, completion)) {
                self.drop_own(request)?;
                continue;
            }
            // A deferred construction was admitted (and reserved) when it was
            // submitted; only its commit waited for this tick.
            let message = self
                .commit_authorized(self.local_peer, request, tick)
                .map_err(|e| e.to_string())?;
            if let Message::CommandCommit(commit) = message {
                self.enqueue(&commit, queue, categories, tick)
                    .map_err(|e| e.to_string())?;
                worker.send_gameplay(self.binding, None, Message::CommandCommit(commit))?;
            }
        }
        // A full batch of player messages leaves later input queued, in order:
        // the Session routes the batch and polls again, paused or not.
        while self.received_messages.len() < RECEIVED_MESSAGES
            && let Some(item) = worker.poll_gameplay()
        {
            let ingress = match item {
                Gameplay::Adopted { binding, commit } => {
                    if binding != self.binding || self.host {
                        return Err(Error::World.to_string());
                    }
                    self.enqueue_received(&commit, queue, categories, tick)?;
                    if !self.ready.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                Gameplay::Authority { binding, slot } => {
                    if binding != self.binding {
                        return Err(Error::World.to_string());
                    }
                    self.authority = slot;
                    continue;
                }
                Gameplay::Ceiling {
                    binding,
                    tick: deadline,
                } => {
                    if binding != self.binding {
                        return Err(Error::World.to_string());
                    }
                    if deadline > self.deadline {
                        self.apply_deadline(self.next_enqueued, deadline, tick, pause, tasks)?;
                    }
                    continue;
                }
                Gameplay::Frame(ingress) => *ingress,
                Gameplay::Promoted { binding, departed } => {
                    self.receive_promotion(binding, departed)
                        .map_err(|e| e.to_string())?;
                    return Ok(());
                }
                Gameplay::Lost {
                    binding,
                    connection,
                } => {
                    self.lose(binding, connection).map_err(|e| e.to_string())?;
                    continue;
                }
                Gameplay::SnapshotNeeded {
                    binding,
                    connection,
                } => {
                    if binding != self.binding || !self.host {
                        return Err(Error::World.to_string());
                    }
                    if !connection.is_spectator() {
                        let slot = connection.slot();
                        let idx = usize::from(slot);
                        if idx < SLOTS {
                            self.departed[idx] = false;
                            self.departed_tick[idx] = None;
                            self.departures.retain(|&peer| peer != slot);
                        }
                    }
                    if !self.pending_snapshots.contains(&connection) {
                        self.pending_snapshots.push_back(connection);
                    }
                    // Hold the clean tick boundary so the caller captures and
                    // delivers the snapshot before any further commits/grants.
                    return Ok(());
                }
            };
            let rejection = self.rejection(&ingress);
            // 0x451720 routes a client's construction through the same
            // 4517f2 admission as a local one: a taken rectangle drops it
            // without applying or broadcasting it, and its sender is not told.
            // Remote peers may act only for their own human rows, which the
            // 451894 rejection leaves without a message.
            if let Message::CommandRequest(request) = &ingress.message
                && self.host
                && request.kind == 0x0f
                && self.authorize(ingress.connection.slot(), request).is_ok()
                && check_placement(request, categories).is_err()
            {
                continue;
            }
            // A dropped offer reaches neither the broadcaster nor its recipient.
            if let Message::PlayerMessage(packet) = &ingress.message
                && self.host
                && targets.dishonest_offer(packet)
            {
                continue;
            }
            let message = match self.receive(worker.gameplay_owner(), ingress, tick, targets) {
                Ok(message) => message,
                Err(error) if self.is_host() => {
                    if let Some((target, serial)) = rejection {
                        worker.send_gameplay(
                            self.binding,
                            Some(target),
                            Message::CommandRejected {
                                serial,
                                unsupported: error == Error::Unsupported,
                            },
                        )?;
                    }
                    continue;
                }
                Err(error) => return Err(error.to_string()),
            };
            match message {
                Message::CommandDropped(request) if self.is_host() => {
                    if let Some((target, _)) = rejection {
                        worker.send_gameplay(
                            self.binding,
                            Some(target),
                            Message::CommandDropped(request),
                        )?;
                    }
                }
                Message::CommandDropped(request) => self.drop_own(request)?,
                Message::CommandCommit(commit) => {
                    self.enqueue_received(&commit, queue, categories, tick)?;
                    if self.is_host() {
                        worker.send_gameplay(self.binding, None, Message::CommandCommit(commit))?;
                    }
                    if !self.ready.is_empty() {
                        return Ok(());
                    }
                }
                Message::CommandDeadline {
                    after,
                    tick: deadline,
                } => {
                    self.apply_deadline(after, deadline, tick, pause, tasks)?;
                }
                Message::PlayerMessage(packet) => {
                    self.received_messages.push_back(packet);
                }
                // Only a modified or broken peer is rejected. It leaves the
                // game: the authority removes its players when the connection
                // ends, and this city returns to the menu.
                Message::CommandRejected {
                    serial,
                    unsupported,
                } => {
                    eprintln!(
                        "[multiplayer] The host rejected command {serial} ({}); leaving the game.",
                        if unsupported {
                            "unsupported family/schema"
                        } else {
                            "owner or sequence"
                        }
                    );
                    worker.leave();
                    return Ok(());
                }
                _ => return Err(Error::Unsupported.to_string()),
            }
        }
        // A live Session grants at the scheduler's ceiling test (`reach_ceiling`).
        // This covers an authority that reaches its ceiling outside that test.
        // The Session must schedule any departure first, before a grant closes
        // the next window (notably at promotion's ceiling).
        if self.is_host()
            && !self.has_due_departures(tick)
            && self.pending_snapshots.is_empty()
            && tick >= self.deadline()
        {
            self.grant(worker, tick)?;
        }
        Ok(())
    }
    /// Publish kind8 `tick+25` after every commit minted so far, then admit it
    /// locally through the same path as a client.
    #[cfg(feature = "lua4")]
    fn grant(
        &mut self,
        worker: &super::lobby::worker::Handle,
        tick: u32,
    ) -> std::result::Result<(), String> {
        let message = self.advance_deadline(tick).map_err(|e| e.to_string())?;
        if let Message::CommandDeadline {
            after,
            tick: deadline,
        } = message
        {
            // Queue the deadline AFTER all commits; never unblock locally
            // if the worker could not retain it.
            worker.send_gameplay(
                self.binding,
                None,
                Message::CommandDeadline {
                    after,
                    tick: deadline,
                },
            )?;
            self.admit_deadline(after, deadline)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    /// The end of each 481680 substep tests `Total >= ceiling`. A client pauses
    /// with reason 1 (4bac90) until kind8 arrives; the authority sends kind8
    /// `Total+25` there and then, applying it locally, so it never waits for a
    /// client. Returns false for any other scheduler event.
    #[cfg(feature = "lua4")]
    pub fn reach_ceiling(
        &mut self,
        worker: &super::lobby::worker::Handle,
        event: crate::scheduler::Event,
        tick: u32,
        controls: &mut crate::scheduler::Controls,
        pause: &mut crate::pause::State,
        tasks: &mut [[u8; 20]],
    ) -> std::result::Result<bool, String> {
        match event {
            crate::scheduler::Event::Helper(0x4bac90) if !self.host => {
                pause_at_limit(pause, tasks)?;
            }
            crate::scheduler::Event::Deadline { next_tick }
                if self.host && Some(next_tick) == tick.checked_add(25) =>
            {
                self.grant(worker, tick)?;
                controls.deadline = self.deadline;
            }
            crate::scheduler::Event::Helper(0x4bac90)
            | crate::scheduler::Event::Deadline { .. } => {
                return Err(format!(
                    "{} reached the tick ceiling with {event:?} at {tick}",
                    if self.host { "Authority" } else { "Client" }
                ));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// Enqueue a commit that `receive` produced. On the authority a routed
    /// construction is admitted here (4517f2 reserves its rectangle); `pump`
    /// has already dropped one whose rectangle was taken.
    #[cfg(feature = "lua4")]
    pub fn enqueue_received(
        &mut self,
        commit: &Commit,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
    ) -> std::result::Result<(), String> {
        if self.host && commit.request.kind == 0x0f {
            let command = commit
                .request
                .construction_payload()
                .map_err(|e| e.to_string())?;
            if !crate::construction::reserve(&command, categories)? {
                return Err("admitted construction rectangle is taken".into());
            }
        }
        self.enqueue(commit, queue, categories, tick)
            .map_err(|e| e.to_string())
    }
    /// Resume receive-time dispatch, after a warning only for a late command.
    /// Zero-due auction actions and due-now commands bypass the timed queue
    /// and keep the current Total. Local producers may emit several at once;
    /// retain their commit order until the Session can apply them.
    #[cfg(feature = "lua4")]
    pub fn take_late_ready(&mut self) -> Option<crate::live_commands::Command> {
        if self.late_notice.is_waiting() {
            None
        } else {
            self.ready.pop_front()
        }
    }
    #[cfg(feature = "lua4")]
    pub fn late_ready(&self) -> bool {
        !self.ready.is_empty() && !self.late_notice.is_waiting()
    }
    #[cfg(feature = "lua4")]
    pub fn enqueue(
        &mut self,
        commit: &Commit,
        queue: &mut crate::live_commands::Queue,
        categories: &mut [[u8; 0x17c]; 52],
        tick: u32,
    ) -> Result<()> {
        // Authority incremented its order when minting this commit. Clients
        // advance only after admitting it into the actual live queue.
        let expected = self.next_enqueued;
        if commit.order != expected || commit.due == u32::MAX {
            return Err(Error::Sequence);
        }
        let request = &commit.request;
        request.validate()?;
        if commit.due == 0 && !request.is_auction() {
            return Err(Error::Sequence);
        }
        if request.is_auction() {
            let (d, _) = request.auction_payload()?;
            if (d[16] == 0) != (commit.due == 0) {
                return Err(Error::Row);
            }
        }
        if !request.is_auction() && !request.owner_admitted(&self.owners) {
            return Err(Error::Row);
        }
        let next = self.next_enqueued.checked_add(1).ok_or(Error::Exhausted)?;
        let command = if request.is_auction() {
            self.enqueue_auction(request, commit.due)?
        } else {
            match request.kind {
                0x09 => {
                    let (player, reason) = request.player_status_payload()?;
                    crate::live_commands::Command::OutcomeNotice { player, reason }
                }
                0x0a => crate::live_commands::Command::Eliminate {
                    slot: request.player_removal_payload()?,
                },
                0x0f => {
                    let command = request.construction_payload()?;
                    // Original Build0f reserves occupancy before the delayed consumer.
                    // The authority reserved it at admission; a client reserves it
                    // here, only after that admission and never on its own
                    // speculative request. The quote is never recomputed.
                    if !self.host {
                        check_placement(request, categories)?;
                        let occupancy = (&mut categories[command.category as usize][0x9c..0xcd])
                            .try_into()
                            .map_err(|_| Error::Row)?;
                        crate::building_pool::fill_occupancy(
                            occupancy,
                            command.rectangle.map(i32::from),
                            command.height as u8,
                        )
                        .map_err(|_| Error::Row)?;
                    }
                    crate::live_commands::Command::Build(command)
                }
                0x10 => crate::live_commands::Command::Demolish(request.demolition_payload()?),
                0x11 => crate::live_commands::Command::Open(request.business_open_payload()?),
                0x12 => crate::live_commands::Command::Convert(request.conversion_payload()?),
                0x13 => {
                    crate::live_commands::Command::SellBusiness(request.business_sale_payload()?)
                }
                0x15 => crate::live_commands::Command::Takeover(request.takeover_payload()?),
                0x18 => crate::live_commands::Command::Terms(request.terms_payload()?),
                0x1a => crate::live_commands::Command::EventCard(request.event_card_payload()?),
                0x16 => {
                    let t = request.transfer_payload()?;
                    crate::live_commands::Command::PropertyTransfer {
                        category: i16::from(t.category),
                        owner: t.owner,
                        amount: t.amount,
                    }
                }
                _ => return Err(Error::Unsupported),
            }
        };
        if commit.due == 0 || commit.due <= tick {
            // 450a30 bypasses the time gate for the immediate zero sentinel.
            // It also applies due-now commands at the retained Total, ahead of
            // the next 480ec0 drain. Only a strictly late command warns first.
            // A client can reach a granted ceiling before the host's decision
            // on the grant tick arrives; that is not a sequence violation.
            if commit.due != 0 && commit.due < tick {
                eprintln!(
                    "[multiplayer] received a message after its due tick (due {}, Total {tick})",
                    commit.due
                );
                self.late_notice.push(LATE_MESSAGE);
            }
            self.ready.push_back(command);
        } else {
            queue.restore_queued(
                command,
                crate::scheduler::ClockDomain::Total,
                commit.due,
                commit.due,
                false,
            );
        }
        self.next_enqueued = next;
        if !self.host {
            self.next_commit = self.next_enqueued;
        }
        Ok(())
    }
}

#[cfg(feature = "lua4")]
fn check_placement(request: &Request, categories: &[[u8; 0x17c]; 52]) -> Result<()> {
    if request.kind == 0x0f {
        let command = request.construction_payload()?;
        let occupancy = categories[command.category as usize][0x9c..0xcd]
            .try_into()
            .map_err(|_| Error::Row)?;
        if !crate::building_pool::can_place(occupancy, command.rectangle.map(i32::from)) {
            return Err(Error::Row);
        }
    }
    Ok(())
}

/// Original 4bac90 reason1, idempotent at a network limit. The retained group2
/// timer bytes are changed in place, not replaced or registered again.
pub fn pause_at_limit(
    pause: &mut crate::pause::State,
    tasks: &mut [[u8; 20]],
) -> std::result::Result<(), String> {
    if pause.bytes[1] == 0 {
        pause.pause(1, |change, _| {
            change.apply(tasks);
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
