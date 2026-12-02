//! Retained external-auction layout and synchronous lifecycle consumers.
use super::typed_panel::{self, PanelOwner, RetainedText};
use crate::auction_notice::{Geometry, TextInputs};
use crate::intro::camera_live::{
    case_zero_text::{Fonts, Text},
    primitive_factory::Builder,
    ui_graph::{PanelId, PointerGroup},
    visual_construction::{ImageRef, Visual},
};
use openmt2001::gameplay_values::{panel_notices as values, panels};

pub const ID: PanelId = PanelId::OtherPrimary(8);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Bound,
    Layout,
    Ready,
    Failed,
}
/// Actual sound/selection owners run synchronously at these callback boundaries.
/// No default implementation acknowledges an unperformed side effect.
pub trait Events {
    fn tutorial(&mut self, event: u32) -> Result<(), String>;
    fn stop_sound(&mut self, handle: u32) -> Result<(), String>;
    fn play_countdown(&mut self) -> Result<u32, String>;
    fn select_category(&mut self, category: u32) -> Result<(), String>;
}
pub struct AuctionNotice {
    pub owner: PanelOwner,
    pub geometry: Option<Geometry>,
    pub toggle: Option<Box<Visual>>,
    pub texts: [RetainedText; values::AUCTION_TEXT_COUNT],
    pub expanded: u8,
    pub ticks: i32,
    pub category: u32,
    pub bidder: i32,
    pub amount: i32,
    pub beep_sound: u32,
    pub announced_seconds: Option<i32>,
    pub bounds: [f32; 4],
    frame_bounds: Vec<[f32; 4]>,
    phase: Phase,
}
impl super::Primary {
    pub fn auction_notice(&self) -> Option<&AuctionNotice> {
        self.auction_notice.as_ref()
    }
    pub fn auction_notice_mut(&mut self) -> Option<&mut AuctionNotice> {
        self.auction_notice.as_mut()
    }
    pub fn hide_auction_notice(&mut self, events: &mut impl Events) -> Result<(), String> {
        let result = self
            .auction_notice
            .as_mut()
            .ok_or("Auction notice absent")?
            .hide(self.group.as_mut().ok_or("Primary group absent")?, events);
        if result.is_err() {
            self.phase = super::Phase::Failed;
        }
        result
    }
    pub fn construct_auction_notice(
        &mut self,
        fonts: &mut Fonts,
        images: [ImageRef; 4],
    ) -> Result<(), String> {
        if self.phase == super::Phase::Failed
            || self.auction_notice.is_some()
            || self
                .group
                .as_ref()
                .and_then(|g| crate::intro::camera_live::registration::PRIMARY.get(g.links.len()))
                .map(|e| e.id)
                != Some(ID)
        {
            return Err("Auction notice requires its exact next Primary slot".into());
        }
        let result = (|| {
            self.auction_notice = Some(AuctionNotice::begin(&mut self.builder)?);
            let auction = self.auction_notice.as_mut().unwrap();
            auction.layout(&mut self.builder, fonts, images)?;
            self.group.as_mut().unwrap().links.register(ID)?;
            auction.owner.mark_registered()
        })();
        if result.is_err() {
            self.phase = super::Phase::Failed;
        }
        result
    }
}
impl AuctionNotice {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let texts = std::array::from_fn(|_| RetainedText::new([0.; 4]));
        let owner = PanelOwner::bind(builder, ID, 0xb18, None)?;
        let model = builder.resources.model(ID)?;
        let frame_bounds = (0..model.frame_count())
            .map(|frame| model.parent(frame as usize))
            .collect::<Result<Vec<_>, _>>()?;
        let address = crate::intro::camera_live::registration::PRIMARY
            .iter()
            .find(|e| e.id == ID)
            .unwrap()
            .object;
        let beep_sound = builder.cells.word(address + 0xb10)?;
        let announced_seconds = Some(builder.cells.word(address + 0xb14)? as i32);
        Ok(Self {
            owner,
            geometry: None,
            toggle: None,
            texts,
            expanded: 0,
            ticks: 0,
            category: 0,
            bidder: 0,
            amount: 0,
            beep_sound,
            announced_seconds,
            bounds: *frame_bounds.last().ok_or("Auction model has no frames")?,
            frame_bounds,
            phase: Phase::Bound,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [ImageRef; 4],
    ) -> Result<(), String> {
        if self.phase != Phase::Bound {
            return Err("Auction notice layout cannot replay".into());
        }
        self.phase = Phase::Layout;
        let result = self.layout_inner(builder, fonts, images);
        self.phase = if result.is_ok() {
            Phase::Ready
        } else {
            Phase::Failed
        };
        result
    }
    fn layout_inner(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [ImageRef; 4],
    ) -> Result<(), String> {
        self.geometry = Some(Geometry::resolve(|name| {
            typed_panel::named(builder, ID, name)
        })?);
        let geometry = self.geometry.as_ref().unwrap();
        self.toggle = Some(Box::new(Visual::normal_fields()));
        self.owner.child(0);
        let toggle = self.toggle.as_mut().unwrap();
        toggle.initialize442600(geometry.button)?;
        for (offset, image) in [0x300, 0x304, 0x308, 0x30c].into_iter().zip(images) {
            toggle.images.insert(offset, image);
        }
        toggle.images.insert(0x348, images[0]);
        toggle.scalars.insert(0x13c, 3);
        toggle.caption_literal442a20(fonts, b"")?;
        toggle
            .caption
            .set_font(fonts, values::AUCTION_TEXT_FONTS[0])?;
        center(&mut toggle.caption);
        let mut title = geometry.title;
        let half = (geometry.button[2] - geometry.button[0]) * values::AUCTION_TITLE_BUTTON_FACTOR;
        title[0] -= half;
        title[2] -= half;
        for (i, bounds) in [title, geometry.label, geometry.bid, geometry.timer]
            .into_iter()
            .enumerate()
        {
            let text = &mut self.texts[i];
            center(&mut text.text);
            text.text.extent440900(bounds)?;
            text.text.set_font(fonts, values::AUCTION_TEXT_FONTS[i])?;
            text.clear()?;
            if i == 1 {
                text.identifier(fonts, values::AUCTION_TIMER_LABEL_TEXT)?;
            }
        }
        self.owner.hit_mode = values::AUCTION_HIT_MODE;
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.phase != Phase::Ready {
            return Err("Auction notice requires completed layout".into());
        }
        self.owner.require_registered()
    }
    fn prepare(&mut self, frames: i32) -> Result<(), String> {
        self.bounds = *self
            .frame_bounds
            .get(
                frames
                    .checked_sub(1)
                    .ok_or("Auction target frame underflow")? as usize,
            )
            .ok_or("Auction target leaves actual bound model")?;
        self.owner.panel.target = frames;
        self.owner.panel.seeking = 1;
        Ok(())
    }
    pub fn set_auction(&mut self, category: u32, bidder: i32, amount: i32) -> Result<(), String> {
        self.ready()?;
        self.category = category;
        self.bidder = bidder;
        self.amount = amount;
        Ok(())
    }
    pub fn set_countdown(&mut self, seconds: u32) -> Result<(), String> {
        self.ready()?;
        self.ticks = seconds.wrapping_mul(values::AUCTION_TICKS_PER_SECOND as u32) as i32;
        Ok(())
    }
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        input: &TextInputs,
        events: &mut impl Events,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            let toggle = self.toggle.as_mut().unwrap();
            toggle.scalars.insert(0x38, 0);
            toggle
                .scalars
                .insert(0x34, values::AUCTION_COMPACT_FRAME as u32);
            self.expanded = 0;
            self.prepare(values::AUCTION_COMPACT_FRAME)?;
            self.announced_seconds = Some(-1);
            self.texts[0].clear()?;
            self.texts[0].identifier(fonts, input.category_title)?;
            self.texts[2].clear()?;
            // Assets already performed the supplied-language substitutions.
            let bid = &mut self.texts[2];
            bid.text
                .append_glyphs_unaligned(fonts, &input.bid, &mut bid.x)?;
            events.tutorial(values::AUCTION_SHOW_EVENT)?;
            self.owner.panel.promote34b = 1;
            self.owner.finish_show();
            Ok(())
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide(
        &mut self,
        group: &mut PointerGroup,
        events: &mut impl Events,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_hide()? {
                self.texts[3].clear()?;
                events.tutorial(values::AUCTION_HIDE_EVENT)?;
                self.owner.finish_hide(group);
            }
            Ok(())
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    /// The specialized clear-selection/reset slot is RET.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()
    }
    pub fn toggle(&mut self) -> Result<(), String> {
        self.ready()?;
        self.expanded = u8::from(self.expanded != 1);
        let frames = if self.expanded == 1 {
            values::AUCTION_EXPANDED_FRAME
        } else {
            values::AUCTION_COMPACT_FRAME
        };
        self.prepare(frames)?;
        let toggle = self.toggle.as_mut().unwrap();
        toggle.scalars.insert(0x38, 0);
        toggle.scalars.insert(0x34, frames as u32);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        fonts: &mut Fonts,
        frame_blocked: bool,
        auction_active: bool,
        hit_backing: bool,
        events: &mut impl Events,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if code == 12 {
                return self.toggle();
            }
            if code == 4 && hit_backing {
                return events.select_category(self.category);
            }
            if code != 1 || self.ticks == 0 || frame_blocked {
                return Ok(());
            }
            self.ticks = self.ticks.wrapping_sub(1);
            if self.ticks % values::AUCTION_TICKS_PER_SECOND != 0 || !auction_active {
                return Ok(());
            }
            let seconds = self.ticks / values::AUCTION_TICKS_PER_SECOND;
            if seconds <= values::AUCTION_BEEP_SECONDS {
                if self.announced_seconds != Some(seconds) {
                    if self.beep_sound != 0 {
                        events.stop_sound(self.beep_sound)?;
                        self.beep_sound = 0;
                    }
                    self.beep_sound = events.play_countdown()?;
                }
                self.announced_seconds = Some(seconds);
            }
            if self.category >= values::AUCTION_CATEGORY_COUNT
                || self.bidder < 0
                || seconds < 0
                || self.amount <= 0
            {
                return Err(
                    "Auction countdown requires admitted category, bidder, time and bid".into(),
                );
            }
            self.texts[3].clear()?;
            let timer = &mut self.texts[3];
            timer
                .text
                .literal441770_unaligned(fonts, seconds.to_string().as_bytes(), &mut timer.x)
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}
fn center(text: &mut Text) {
    text.style440650(
        panels::PANEL_CENTER_STYLE,
        panels::PANEL_KEEP_STYLE_OFFSET,
        panels::PANEL_KEEP_STYLE_OFFSET,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::{
        primitive_factory, process_image::Cells, registration, ui_graph::WidgetKind,
    };
    #[derive(Default)]
    struct Trace {
        calls: Vec<Call>,
        fail_tutorial: bool,
    }
    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Tutorial(u32),
        Stop(u32),
        Play,
        Select(u32),
    }
    impl Events for Trace {
        fn tutorial(&mut self, event: u32) -> Result<(), String> {
            self.calls.push(Call::Tutorial(event));
            if self.fail_tutorial {
                Err("invented callback refusal".into())
            } else {
                Ok(())
            }
        }
        fn stop_sound(&mut self, handle: u32) -> Result<(), String> {
            self.calls.push(Call::Stop(handle));
            Ok(())
        }
        fn play_countdown(&mut self) -> Result<u32, String> {
            self.calls.push(Call::Play);
            Ok(77)
        }
        fn select_category(&mut self, category: u32) -> Result<(), String> {
            self.calls.push(Call::Select(category));
            Ok(())
        }
    }
    fn builder() -> Builder {
        let mut data = (*primitive_factory::tests::data()).clone();
        let ordinal = match registration::PRIMARY
            .iter()
            .find(|e| e.id == ID)
            .unwrap()
            .descriptor
        {
            registration::Descriptor::Model(ordinal) => ordinal,
            _ => unreachable!(),
        };
        data.models.primary[ordinal as usize] = b"qx7/zk921.tm".to_vec();
        let mut model = primitive_factory::tests::model(2);
        model.source.panel = ID;
        model.source.path = "qx7/zk921.tm".into();
        let mut names = Vec::new();
        Geometry::resolve(|name| {
            names.push(name.to_owned());
            Ok([0.; 4])
        })
        .unwrap();
        model.records35 = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let mut record = [0; 35];
                record[..name.len()].copy_from_slice(name.as_bytes());
                record[33] = (i % model.parts.len()) as u8;
                record
            })
            .collect();
        let mut builder = Builder::new(Cells::interface_birth(), std::sync::Arc::new(data));
        builder.add_primary_model(model).unwrap();
        builder
    }
    fn fonts() -> Fonts {
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        fonts
            .fonts
            .insert(values::AUCTION_TEXT_FONTS[0], fonts.fonts[&0].clone());
        fonts
    }
    fn panel() -> (AuctionNotice, Fonts) {
        let mut builder = builder();
        let mut panel = AuctionNotice::begin(&mut builder).unwrap();
        let mut fonts = fonts();
        panel
            .layout(&mut builder, &mut fonts, [ImageRef::Invalid; 4])
            .unwrap();
        panel.owner.mark_registered().unwrap();
        (panel, fonts)
    }
    fn input() -> TextInputs {
        TextInputs {
            category_title: 9,
            bid: vec![4, 5, 6],
        }
    }
    #[test]
    fn ordered_regions_and_retained_toggle_are_separate_from_embedded_labels() {
        let mut calls = 0;
        let geometry = Geometry::resolve(|_| {
            calls += 1;
            Ok([calls as f32; 4])
        })
        .unwrap();
        assert_eq!(
            [
                geometry.backing[0],
                geometry.title[0],
                geometry.timer_area[0],
                geometry.button[0],
                geometry.timer[0],
                geometry.portrait[0],
                geometry.label[0],
                geometry.bid[0]
            ],
            [1., 2., 3., 4., 5., 6., 7., 8.]
        );
        let (panel, _) = panel();
        assert_eq!(
            registration::PRIMARY.iter().position(|e| e.id == ID),
            Some(8)
        );
        assert_eq!(panel.owner.panel.children.len(), 1);
        assert_eq!(
            panel.owner.panel.children[0].kind,
            WidgetKind::PrimaryChild(0)
        );
        assert_eq!(
            panel.owner.descriptor,
            primitive_factory::DescriptorIdentity::Archive(ID)
        );
        assert_eq!(panel.owner.panel.frame_count, 2);
        assert_eq!(panel.owner.hit_mode, values::AUCTION_HIT_MODE);
        assert_eq!(
            panel
                .texts
                .iter()
                .map(|text| text.text.font)
                .collect::<Vec<_>>(),
            values::AUCTION_TEXT_FONTS
        );
        assert_eq!(panel.texts[1].text.group.count, 1);
        assert_eq!(panel.texts[0].text.group.count, 0);
        assert!(
            panel
                .texts
                .iter()
                .flat_map(|text| &text.x)
                .all(Option::is_none)
        );
        let geometry = panel.geometry.as_ref().unwrap();
        let half = (geometry.button[2] - geometry.button[0]) * values::AUCTION_TITLE_BUTTON_FACTOR;
        assert_eq!(
            panel.texts[0].text.bounds,
            [
                geometry.title[0] - half,
                geometry.title[1],
                geometry.title[2] - half,
                geometry.title[3]
            ]
        );
    }
    #[test]
    fn failed_layout_keeps_allocated_visual_and_forbids_registration_or_replay() {
        let mut builder = builder();
        let mut panel = AuctionNotice::begin(&mut builder).unwrap();
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        assert!(
            panel
                .layout(&mut builder, &mut fonts, [ImageRef::Invalid; 4])
                .is_err()
        );
        assert_eq!(panel.phase(), Phase::Failed);
        assert!(panel.toggle.is_some());
        assert_eq!(panel.owner.panel.children.len(), 1);
        assert!(!panel.owner.layout_complete());
        assert!(panel.owner.mark_registered().is_err());
        assert!(
            panel
                .layout(&mut builder, &mut fonts, [ImageRef::Invalid; 4])
                .is_err()
        );
    }
    #[test]
    fn show_toggle_hide_and_reset_reuse_every_owner_and_clear_only_timer() {
        let (mut panel, mut fonts) = panel();
        let toggle = &**panel.toggle.as_ref().unwrap() as *const Visual;
        let texts = panel
            .texts
            .iter()
            .map(|text| &text.text as *const Text)
            .collect::<Vec<_>>();
        let mut trace = Trace::default();
        panel.show(&mut fonts, &input(), &mut trace).unwrap();
        assert_eq!(trace.calls, [Call::Tutorial(values::AUCTION_SHOW_EVENT)]);
        assert_eq!(panel.owner.panel.target, values::AUCTION_COMPACT_FRAME);
        assert_eq!(panel.announced_seconds, Some(-1));
        assert_eq!(panel.texts[0].text.group.count, 1);
        assert_eq!(panel.texts[2].text.group.count, 1);
        panel.show(&mut fonts, &input(), &mut trace).unwrap();
        assert_eq!(trace.calls.len(), 1);
        panel.toggle().unwrap();
        assert_eq!(panel.expanded, 1);
        assert_eq!(panel.owner.panel.target, values::AUCTION_EXPANDED_FRAME);
        panel.reset().unwrap();
        assert_eq!(panel.expanded, 1);
        panel.texts[3].identifier(&mut fonts, 7).unwrap();
        let mut group = PointerGroup::after_constructor(vec![ID], None);
        group.selected = Some(panel.owner.panel.children[0]);
        panel.hide(&mut group, &mut trace).unwrap();
        assert_eq!(group.selected, None);
        assert_eq!(panel.texts[3].text.group.count, 0);
        assert_eq!(panel.texts[0].text.group.count, 1);
        assert_eq!(panel.texts[2].text.group.count, 1);
        assert_eq!(
            trace.calls.last(),
            Some(&Call::Tutorial(values::AUCTION_HIDE_EVENT))
        );
        assert_eq!(toggle, &**panel.toggle.as_ref().unwrap() as *const Visual);
        assert_eq!(
            texts,
            panel
                .texts
                .iter()
                .map(|text| &text.text as *const Text)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn countdown_gates_stop_play_and_text_refresh_follow_native_order() {
        let (mut panel, mut fonts) = panel();
        let mut trace = Trace::default();
        panel.set_auction(2, 1, 73).unwrap();
        panel.ticks = values::AUCTION_TICKS_PER_SECOND + 1;
        panel.beep_sound = 31;
        panel.announced_seconds = Some(-1);
        panel
            .event(1, &mut fonts, true, true, false, &mut trace)
            .unwrap();
        assert_eq!(panel.ticks, values::AUCTION_TICKS_PER_SECOND + 1);
        panel
            .event(1, &mut fonts, false, true, false, &mut trace)
            .unwrap();
        assert_eq!(trace.calls, [Call::Stop(31), Call::Play]);
        assert_eq!(panel.beep_sound, 77);
        assert_eq!(panel.announced_seconds, Some(1));
        assert_eq!(panel.texts[3].text.group.count, 1);
        panel
            .event(4, &mut fonts, false, true, true, &mut trace)
            .unwrap();
        assert_eq!(trace.calls.last(), Some(&Call::Select(2)));
        panel.set_countdown(0).unwrap();
        let count = trace.calls.len();
        panel
            .event(1, &mut fonts, false, true, false, &mut trace)
            .unwrap();
        assert_eq!(trace.calls.len(), count);
    }
    #[test]
    fn failed_refresh_retains_reached_effects_without_callback_replay() {
        let (mut panel, mut fonts) = panel();
        let mut trace = Trace {
            fail_tutorial: true,
            ..Default::default()
        };
        assert!(panel.show(&mut fonts, &input(), &mut trace).is_err());
        assert_eq!(panel.phase(), Phase::Failed);
        assert_eq!(panel.owner.panel.requested, 1);
        assert_eq!(panel.texts[2].text.group.count, 1);
        assert_eq!(panel.owner.panel.promote34b, 0);
        assert!(panel.show(&mut fonts, &input(), &mut trace).is_err());
        assert_eq!(trace.calls.len(), 1);
    }
    #[test]
    fn failed_hide_keeps_group_selection_until_specialized_clear_returns() {
        let (mut panel, mut fonts) = panel();
        let mut trace = Trace::default();
        panel.show(&mut fonts, &input(), &mut trace).unwrap();
        panel.texts[3].identifier(&mut fonts, 8).unwrap();
        let mut group = PointerGroup::after_constructor(vec![ID], None);
        let selected = panel.owner.panel.children[0];
        group.selected = Some(selected);
        trace.fail_tutorial = true;
        assert!(panel.hide(&mut group, &mut trace).is_err());
        assert_eq!(panel.phase(), Phase::Failed);
        assert_eq!(panel.owner.panel.requested, 0);
        assert_eq!(panel.owner.panel.moving, 1);
        assert_eq!(panel.texts[3].text.group.count, 0);
        assert_eq!(group.selected, Some(selected));
        let count = trace.calls.len();
        assert!(panel.hide(&mut group, &mut trace).is_err());
        assert_eq!(trace.calls.len(), count);
    }
    #[test]
    fn containing_owner_registers_only_at_auction_slot_and_retains_real_layout() {
        use crate::intro::camera_live::{
            primitive_factory::primary_construction::Primary,
            ui_graph::{self, ReportInputs},
        };
        let mut seed = builder();
        let mut data = (*seed.data).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(ordinal) = entry.descriptor {
                let mut model = if entry.id == ID {
                    seed.resources.models.remove(&ID).unwrap()
                } else {
                    primitive_factory::tests::model(2)
                };
                model.source.panel = entry.id;
                model.source.path = format!("qx7/mesh-{ordinal}.tm");
                data.models.primary[ordinal as usize] = model.source.path.as_bytes().to_vec();
                models.push(model);
            }
        }
        let mut primary = Primary::new(std::sync::Arc::new(data), models).unwrap();
        let mut fonts = fonts();
        let input = ReportInputs {
            buildings: std::array::from_fn(|_| ui_graph::Building {
                active: 0,
                owner_color: None,
            }),
            properties: std::array::from_fn(|_| ui_graph::Property {
                active: 0,
                excluded: 0,
                title: i32::MAX,
            }),
            titles: vec![],
        };
        primary
            .construct_world(&input, [0; 600], &mut fonts)
            .unwrap();
        assert!(
            primary
                .construct_auction_notice(&mut fonts, [ImageRef::Invalid; 4])
                .is_err()
        );
        assert!(primary.auction_notice().is_none());
        // Predecessor links are an invented boundary fixture, not completed
        // production owners for the panels outside this test's scope.
        primary.group = Some(PointerGroup::after_constructor(
            registration::PRIMARY
                .iter()
                .take_while(|e| e.id != ID)
                .map(|e| e.id)
                .collect(),
            None,
        ));
        primary
            .construct_auction_notice(&mut fonts, [ImageRef::Invalid; 4])
            .unwrap();
        assert_eq!(primary.group().unwrap().links.head, Some(ID));
        assert_eq!(primary.group().unwrap().links.len(), 9);
        assert_eq!(
            primary.auction_notice().unwrap().texts[1].text.group.count,
            1
        );
        assert!(
            primary
                .auction_notice()
                .unwrap()
                .owner
                .require_registered()
                .is_ok()
        );
        assert!(
            primary
                .construct_auction_notice(&mut fonts, [ImageRef::Invalid; 4])
                .is_err()
        );
        assert!(primary.require_complete().is_err());
    }
}
