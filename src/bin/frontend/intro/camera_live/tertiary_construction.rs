//! Source-owned auction catalog and descending construction frontier.
//! The typed links remain authoritative after group birth; no live Cells adapter.
use super::super::{
    case_zero_text::Fonts,
    group_dispatch::Links,
    ui_graph::{PointerGroup, WidgetId},
};
use super::primary_construction::{prompt_construction, typed_panel};
use super::*;

pub struct Tertiary {
    builder: Builder,
    pub group: PointerGroup,
    pub prompt: Option<prompt_construction::Prompt>,
    pub clock: Option<primary_construction::clock_construction::Clock>,
    pub layout: Option<auction_layout_construction::LayoutPanel>,
    pub map: Option<auction_map_construction::MapPanel>,
    pub bid: Option<auction_bid_construction::BidPanel>,
    pub timer: Option<auction_timer_construction::TimerPanel>,
    pub sale: Option<auction_sale_construction::SalePanel>,
    failed: bool,
    pub descriptors: Vec<PanelId>,
}
impl Tertiary {
    pub fn new(data: Arc<ConstructionData>, models: Vec<CpuModel>) -> Result<Self, String> {
        let mut builder = Builder::new(Cells::interface_birth(), data);
        let address = registration::group_address(Group::Tertiary);
        init::group43c570(&mut builder.cells, address)?;
        for model in models {
            builder
                .resources
                .insert_auction_model(&builder.data.models, model)?;
        }
        let count = registration::entries(Group::Tertiary).len();
        if builder.resources.models.len() != count {
            return Err("Tertiary requires its complete distinct model catalog".into());
        }
        let mut descriptors = Vec::new();
        for ordinal in 0..count {
            builder
                .resources
                .prepare_auction_descriptor(ordinal as u8)?;
            descriptors.push(PanelId::Auction(ordinal as u8));
        }
        let group = PointerGroup {
            enabled: builder.cells.byte(address + 5)?,
            blocks_input: builder.cells.byte(address + 4)?,
            links: Links::from_source(None, None, BTreeMap::new())?,
            dwell: None,
            selected: None,
            hovered: None,
            // Static group storage has the real untouched null key target.
            key_target: match builder.cells.word(address + 0x1c)? {
                0 => None,
                _ => return Err("Tertiary key target lacks a typed producer".into()),
            },
        };
        Ok(Self {
            builder,
            group,
            prompt: None,
            clock: None,
            layout: None,
            map: None,
            bid: None,
            timer: None,
            sale: None,
            failed: false,
            descriptors,
        })
    }
    fn require_next(&self, id: PanelId) -> Result<(), String> {
        if self.failed {
            return Err("Tertiary construction failed; no replay".into());
        }
        if registration::entries(Group::Tertiary)
            .get(self.group.links.len())
            .map(|e| e.id)
            != Some(id)
        {
            return Err("Tertiary requires the next descending registration slot".into());
        }
        Ok(())
    }
    fn register(&mut self, owner: &mut typed_panel::PanelOwner) -> Result<(), String> {
        self.require_next(owner.id)?;
        if owner.panel.group != Group::Tertiary || !owner.layout_complete() {
            return Err("Tertiary registration requires its completed owner".into());
        }
        owner.require_unregistered()?;
        self.group.links.register(owner.id)?;
        owner.mark_registered()
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn require_complete(&self) -> Result<(), String> {
        Err("Tertiary construction is not complete process graph installation".into())
    }
}
#[path = "auction_modal_construction.rs"]
pub(crate) mod auction_modal_construction;
#[cfg(test)]
#[path = "tertiary_construction_tests.rs"]
mod tests;

#[path = "auction_clock_construction.rs"]
pub(crate) mod auction_clock_construction;

#[path = "auction_layout_construction.rs"]
pub(crate) mod auction_layout_construction;

#[path = "auction_map_construction.rs"]
pub(crate) mod auction_map_construction;

#[path = "auction_bid_construction.rs"]
pub(crate) mod auction_bid_construction;

#[path = "auction_timer_construction.rs"]
pub(crate) mod auction_timer_construction;

#[path = "auction_sale_construction.rs"]
pub(crate) mod auction_sale_construction;
