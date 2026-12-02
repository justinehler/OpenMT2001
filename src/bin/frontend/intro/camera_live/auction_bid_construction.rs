//! Auction(2) owns the actual bid controls and three embedded participant banks.
//! Timer and controller services remain synchronous references to their owners.
use super::super::super::visual_construction::Visual;
use super::primary_construction::clock_construction::{Input, assign_images};
use super::typed_panel::{ConstructionEvent, PanelOwner, RetainedText, named};
use super::*;
use openmt2001::{
    ai_messages::offers::auction::Command,
    auction_controls::Bidder,
    auction_labels::{Participant, Text as StatusText},
    gameplay_values::panels as values,
};

pub trait Host {
    fn controller(&mut self) -> Result<Bidder, String>;
    fn player(&mut self) -> Result<u8, String>;
    fn tutorial_state(&mut self) -> Result<u8, String>;
    fn timer_remaining(&mut self) -> Result<i32, String>;
    fn set_timer_remaining(&mut self, ticks: u32) -> Result<(), String>;
    fn timer_visible(&mut self, shown: bool) -> Result<(), String>;
    fn affordable(&mut self, amount: f32) -> Result<bool, String>;
    fn action(&mut self, command: Command) -> Result<(), String>;
    fn tutorial(&mut self, event: u32) -> Result<(), String>;
    fn price_caption(&mut self, price: u32) -> Result<Vec<u8>, String>;
    fn increment_caption(&mut self, amount: u32) -> Result<Vec<u8>, String>;
    fn money(&mut self, amount: i32) -> Result<Vec<u8>, String>;
    fn participant_count(&mut self) -> Result<usize, String>;
    fn participant(&mut self, slot: usize) -> Result<Participant, String>;
    fn participant_bid(&mut self, slot: usize) -> Result<i32, String>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    EmbeddedPrice,
    EmbeddedNotice,
    EmbeddedStatus(usize),
    EmbeddedName(usize),
    EmbeddedCash(usize),
    Price,
    Notice,
    Button(u32),
}
pub struct Button {
    pub key: u32,
    pub bounds: [f32; 4],
    pub visual: Visual,
    pub shown: bool,
}
pub struct BidPanel {
    pub owner: PanelOwner,
    pub price: RetainedText,
    pub notice: RetainedText,
    pub status: [RetainedText; values::AUCTION_PARTICIPANTS],
    pub names: [RetainedText; values::AUCTION_PARTICIPANTS],
    pub cash: [RetainedText; values::AUCTION_PARTICIPANTS],
    pub buttons: Vec<Box<Button>>,
    pub details_bounds: [f32; 4],
    pub increment: u32,
    pub details: bool,
    pub notice_count: u32,
    pub ticks: u32,
    pub blink: bool,
    pub events: Vec<Event>,
    started: bool,
    failed: bool,
}
impl BidPanel {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Auction(2), 0x2708, None)?,
            price: RetainedText::new([0.; 4]),
            notice: RetainedText::new([0.; 4]),
            status: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            names: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            cash: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            buttons: Vec::new(),
            details_bounds: [0.; 4],
            increment: 0,
            details: false,
            notice_count: 0,
            ticks: 0,
            blink: false,
            events: [Event::EmbeddedPrice, Event::EmbeddedNotice]
                .into_iter()
                .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedStatus))
                .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedName))
                .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedCash))
                .collect(),
            started: false,
            failed: false,
        })
    }
    fn layout(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.started {
            return Err("Auction bid layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            self.price.text.style440650(
                values::AUCTION_BID_TEXT_STYLES[0],
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.price.text.extent440900(named(
                builder,
                self.owner.id,
                "AUCTION_BID_BID_AMOUNT",
            )?)?;
            self.price
                .text
                .set_font(fonts, values::AUCTION_LABEL_FONT)?;
            self.price.clear()?;
            self.price
                .identifier(fonts, values::AUCTION_BID_TEXT_IDS[0])?;
            self.events.push(Event::Price);
            self.notice.text.style440650(
                values::AUCTION_BID_TEXT_STYLES[1],
                values::AUCTION_BID_NOTICE_INSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.notice.text.extent440900(named(
                builder,
                self.owner.id,
                "AUCTION_BID_BID_AMOUNT",
            )?)?;
            self.notice
                .text
                .set_font(fonts, values::AUCTION_LABEL_FONT)?;
            self.notice.clear()?;
            self.notice
                .identifier(fonts, values::AUCTION_BID_TEXT_IDS[1])?;
            self.events.push(Event::Notice);
            for (key, name) in [
                "AUCTION_BID50",
                "AUCTION_BID100",
                "AUCTION_BID500",
                "AUCTION_PULLOUT_BUTTON",
                "AUCTION_PASS_BUTTON",
                "AUCTION_BID_BID_AMOUNT",
            ]
            .into_iter()
            .enumerate()
            {
                let mut bounds = named(builder, self.owner.id, name)?;
                if key == values::AUCTION_DETAILS_KEY {
                    bounds[0] = bounds[2] - values::AUCTION_BID_DETAILS_WIDTH;
                    self.details_bounds = bounds;
                }
                self.owner.child(key as u32);
                self.buttons.push(Box::new(Button {
                    key: key as u32,
                    bounds,
                    visual: Visual::normal_fields(),
                    shown: false,
                }));
                self.events.push(Event::Button(key as u32));
                let button = self.buttons.last_mut().unwrap();
                let visual = &mut button.visual;
                visual.initialize442600(bounds)?;
                assign_images(
                    visual,
                    &input.images,
                    values::AUCTION_BID_IMAGES[key].map(|i| (i != usize::MAX).then_some(i)),
                )?;
                visual
                    .scalars
                    .insert(0x13c, values::AUCTION_BID_BUTTON_MODE);
                if let Some(id) = values::AUCTION_BID_BUTTON_IDS[key] {
                    visual.caption_identifier442960(fonts, id)?;
                } else {
                    visual.caption_literal442a20(
                        fonts,
                        if key == values::AUCTION_DETAILS_KEY {
                            &input.empty
                        } else {
                            &input.initial_text
                        },
                    )?;
                }
                visual.caption.extent440900(bounds)?;
                visual
                    .caption
                    .set_font(fonts, values::AUCTION_BID_BUTTON_FONT)?;
                visual.caption.style440650(
                    values::PANEL_CENTER_STYLE,
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                button.shown = true;
            }
            self.increment = 0;
            self.details = false;
            self.notice_count = 0;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Auction bid failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn show(&mut self, suppress_details: bool) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_show()? {
            self.buttons[values::AUCTION_DETAILS_KEY].shown = !suppress_details;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    /// The source clear-selection consumes the same three retained captions.
    pub fn reset(&mut self, fonts: &mut Fonts, host: &mut impl Host) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            self.notice_count = 0;
            self.details = false;
            for (i, amount) in openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS
                .into_iter()
                .enumerate()
            {
                let visual = &mut self.buttons[i].visual;
                let x = visual.caption_x.get_or_insert_with(Vec::new);
                visual.caption.reset_unaligned(x)?;
                let bytes = host.increment_caption(amount)?;
                visual.caption.literal441770_unaligned(fonts, &bytes, x)?;
            }
            self.owner.events.push(ConstructionEvent::Reset);
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    fn force_hide(&mut self, host: &mut impl Host) -> Result<(), String> {
        host.timer_visible(false)?;
        for key in (0..values::AUCTION_DETAILS_KEY).rev() {
            self.buttons[key].shown = false;
        }
        self.notice_count = 0;
        Ok(())
    }
    fn force_enable(&mut self, host: &mut impl Host) -> Result<(), String> {
        for key in (0..values::AUCTION_DETAILS_KEY).rev() {
            self.buttons[key].shown = true;
        }
        host.timer_visible(true)?;
        if self.notice_count == 0 {
            host.tutorial(values::AUCTION_TUTORIAL_ENABLE)?;
            self.notice_count = self.notice_count.wrapping_add(1);
        }
        Ok(())
    }
    fn tick(&mut self, fonts: &mut Fonts, host: &mut impl Host) -> Result<(), String> {
        self.ticks = self.ticks.wrapping_add(1);
        self.blink = self.ticks & values::AUCTION_BID_BLINK_MASK > values::AUCTION_BID_BLINK_HALF;
        self.price.clear()?;
        let bidder = host.controller()?;
        let player = host.player()?;
        if bidder.current == u32::from(player) {
            let bytes = host.price_caption(bidder.price.wrapping_add(self.increment))?;
            self.price
                .text
                .literal441770_unaligned(fonts, &bytes, &mut self.price.x)?;
        }
        if host.timer_remaining()? <= 0 && host.tutorial_state()? == 0 {
            host.set_timer_remaining(values::AUCTION_TURN_TICKS)?;
            let player = host.player()?;
            host.action(Command {
                action: 2,
                participant: u32::from(player),
                amount: 0,
            })?;
        }
        let bidder = host.controller()?;
        let player = host.player()?;
        if bidder.current == u32::from(player)
            && bidder.winner != u32::from(player)
            && bidder.passed == 0
            && bidder.withdrawn == 0
        {
            self.force_enable(host)
        } else {
            self.force_hide(host)
        }
    }
    fn click(&mut self, key: u32, host: &mut impl Host) -> Result<(), String> {
        if key == values::AUCTION_DETAILS_KEY as u32 {
            self.details = !self.details;
            return Ok(());
        }
        if key >= values::AUCTION_DETAILS_KEY as u32 {
            return Ok(());
        }
        let bidder = host.controller()?;
        let player = host.player()?;
        if bidder.current != u32::from(player) {
            return Ok(());
        }
        let command = if let Some(increment) =
            openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS.get(key as usize)
        {
            let amount = bidder.price.wrapping_add(*increment);
            if host.affordable(amount as i32 as f32)? {
                let bidder = host.controller()?;
                let player = host.player()?;
                Some(Command {
                    action: 0,
                    participant: u32::from(player),
                    amount: bidder.price.wrapping_add(*increment),
                })
            } else {
                None
            }
        } else {
            Some(Command {
                action: if key == values::AUCTION_WITHDRAW_KEY {
                    2
                } else {
                    1
                },
                participant: u32::from(player),
                amount: 0,
            })
        };
        if let Some(command) = command {
            host.action(command)?;
            host.set_timer_remaining(values::AUCTION_TURN_TICKS)?;
            self.force_hide(host)?;
        }
        if (key as usize) < openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS.len() {
            host.tutorial(values::AUCTION_TUTORIAL_BID_BASE + key)?;
        }
        Ok(())
    }
    /// The projection owner supplies real position/size products; update all
    /// three embedded banks before the source phase11 text consumer runs.
    pub fn participant_geometry(
        &mut self,
        bounds: &[openmt2001::auction_labels::Bounds],
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if bounds.len() > values::AUCTION_PARTICIPANTS {
                return Err("Auction geometry leaves retained banks".into());
            }
            for (i, bounds) in bounds.iter().enumerate() {
                let rect = |[x, y, w, h]: [f32; 4]| {
                    [
                        x,
                        y,
                        (f64::from(x) + f64::from(w)) as f32,
                        (f64::from(y) + f64::from(h)) as f32,
                    ]
                };
                self.names[i].text.extent440900(rect(bounds.name_cash))?;
                self.cash[i].text.extent440900(rect(bounds.name_cash))?;
                self.status[i].text.extent440900(rect(bounds.status))?;
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    fn refresh_participants(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        let count = host.participant_count()?;
        if count > values::AUCTION_PARTICIPANTS {
            return Err("Auction participant count leaves retained banks".into());
        }
        for i in 0..count {
            let status = &mut self.status[i];
            status.clear()?;
            status.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            status
                .text
                .set_font(fonts, values::AUCTION_PARTICIPANT_FONT)?;
            let name = &mut self.names[i];
            name.clear()?;
            name.text.style440650(
                values::AUCTION_NAME_STYLE,
                values::AUCTION_PARTICIPANT_INSET,
                values::AUCTION_PARTICIPANT_INSET,
            );
            name.text
                .set_font(fonts, values::AUCTION_PARTICIPANT_FONT)?;
            let row = host.participant(i)?;
            name.text
                .literal441770_unaligned(fonts, &row.name, &mut name.x)?;
            let cash = &mut self.cash[i];
            cash.clear()?;
            cash.text.style440650(
                values::AUCTION_CASH_STYLE,
                values::AUCTION_PARTICIPANT_INSET,
                -values::AUCTION_PARTICIPANT_INSET,
            );
            cash.text
                .set_font(fonts, values::AUCTION_PARTICIPANT_FONT)?;
            let row = host.participant(i)?;
            let bytes = host.money(row.label.cash)?;
            cash.text
                .literal441770_unaligned(fonts, &bytes, &mut cash.x)?;
            let row = host.participant(i)?;
            cash.text.colors[..cash.text.group.count as usize].fill(row.label.cash_color as u8);
            let row = host.participant(i)?;
            match row.label.status {
                StatusText::Empty => {}
                StatusText::Language(id) => status.identifier(fonts, id)?,
                StatusText::Money(_) => {
                    status.text.set_font(fonts, values::AUCTION_LABEL_FONT)?;
                    let amount = host.participant_bid(i)?;
                    let bytes = host.money(amount)?;
                    status
                        .text
                        .literal441770_unaligned(fonts, &bytes, &mut status.x)?;
                }
            }
        }
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        key: u32,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if !self.owner.panel.body() || self.owner.panel.block34c != 0 {
            return Ok(());
        }
        let result = match code {
            1 => self.tick(fonts, host),
            11 => self.refresh_participants(fonts, host),
            12 => self.click(key, host),
            _ => Ok(()),
        };
        self.failed = result.is_err();
        result
    }
}
impl Tertiary {
    pub fn construct_bid(&mut self, input: &Input, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(2))?;
        if self.bid.is_some() {
            return Err("Auction bid already retained".into());
        }
        let result = (|| {
            self.bid = Some(BidPanel::begin(&mut self.builder)?);
            self.bid
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, input, fonts)?;
            let mut panel = self.bid.take().unwrap();
            let result = self.register(&mut panel.owner);
            self.bid = Some(panel);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
#[path = "auction_bid_construction_tests.rs"]
mod tests;
