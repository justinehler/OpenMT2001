//! Retained Clock layout (4281e0), independent of the visible city projection.
use super::{
    typed_panel::{PanelOwner, named},
    *,
};
use crate::intro::camera_live::visual_construction::{ImageRef, Visual};
use crate::ui_text::case_zero_text::Fonts;
use crate::ui_text::images::Images;
use openmt2001::{
    card_panel::{Entry, EntryVisual},
    gameplay_values::panels as values,
};

/// Resources borrowed from the already loaded time-panel assets. Literal
/// bytes are supplied by the containing executable resource owner.
pub struct Input {
    pub images: BTreeMap<usize, ImageRef>,
    pub initial_text: Vec<u8>,
    pub empty: Vec<u8>,
}
impl Input {
    pub fn from_images(
        initial_text: Vec<u8>,
        empty: Vec<u8>,
        images: &Images,
    ) -> Result<Self, String> {
        let mut bank = BTreeMap::new();
        for (i, record) in images.records.iter().enumerate() {
            bank.insert(i, ImageRef::Image(images.id(record.registration)?));
        }
        Ok(Self {
            initial_text,
            empty,
            images: bank,
        })
    }
}
pub fn assign_images(
    visual: &mut Visual,
    bank: &BTreeMap<usize, ImageRef>,
    indices: [Option<usize>; 4],
) -> Result<(), String> {
    for (offset, index) in [0x300, 0x304, 0x308, 0x30c].into_iter().zip(indices) {
        let image = match index {
            Some(i) => *bank
                .get(&i)
                .ok_or("Reached UI image absent from supplied collection")?,
            None => ImageRef::Invalid,
        };
        visual.images.insert(offset, image);
        if offset == 0x300 {
            visual.images.insert(0x348, image);
        }
    }
    visual.images.insert(0x310, ImageRef::Invalid);
    Ok(())
}
pub struct RetainedText {
    pub text: Text,
    pub x: Vec<Option<i16>>,
}
impl RetainedText {
    fn new() -> Self {
        Self {
            text: Text::normal_fields(),
            x: Vec::new(),
        }
    }
    fn literal(&mut self, fonts: &mut Fonts, bytes: &[u8]) -> Result<(), String> {
        self.text.reset_unaligned(&mut self.x)?;
        self.text.literal441770_unaligned(fonts, bytes, &mut self.x)
    }
}
/// Image indices address the supplied UI collection; these are never modern
/// renderer handles or fabricated native pointers.
pub struct Icon {
    pub slot: u32,
    pub bounds: [f32; 4],
    pub visual: Visual,
    pub textures: [Option<usize>; 4], // normal, pressed, disabled, hover
    pub shown: bool,
    pub tooltip: Option<u32>,
    pub mode: u32,
}
pub struct CurrencyText<'a> {
    pub raw_symbol: &'a [u8],
    pub suffix: bool,
}
impl CurrencyText<'_> {
    fn format(&self, amount: f32) -> Result<Vec<u8>, String> {
        let mut text = Vec::new();
        if amount < 0. {
            text.push(b'-');
        }
        if !self.suffix {
            text.extend_from_slice(self.raw_symbol);
        }
        text.extend(crate::ui::decimal2(amount.abs())?.bytes());
        if self.suffix {
            text.extend_from_slice(self.raw_symbol);
        }
        Ok(text)
    }
}
pub struct Clock {
    pub owner: PanelOwner,
    pub labels: [RetainedText; 3],
    pub regions: [[f32; 4]; 12],
    pub icons: Vec<Box<Icon>>,
    pub widget: openmt2001::time_panel::Widget,
    pub chance: EntryVisual,
    pub events: Vec<Event>,
    pub failed: bool,
    images: BTreeMap<usize, ImageRef>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Embedded(u8),
    Region(u8),
    Label(u8),
    Icon(u8),
    Reset,
    Show,
    Hide,
    Tick,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Options,
    ScenarioReminder,
    OpenCard,
}
impl Clock {
    /// Birth precedes binding/layout. Retaining this object before layout
    /// preserves reached child/text effects when a supplied resource refuses.
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Self::begin_for(builder, PanelId::Clock)
    }
    pub(crate) fn begin_for(builder: &mut Builder, id: PanelId) -> Result<Self, String> {
        if !matches!(id, PanelId::Clock | PanelId::Auction(5)) {
            return Err("Clock identity requires its actual registration".into());
        }
        let owner = PanelOwner::bind(builder, id, 0x9b0, None)?;
        let regions = crate::time_panel::retained_regions(|name| named(builder, id, name))?;
        Ok(Self {
            owner,
            labels: std::array::from_fn(|_| RetainedText::new()),
            regions,
            icons: Vec::new(),
            widget: openmt2001::time_panel::Widget::default(),
            // Static storage supplies the unwritten blink preimage.
            chance: EntryVisual {
                textures: values::CLOCK_CHANCE_IMAGES,
                reset: false,
                blink: 0,
            },
            events: (0..3).map(Event::Embedded).collect(),
            failed: false,
            images: BTreeMap::new(),
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.failed || !self.icons.is_empty() || self.events.len() != self.labels.len() {
            return Err("Clock layout cannot replay".into());
        }
        let result = self
            .layout_inner(input, fonts)
            .and_then(|()| self.owner.finish_layout(builder));
        self.failed = result.is_err();
        result
    }
    fn layout_inner(&mut self, input: &Input, fonts: &mut Fonts) -> Result<(), String> {
        self.images = input.images.clone();
        for i in 0..self.regions.len() {
            self.events.push(Event::Region(i as u8));
        }
        for (i, &(region, style)) in values::CLOCK_LABEL_LAYOUT.iter().enumerate() {
            let label = &mut self.labels[i];
            label.text.style440650(style, values::CLOCK_TEXT_INSET, 0);
            label.text.extent440900(self.regions[region])?;
            label.text.set_font(fonts, values::CLOCK_TEXT_FONT)?;
            label.text.line_mode = 1;
            label.literal(fonts, &input.initial_text)?;
            self.events.push(Event::Label(i as u8));
        }
        for (i, &(region, textures, identifier, tooltip)) in
            values::CLOCK_ICON_LAYOUT.iter().enumerate()
        {
            self.icons.push(Box::new(Icon {
                slot: i as u32,
                bounds: self.regions[region],
                visual: Visual::normal_fields(),
                textures: textures.map(|v| (v != usize::MAX).then_some(v)),
                shown: false,
                tooltip: None,
                mode: values::CLOCK_ICON_MODE,
            }));
            self.owner.child(i as u32);
            self.events.push(Event::Icon(i as u8));
            let icon = self.icons.last_mut().unwrap();
            icon.visual.initialize442600(icon.bounds)?;
            assign_images(&mut icon.visual, &self.images, icon.textures)?;
            icon.visual.scalars.insert(0x13c, values::CLOCK_ICON_MODE);
            if let Some(id) = identifier {
                icon.visual.caption_identifier442960(fonts, id)?;
            } else {
                icon.visual.caption_literal442a20(fonts, &input.empty)?;
            }
            icon.visual.caption.extent440900(icon.bounds)?;
            icon.visual
                .caption
                .set_font(fonts, values::CLOCK_ICON_FONT)?;
            icon.visual
                .caption
                .style440650(values::CLOCK_ICON_STYLE, -999, -999);
            icon.shown = true;
            icon.tooltip = tooltip;
        }
        self.reset_fields();
        Ok(())
    }
    /// Per-instance reset leaves shared cash animation and blink phase intact.
    fn reset_fields(&mut self) {
        self.widget.last_amount = 0.;
        self.widget.cash_icon_phase = 0;
        self.widget.text_amount = None;
        self.chance.reset = false;
        self.events.push(Event::Reset);
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        if self.failed {
            return Err("Clock failed lifecycle cannot replay".into());
        }
        self.reset_fields();
        Ok(())
    }
    pub fn show(
        &mut self,
        runtime: &mut openmt2001::time_panel::Runtime,
        actual: f32,
        character: usize,
        fonts: &mut Fonts,
        name: &[u8],
        currency: &CurrencyText<'_>,
        time: &[u8],
    ) -> Result<(), String> {
        let result = self.show_inner(runtime, actual, character, fonts, name, currency, time);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn show_inner(
        &mut self,
        runtime: &mut openmt2001::time_panel::Runtime,
        actual: f32,
        character: usize,
        fonts: &mut Fonts,
        name: &[u8],
        currency: &CurrencyText<'_>,
        time: &[u8],
    ) -> Result<(), String> {
        if self.failed || self.icons.len() != values::CLOCK_ICON_LAYOUT.len() {
            return Err("Clock requires completed layout".into());
        }
        if !self.owner.begin_show()? {
            return Ok(());
        }
        self.widget.visible = true;
        self.widget.last_amount = values::CLOCK_CASH_INVALID;
        let base = values::CHARACTER_STYLES
            .rows
            .get(character)
            .ok_or("Clock character outside supplied styles")?
            .auction_portrait as usize;
        self.icons[1].textures = [Some(base), Some(base + 2), None, Some(base + 1)];
        assign_images(
            &mut self.icons[1].visual,
            &self.images,
            [Some(base), Some(base + 2), None, Some(base + 1)],
        )?;
        self.events.push(Event::Show);
        self.refresh(runtime, actual, fonts, name, currency, time)?;
        self.owner.finish_show();
        Ok(())
    }
    fn refresh(
        &mut self,
        runtime: &mut openmt2001::time_panel::Runtime,
        actual: f32,
        fonts: &mut Fonts,
        name: &[u8],
        currency: &CurrencyText<'_>,
        time: &[u8],
    ) -> Result<(), String> {
        let result = (|| {
            self.labels[0].literal(fonts, name)?;
            if let Some(color) = runtime.initialize(actual, &mut self.widget)? {
                self.labels[1].literal(fonts, &currency.format(self.widget.last_amount)?)?;
                self.labels[1].text.colors.fill(color as u8);
            }
            self.labels[2].literal(fonts, time)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Clock failed lifecycle cannot replay".into());
        }
        if self.owner.hide(group)? {
            self.widget.visible = false;
            self.events.push(Event::Hide);
        }
        Ok(())
    }
    pub fn tick(
        &mut self,
        runtime: &mut openmt2001::time_panel::Runtime,
        actual: f32,
        entry: Entry,
        debt: bool,
        fonts: &mut Fonts,
        name: &[u8],
        currency: &CurrencyText<'_>,
        time: &[u8],
    ) -> Result<(), String> {
        let result = self.tick_inner(runtime, actual, entry, debt, fonts, name, currency, time);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    /// Typed handoff to the containing menu/modal/card command consumer.
    pub fn action(&self, event: u32, slot: u32, entry: Entry) -> Result<Option<Action>, String> {
        self.owner.require_registered()?;
        if self.failed {
            return Err("Clock failed lifecycle cannot replay".into());
        }
        Ok(if event == 12 {
            match slot {
                0 => Some(Action::Options),
                1 => Some(Action::ScenarioReminder),
                2 if matches!(entry.mode, 1 | 2) => Some(Action::OpenCard),
                _ => None,
            }
        } else {
            None
        })
    }
    fn tick_inner(
        &mut self,
        runtime: &mut openmt2001::time_panel::Runtime,
        actual: f32,
        entry: Entry,
        debt: bool,
        fonts: &mut Fonts,
        name: &[u8],
        currency: &CurrencyText<'_>,
        time: &[u8],
    ) -> Result<(), String> {
        if self.failed {
            return Err("Clock failed lifecycle cannot replay".into());
        }
        self.owner.require_registered()?;
        if !self.owner.panel.body() || self.owner.panel.block34c != 0 {
            return Ok(());
        }
        self.chance.tick(entry);
        self.icons[2].shown = entry.enabled;
        self.icons[2].textures = self.chance.textures.map(Some);
        assign_images(
            &mut self.icons[2].visual,
            &self.images,
            self.chance.textures.map(Some),
        )?;
        self.widget.cash_icon_phase = if debt {
            self.widget.cash_icon_phase.wrapping_sub(1)
        } else {
            0
        };
        self.events.push(Event::Tick);
        self.refresh(runtime, actual, fonts, name, currency, time)
    }
}

impl Primary {
    /// Later layouts cannot skip any missing earlier containing registration.
    pub fn construct_clock(&mut self, input: &Input, fonts: &mut Fonts) -> Result<(), String> {
        if self.clock.is_some() || self.phase == Phase::Failed {
            return Err("Clock construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .map(|g| g.links.len())
            .ok_or("D must register first")?;
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::Clock) {
            return Err("Clock construction requires Primary registration slot 11".into());
        }
        let result = (|| {
            self.clock = Some(Clock::begin(&mut self.builder)?);
            let clock = self.clock.as_mut().unwrap();
            clock.layout(&mut self.builder, input, fonts)?;
            // Same ordered registration boundary used by every typed panel.
            let mut clock = self.clock.take().unwrap();
            let result = self.register_panel(&mut clock.owner);
            self.clock = Some(clock);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn clock(&self) -> Option<&Clock> {
        self.clock.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::group_dispatch::Links;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    use crate::ui_text::case_zero_text::fixtures;
    fn fonts() -> Fonts {
        let mut f = fixtures::fonts();
        let base = f.fonts[&0].clone();
        f.fonts.insert(values::CLOCK_TEXT_FONT, base.clone());
        f.fonts.insert(values::CLOCK_ICON_FONT, base);
        f
    }
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/source-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn glyphs(raw: &[u8]) -> Vec<u8> {
        raw.iter().map(|b| b.wrapping_sub(32)).collect()
    }
    fn regions() -> [[f32; 4]; 12] {
        std::array::from_fn(|i| [i as f32, 3., 150. + i as f32, 40.])
    }
    fn input() -> Input {
        Input {
            images: (0..400).map(|i| (i, ImageRef::Invalid)).collect(),
            initial_text: b"seed".to_vec(),
            empty: Vec::new(),
        }
    }
    fn clock() -> (Primary, Clock, Fonts) {
        let mut p = primary();
        let mut c = Clock::begin(&mut p.builder).unwrap();
        c.regions = regions();
        let mut f = fonts();
        c.layout(&mut p.builder, &input(), &mut f).unwrap();
        (p, c, f)
    }
    /// Isolate the registration frontier: earlier panel products are not
    /// manufactured by this structural test and no complete graph is claimed.
    fn frontier(p: &mut Primary, count: usize) {
        let ids = registration::PRIMARY[..count]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>();
        p.group = Some(PointerGroup {
            enabled: 0,
            blocks_input: 0,
            links: Links::synthetic_draw_order(&ids),
            dwell: None,
            selected: None,
            hovered: None,
            key_target: None,
        });
    }
    #[test]
    fn construction_order_descriptor_and_slot_are_exact() {
        let (mut p, mut c, _) = clock();
        assert_eq!(c.owner.id, PanelId::Clock);
        assert_eq!(
            c.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Clock)
        );
        assert_eq!(registration::PRIMARY[11].id, c.owner.id);
        assert!(matches!(
            registration::PRIMARY[11].descriptor,
            registration::Descriptor::Model(5)
        ));
        let expected = (0..3)
            .map(Event::Embedded)
            .chain((0..12).map(Event::Region))
            .chain((0..3).map(Event::Label))
            .chain((0..3).map(Event::Icon))
            .chain([Event::Reset])
            .collect::<Vec<_>>();
        assert_eq!(c.events, expected);
        assert_eq!(c.owner.panel.children.len(), c.icons.len());
        assert_eq!(c.owner.panel.requested, 0);
        assert!(c.owner.require_registered().is_err());
        frontier(&mut p, 10);
        assert!(p.register_panel(&mut c.owner).is_err());
        assert_eq!(p.group().unwrap().links.len(), 10);
        frontier(&mut p, 11);
        p.register_panel(&mut c.owner).unwrap();
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::Clock));
        assert_eq!(p.group().unwrap().links.tail, Some(PanelId::D));
        assert_eq!(p.group().unwrap().links.len(), 12);
        assert!(p.register_panel(&mut c.owner).is_err());
        assert!(p.require_complete().is_err());
    }
    #[test]
    fn labels_and_children_survive_show_hide_reset() {
        let (mut p, mut c, mut f) = clock();
        frontier(&mut p, 11);
        p.register_panel(&mut c.owner).unwrap();
        let children = c
            .icons
            .iter()
            .map(|i| &**i as *const Icon)
            .collect::<Vec<_>>();
        let rows = c
            .labels
            .iter()
            .map(|l| l.text.group.row(0).unwrap().to_vec())
            .collect::<Vec<_>>();
        assert!(rows.iter().all(|r| r == &glyphs(b"seed")));
        let mut runtime = openmt2001::time_panel::Runtime {
            amount: 7.,
            remaining: 0,
            ..Default::default()
        };
        let currency = CurrencyText {
            raw_symbol: b"Q",
            suffix: false,
        };
        c.chance.blink = 55;
        c.show(
            &mut runtime,
            7.,
            0,
            &mut f,
            b"invented",
            &currency,
            b"clock",
        )
        .unwrap();
        assert_eq!(c.labels[0].text.group.row(0).unwrap(), glyphs(b"invented"));
        assert_eq!(c.labels[1].text.group.row(0).unwrap(), glyphs(b"Q7.00"));
        c.show(
            &mut runtime,
            7.,
            0,
            &mut f,
            b"ignored",
            &currency,
            b"ignored",
        )
        .unwrap();
        assert_eq!(c.labels[0].text.group.row(0).unwrap(), glyphs(b"invented"));
        p.group.as_mut().unwrap().selected = Some(c.owner.panel.children[0]);
        c.hide(p.group.as_mut().unwrap()).unwrap();
        assert_eq!(p.group().unwrap().selected, None);
        c.reset().unwrap();
        assert_eq!(c.chance.blink, 55);
        assert_eq!(runtime.amount, 7.);
        assert_eq!(c.widget.last_amount, 0.);
        assert_eq!(
            children,
            c.icons
                .iter()
                .map(|i| &**i as *const Icon)
                .collect::<Vec<_>>()
        );
        assert!(c.layout(&mut p.builder, &input(), &mut f).is_err());
    }
    #[test]
    fn tick_uses_retained_children_and_respects_body_gate() {
        let (mut p, mut c, mut f) = clock();
        frontier(&mut p, 11);
        p.register_panel(&mut c.owner).unwrap();
        let mut runtime = openmt2001::time_panel::Runtime::default();
        let currency = CurrencyText {
            raw_symbol: b"Z",
            suffix: true,
        };
        let entry = Entry {
            enabled: false,
            mode: 1,
            target: false,
        };
        let before = c.events.clone();
        c.tick(
            &mut runtime,
            0.,
            entry,
            true,
            &mut f,
            b"hidden",
            &currency,
            b"hidden",
        )
        .unwrap();
        assert_eq!(c.events, before);
        c.show(&mut runtime, 0., 0, &mut f, b"name", &currency, b"time")
            .unwrap();
        c.owner.panel.moving = 0;
        c.tick(
            &mut runtime,
            0.,
            entry,
            true,
            &mut f,
            b"next",
            &currency,
            b"later",
        )
        .unwrap();
        assert_eq!(c.widget.cash_icon_phase, -1);
        assert!(!c.icons[2].shown);
        assert_eq!(c.labels[0].text.group.row(0).unwrap(), glyphs(b"next"));
        assert_eq!(c.icons.len(), 3);
        assert_eq!(c.action(12, 0, entry).unwrap(), Some(Action::Options));
        assert_eq!(
            c.action(12, 1, entry).unwrap(),
            Some(Action::ScenarioReminder)
        );
        assert_eq!(c.action(12, 2, entry).unwrap(), Some(Action::OpenCard));
        assert_eq!(c.action(12, 2, Entry { mode: 0, ..entry }).unwrap(), None);
    }
    #[test]
    fn partial_failure_retains_reached_owners_and_refuses_replay() {
        let mut p = primary();
        let mut c = Clock::begin(&mut p.builder).unwrap();
        c.regions = regions();
        let mut f = fonts();
        f.fonts.remove(&values::CLOCK_ICON_FONT);
        assert!(c.layout(&mut p.builder, &input(), &mut f).is_err());
        assert_eq!(c.icons.len(), 1);
        assert_eq!(c.labels[2].text.group.row(0).unwrap(), glyphs(b"seed"));
        assert!(!c.owner.layout_complete());
        assert!(c.layout(&mut p.builder, &input(), &mut f).is_err());
        frontier(&mut p, 11);
        assert!(p.register_panel(&mut c.owner).is_err());
    }
    #[test]
    fn containing_constructor_cannot_skip_prior_panels() {
        let mut p = primary();
        assert!(p.construct_clock(&input(), &mut fonts()).is_err());
        assert!(p.clock().is_none());
        frontier(&mut p, 11);
        // This catalog has no named Clock regions; a reached layout failure
        // retains the typed owner and closes construction instead of inventing geometry.
        assert!(p.construct_clock(&input(), &mut fonts()).is_err());
        assert!(p.clock().is_some());
        assert_eq!(p.phase(), Phase::Failed);
        assert!(p.clock().unwrap().owner.require_registered().is_err());
        assert!(p.construct_clock(&input(), &mut fonts()).is_err());
    }
}
