//! Authority-side check of the money amounts a remote peer's command carries.
//!
//! Business terms, property offers and offer acceptances are held to what the
//! arrows and the property panel can send. A direct property transfer comes
//! only from the authority's broadcaster, so a peer's is never accepted.
//!
//! Construction (kind 0x0f) and demolition (kind 0x10) snapshot a quote on the
//! sender, and every peer posts it unchanged. The authority therefore accepts
//! only amounts the game's own quote functions can produce for that target.
//! A peer may be some ticks behind or ahead of the authority, so each live
//! quote input is allowed every value it can take in that window:
//! the hour (before or from 6), which utilities the sender owns, and the
//! district's land value, which only moves when parks open or close.

use crate::building_binding::{ConstructionCost, ConstructionInputs};
use crate::{player_manager::word, x87::Precision};

const CATEGORIES: usize = 52;
/// Occupancy cells in one district, the most any set of parks can cover.
const CELLS: f32 = 49.;
/// Each park opening or closing rounds the stored f32 land value once, so a
/// value may sit a few ulps outside the arithmetic range after many of them.
const ROUNDING: f32 = 1. / 8192.;

#[derive(Clone, Copy)]
struct Land {
    value: f32,
    low: f32,
    high: f32,
}

#[derive(Clone, Copy)]
pub struct Quotes<'a> {
    image: &'a crate::pe::PeImage<'a>,
    parameters: &'a crate::building_parameters::BuildingKinds,
    catalog: &'a crate::business_script::State,
    commodities: &'a crate::commodity_script::State,
    /// Copied from the live categories before borrowing their mutable occupancy.
    land: [Land; CATEGORIES],
    identities: [u32; CATEGORIES],
}

impl<'a> Quotes<'a> {
    pub fn new(
        image: &'a crate::pe::PeImage<'a>,
        parameters: &'a crate::building_parameters::BuildingKinds,
        catalog: &'a crate::business_script::State,
        commodities: &'a crate::commodity_script::State,
        categories: &[[u8; 0x17c]; CATEGORIES],
        base_values: [u32; CATEGORIES],
    ) -> Result<Self, String> {
        let scale = image
            .item(crate::game_data::economy::PROPERTY_VOLUME)?
            .scale
            .abs();
        // The tallest landscape business the catalog allows.
        let park_height = (0..45)
            .filter_map(|business| catalog.info.row(business))
            .filter(|info| word(*info, 0x0c) == 2)
            .map(|info| word(info, 0x44) as i32)
            .max()
            .unwrap_or(0)
            .max(0) as f32;
        let land = std::array::from_fn(|index| {
            let value = f32::from_bits(word(&categories[index], 0x84));
            let base = f32::from_bits(base_values[index]);
            let feeders = categories
                .iter()
                .filter(|row| usize::from(u16::from_le_bytes([row[0], row[1]])) == index)
                .count() as f32;
            let low = base.min(value);
            let high = base.max(value) + scale * feeders * CELLS * park_height;
            Land {
                value,
                low: low - low.abs() * ROUNDING,
                high: high + high.abs() * ROUNDING,
            }
        });
        Ok(Self {
            image,
            parameters,
            catalog,
            commodities,
            land,
            identities: std::array::from_fn(|index| word(&categories[index], 0)),
        })
    }

    /// Whether an owner can have sent these prices and rent: each is a value
    /// the business already holds, or one the arrows can step up to.
    pub fn terms(
        &self,
        command: &crate::economy::PendingBusinessTerms,
        businesses: &[[u8; 0x220]],
    ) -> bool {
        let Some(record) = businesses.get(command.business_index as usize) else {
            return true;
        };
        let honest = |value: f32, active: usize, pending: usize| {
            let [a, b] = [active, pending].map(|at| f32::from_bits(word(record, at)));
            (a.min(b).min(0.)..=a.max(b)).contains(&value)
                || value >= 0.
                    && crate::economy::adjust_price(value.next_down(), true, false) >= value
        };
        let terms = &command.terms;
        (0..6).all(|i| honest(terms.prices[i], 0x1c4 + i * 4, 0x1ec + i * 4))
            && honest(terms.rent, 0x1dc, 0x204)
    }

    /// Whether the property panel can have sent this amount: its computed price
    /// for selling to the city, or an amount retained by its numeric control.
    pub fn offer(&self, category: u32, amount: i32, sale: bool) -> bool {
        self.offer_checked(category, amount, sale).unwrap_or(false)
    }

    fn offer_checked(&self, category: u32, amount: i32, sale: bool) -> Result<bool, String> {
        let land = self
            .land
            .get(category as usize)
            .ok_or("offer category leaves city")?;
        let panel = |value: f32| -> Result<crate::property_offer::Panel, String> {
            let mut row = [0; 0x17c];
            // The panel computes a sale price for the viewer's own district.
            row[5] = u8::from(sale);
            row[0x84..0x88].copy_from_slice(&value.to_le_bytes());
            let mut panel = crate::property_offer::Panel {
                visible: 1,
                ..Default::default()
            };
            crate::property_offer::display(&mut panel, &row, 0, false, self.image)?;
            Ok(panel)
        };
        let [low, high] = [panel(land.low)?, panel(land.high)?];
        let (a, b) = if sale {
            (low.amount, high.amount)
        } else {
            // 42efb0 stores limits without clamping the retained value.
            // Selection/404d90 can assign the computed price above maximum;
            // 42efe0 clamps increment to maximum and decrement to minimum.
            // Keep the finite valuation envelope against garbage. If its
            // minimum exceeds maximum, increment can jump to maximum but
            // cannot produce the intervening gap.
            (
                low.minimum.min(high.minimum),
                low.minimum.max(high.minimum).max(high.maximum),
            )
        };
        let (a, b) = (a as i32, b as i32);
        Ok(if sale {
            (a.min(b)..=a.max(b)).contains(&amount)
        } else {
            (a..=b).contains(&amount) || amount == high.maximum as i32
        })
    }

    /// Whether an owner can have accepted an offer with this descriptor. The
    /// dialog always schedules it without extra delay. A human proposer's
    /// amount came from the panel; a computer player's has no fixed ceiling,
    /// but is never negative.
    pub fn acceptance(&self, descriptor: &[u8; 52], additional: u32, human: bool) -> bool {
        let amount = word(descriptor, 28) as i32;
        descriptor[16] == 1
            && additional == 0
            && if human {
                self.offer(word(descriptor, 20), amount, false)
            } else {
                amount >= 0
            }
    }
    /// Whether an honest planner can have quoted these four components.
    pub fn construction(&self, command: &crate::construction::Command) -> bool {
        self.construction_checked(command).unwrap_or(false)
    }

    fn construction_checked(&self, command: &crate::construction::Command) -> Result<bool, String> {
        let land = self
            .land
            .get(command.category as usize)
            .ok_or("quote category leaves city")?;
        let [x0, y0, x1, y1] = command.rectangle.map(i32::from);
        let volume = (x1 - x0 + 1)
            .wrapping_mul(y1 - y0 + 1)
            .wrapping_mul(i32::from(command.height));
        let info = self
            .catalog
            .info
            .row(command.business as usize)
            .ok_or("quote business type leaves catalog")?;
        // Only a retail business opens with stock.
        let products = if command.kind == 0 {
            crate::live_commands::stock_products(self.catalog, self.commodities, command.business)?
        } else {
            Vec::new()
        };
        let discount = self
            .image
            .item(crate::game_data::economy::CONSTRUCTION_ALLOWANCE)?
            .discount;
        let quote = |category_value, hour, utilities: u32| -> Result<ConstructionCost, String> {
            crate::building_binding::construction_cost_with_parameters(
                &ConstructionInputs {
                    precision: Precision::Pc64,
                    volume,
                    kind: command.kind,
                    quality: command.quality,
                    category_value,
                    hour,
                    discount,
                    owner: 1,
                    // A utility the sender owns is the one it is not charged for.
                    utility_owners: std::array::from_fn(|i| u32::from(utilities & (1 << i) != 0)),
                    business: info,
                    products: if hour >= 6 { &products[..] } else { &[] },
                },
                self.parameters,
                self.image,
            )
        };
        let [base, stock, rent, utility] = command.components;
        let [low, high] = [quote(land.low, 6, 0)?, quote(land.high, 6, 0)?];
        if !between(base, low.components[0], high.components[0]) {
            return Ok(false);
        }
        // Before 6 the quote carries the base price alone.
        if stock == 0. && rent == 0. && utility == 0. {
            return Ok(true);
        }
        if stock != low.components[1] || !between(rent, low.components[2], high.components[2]) {
            return Ok(false);
        }
        for utilities in 0..16 {
            if utility == quote(land.value, 6, utilities)?.components[3] {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether an honest peer can have quoted this amount for the building.
    /// A building the command no longer matches is left to the target checks.
    pub fn demolition(
        &self,
        command: &crate::demolition::Command,
        buildings: &[[u8; 0x394]],
    ) -> bool {
        let Some(building) = buildings.get(usize::from(command.building)) else {
            return true;
        };
        self.demolition_checked(command.amount, building)
            .unwrap_or(false)
    }

    fn demolition_checked(&self, amount: f32, building: &[u8; 0x394]) -> Result<bool, String> {
        let offset = word(building, 0x40)
            .checked_sub(0x617628)
            .ok_or("demolition category pointer before pool")?;
        let identity = *self
            .identities
            .get(offset as usize / 0x17c)
            .ok_or("demolition category pointer outside pool")?;
        let land = self
            .land
            .get(identity as usize)
            .ok_or("demolition category identity outside pool")?;
        // The quote reads only the identity and that district's land value.
        let quote = |value: f32| -> Result<f32, String> {
            let mut categories = [[0; 0x17c]; CATEGORIES];
            categories[offset as usize / 0x17c][..4].copy_from_slice(&identity.to_le_bytes());
            categories[identity as usize][0x84..0x88].copy_from_slice(&value.to_le_bytes());
            Ok(crate::demolition::quote_with_parameters(
                building,
                &categories,
                self.parameters,
                self.image,
            )?
            .to_f32())
        };
        Ok(between(amount, quote(land.low)?, quote(land.high)?))
    }
}

fn between(value: f32, a: f32, b: f32) -> bool {
    (a.min(b)..=a.max(b)).contains(&value)
}
