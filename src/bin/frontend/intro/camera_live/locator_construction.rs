//! Retained H business-locator constructor, beginning at 40b760.
//! This owner is distinct from C's city/locator pages and the visible renderer.
use super::{
    clock_construction::{Input, assign_images},
    typed_panel::*,
    *,
};
use crate::intro::camera_live::visual_construction::Visual;

/// Source region slots retain the two unwritten holes as None. Names identify
/// resources in the caller's model; they are never captions or language text.
pub(super) fn regions(
    mut resolve: impl FnMut(&str) -> Result<[f32; 4], String>,
) -> Result<[Option<[f32; 4]>; values::LOCATOR_REGIONS], String> {
    let names = [
        Some("BAP_COM_TOP_TITLE_AREA"),
        Some("BAP_COM_BACKING"),
        Some("BAP_COM_TOPBLUE_BACKING"),
        Some("BAP_COM_PREV"),
        Some("BAP_COM_NEXT"),
        Some("BAP_COM_BUSINESS_DROP_LABEL"),
        Some("BAP_COM_DROP_DOWN_BUTTON"),
        Some("BAP_COM_HOURS_LABEL"),
        Some("BAP_COM_COMMODIDTY_TITLE"),
        None,
        Some("BAP_COM_RENT_TITLE"),
        Some("BAP_COM_CURRENT_TITLE"),
        Some("BAP_COM_TOTALRENT_TITLE"),
        Some("BAP_COM_POTENTIALRENT_TITLE"),
        Some("BAP_COM_COMMODITY_LIST"),
        None,
        Some("BAP_COM_RENT_LIST"),
        Some("BAP_COM_TENNANTS_LIST"),
        Some("BAP_COM_TOTALRENT_LIST"),
        Some("BAP_COM_POTENTIALRENT_LIST"),
        Some("BAP_COM_BOTTOM_AREA"),
        Some("BAP_COM_OK_BUTTON"),
        Some("BAP_COM_APPLY_BUTTON"),
        Some("BAP_COM_TENNANTS_TYPE_LEFT"),
        Some("BAP_COM_TENNANTS_TYPE_AREA"),
        Some("BAP_COM_TENNANTS_TYPE_RIGHT"),
        Some("BAP_COM_TOTALRENT_TYPE_LEFT"),
        Some("BAP_COM_TOTALRENT_TYPE_AREA"),
        Some("BAP_COM_TOTALRENT_TYPE_RIGHT"),
        Some("BAP_COM_COMM_ICON_ROW1"),
        Some("BAP_COM_RENT_ROW1_LEFT"),
        Some("BAP_COM_RENT_ROW1_RIGHT"),
    ];
    let mut out = [None; values::LOCATOR_REGIONS];
    for (slot, name) in names.into_iter().enumerate() {
        if let Some(name) = name {
            out[slot] = Some(resolve(name)?);
        }
    }
    Ok(out)
}

pub struct Control {
    pub key: u32,
    pub visual: Visual,
    pub visible: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Born,
    Labels,
    Controls,
    Complete,
    Failed,
}
pub struct Locator {
    pub owner: PanelOwner,
    pub regions: [Option<[f32; 4]>; values::LOCATOR_REGIONS],
    pub labels: [RetainedText; values::LOCATOR_TEXTS],
    pub controls: Vec<Box<Control>>,
    pub stage: Stage,
    pub composite: Option<Box<Composite>>,
    pub ratio_modes: [u8; 2],
    pub remembered: Option<usize>,
    pub publications: BTreeMap<Publication, WidgetId>,
}
impl Locator {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::H, values::LOCATOR_OWNER_SPAN, None)?,
            regions: [None; values::LOCATOR_REGIONS],
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            controls: Vec::new(),
            stage: Stage::Born,
            composite: None,
            ratio_modes: [0; 2],
            remembered: None,
            publications: BTreeMap::new(),
        })
    }
    fn bounds(&self, slot: usize) -> Result<[f32; 4], String> {
        self.regions
            .get(slot)
            .copied()
            .flatten()
            .ok_or("Locator region has no reached writer".into())
    }
    /// A separately verifiable constructor prefix. It cannot register or show
    /// until the specialized composite and final toggle writes are installed.
    pub fn layout_prefix(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.stage != Stage::Born {
            return Err("Locator prefix cannot replay".into());
        }
        let result = self.prefix_inner(builder, input, fonts);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn prefix_inner(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.regions = regions(|name| named(builder, self.owner.id, name))?;
        for (index, region, style, x, y, identifier) in values::LOCATOR_LABEL_LAYOUT {
            let bounds = self.bounds(region)?;
            let label = &mut self.labels[index];
            label.text.style440650(style, x, y);
            label.text.extent440900(bounds)?;
            label.text.set_font(fonts, values::LOCATOR_FONT)?;
            label.clear()?;
            label.text.line_mode = 1;
            if let Some(id) = identifier {
                label.identifier(fonts, id)?;
            } else {
                label
                    .text
                    .literal441770_unaligned(fonts, &input.empty, &mut label.x)?;
            }
        }
        self.stage = Stage::Labels;
        for (key, region) in values::LOCATOR_CONTROL_REGIONS.into_iter().enumerate() {
            let bounds = self.bounds(region)?;
            self.owner.child(key as u32);
            self.controls.push(Box::new(Control {
                key: key as u32,
                visual: Visual::normal_fields(),
                visible: false,
            }));
            let row = self.controls.last_mut().unwrap();
            row.visual.initialize442600(bounds)?;
            assign_images(
                &mut row.visual,
                &input.images,
                values::LOCATOR_CONTROL_IMAGES[key],
            )?;
            row.visual
                .scalars
                .insert(0x13c, values::LOCATOR_CONTROL_MODE);
            if let Some(id) = values::LOCATOR_CONTROL_TEXT[key] {
                row.visual.caption_identifier442960(fonts, id)?;
            } else {
                row.visual.caption_literal442a20(fonts, &input.empty)?;
            }
            row.visual.caption.extent440900(bounds)?;
            row.visual.caption.set_font(fonts, values::LOCATOR_FONT)?;
            row.visual.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            row.visible = true;
        }
        for row in &mut self.controls[8..] {
            row.visual.scalars.insert(0x13c, values::LOCATOR_RENT_MODE);
        }
        self.stage = Stage::Controls;
        Ok(())
    }
}

/// The drop-down is an allocated subtype, with two embedded Texts and its own
/// boxed Visual child. Its key zero must not alias the first panel Visual.
pub struct Composite {
    pub id: WidgetId,
    pub bounds: [f32; 4],
    pub primary: RetainedText,
    pub secondary: RetainedText,
    pub child: Box<Control>,
    pub child_id: WidgetId,
    pub entries: Vec<Entry>,
    pub chosen: usize,
    pub hover: usize,
    pub open: bool,
    pub locked: bool,
    pub visible: bool,
}
pub struct Entry {
    pub business: usize,
    pub caption: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Publication {
    Close,
    TenantLeft,
    TenantRight,
    TotalLeft,
    TotalRight,
    RentLeft,
    RentRight,
}
pub struct Resources {
    pub controls: Input,
    /// Supplied executable-resource sample used transiently by43f150 before
    /// the source reset clears both embedded Texts.
    pub composite_sample: Vec<u8>,
}
pub struct OwnerUpdate {
    pub local_owner: bool,
    pub caption: Vec<u8>,
}
pub struct BusinessList {
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
}
/// External world/formatting effects remain synchronous. The panel owns and
/// updates its actual Texts, controls and selection; the host owns simulation,
/// language formatting, camera and toolbar state.
pub trait Host {
    fn selected(&mut self) -> Result<Option<usize>, String>;
    fn owner_update(&mut self) -> Result<OwnerUpdate, String>;
    fn business_list(&mut self) -> Result<BusinessList, String>;
    fn metrics(&mut self, modes: [u8; 2]) -> Result<[Vec<u8>; 4], String>;
    fn select_business(&mut self, business: usize) -> Result<(), String>;
    fn adjust_rent(&mut self, increase: bool) -> Result<(), String>;
    fn queue_notices(&mut self) -> Result<(), String>;
    fn present_toolbar(&mut self) -> Result<(), String>;
}
impl Locator {
    pub fn finish(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.stage != Stage::Controls {
            return Err("Locator completion requires the unreplayed prefix".into());
        }
        let result = self.finish_inner(builder, input, fonts);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn finish_inner(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let id = WidgetId {
            panel: self.owner.id,
            kind: WidgetKind::PrimaryComposite(0),
        };
        self.owner.panel.children.push(id);
        self.owner.events.push(ConstructionEvent::Child(0));
        let bounds = self.bounds(6)?;
        let text_bounds = self.bounds(5)?;
        self.composite = Some(Box::new(Composite {
            id,
            bounds,
            primary: RetainedText::new(text_bounds),
            secondary: RetainedText::new([0.; 4]),
            child_id: WidgetId {
                panel: self.owner.id,
                kind: WidgetKind::PrimaryCompositeChild(0),
            },
            child: Box::new(Control {
                key: 0,
                visual: Visual::normal_fields(),
                visible: true,
            }),
            entries: Vec::new(),
            chosen: 0,
            hover: 0,
            open: false,
            locked: false,
            visible: true,
        }));
        let c = self.composite.as_mut().unwrap();
        c.child.visual.initialize442600(bounds)?;
        c.secondary.text.depth = values::LOCATOR_COMPOSITE_DEPTH;
        c.secondary.text.line_mode = 0;
        c.secondary.text.set_font(fonts, 0)?;
        c.primary.text.visible = 1;
        c.primary.clear()?;
        c.primary
            .text
            .literal441770_unaligned(fonts, &input.composite_sample, &mut c.primary.x)?;
        assign_images(
            &mut c.child.visual,
            &input.controls.images,
            values::LOCATOR_COMPOSITE_IMAGES,
        )?;
        c.primary.clear()?;
        c.secondary.clear()?;
        c.visible = false;
        self.ratio_modes = [0; 2];
        // Native writes total first, then tenant, replacing their earlier label.
        for which in [1, 0] {
            self.toggle_text(which, fonts)?;
        }
        for (publication, slot) in [
            (Publication::Close, 2),
            (Publication::TenantRight, 5),
            (Publication::TenantLeft, 4),
            (Publication::TotalRight, 7),
            (Publication::TotalLeft, 6),
            (Publication::RentRight, 9),
            (Publication::RentLeft, 8),
        ] {
            self.publications
                .insert(publication, self.owner.panel.children[slot]);
        }
        self.owner.finish_layout(builder)?;
        self.stage = Stage::Complete;
        Ok(())
    }
    fn admitted(&self) -> Result<(), String> {
        if self.stage != Stage::Complete {
            return Err("Locator requires a completed healthy owner".into());
        }
        self.owner.require_registered()
    }
    fn toggle_text(&mut self, which: usize, fonts: &mut Fonts) -> Result<(), String> {
        let bounds = self.bounds(values::LOCATOR_RATIO_REGIONS[which])?;
        let label = &mut self.labels[values::LOCATOR_RATIO_LABELS[which]];
        label.text.style440650(values::PANEL_CENTER_STYLE, 0, 0);
        label.text.extent440900(bounds)?;
        label.text.set_font(fonts, values::LOCATOR_FONT)?;
        label.clear()?;
        label.text.line_mode = 1;
        label.identifier(
            fonts,
            values::LOCATOR_RATIO_TEXT[self.ratio_modes[which] as usize],
        )
    }
    fn literal(label: &mut RetainedText, fonts: &mut Fonts, raw: &[u8]) -> Result<(), String> {
        label.clear()?;
        label.text.literal441770_unaligned(fonts, raw, &mut label.x)
    }
    fn refresh_owner(&mut self, host: &mut impl Host, fonts: &mut Fonts) -> Result<(), String> {
        let update = host.owner_update()?;
        for row in &mut self.controls[8..] {
            row.visual
                .scalars
                .insert(0x333, u32::from(!update.local_owner));
            if !update.local_owner {
                row.visual.scalars.insert(0x335, 0);
            }
        }
        Self::literal(&mut self.labels[1], fonts, &update.caption)
    }
    fn refresh_list(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        let c = self.composite.as_mut().ok_or("Locator composite absent")?;
        c.primary.clear()?;
        c.secondary.clear()?;
        c.entries.clear();
        c.chosen = 0;
        let list = host.business_list()?;
        for entry in list
            .entries
            .into_iter()
            .take(values::LOCATOR_COMPOSITE_CAPACITY)
        {
            c.secondary
                .text
                .literal441770_unaligned(fonts, &entry.caption, &mut c.secondary.x)?;
            c.entries.push(entry);
        }
        if let Some(row) = list.selected {
            self.choose(row, host, fonts, group)?;
        }
        Ok(())
    }
    fn choose(
        &mut self,
        row: usize,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        let c = self.composite.as_mut().ok_or("Locator composite absent")?;
        let entry = c
            .entries
            .get(row)
            .ok_or("Locator selection leaves retained entries")?;
        c.chosen = row;
        Self::literal(&mut c.primary, fonts, &entry.caption)?;
        let business = entry.business;
        host.select_business(business)?;
        self.refresh_owner(host, fonts)?;
        self.refresh_metrics(host, fonts, group)
    }
    fn refresh_metrics(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if host.selected()?.is_none() {
            return self.hide_inner(host, group);
        }
        let rows = host.metrics(self.ratio_modes)?;
        for (i, raw) in rows.into_iter().enumerate() {
            let bounds = self.bounds(values::LOCATOR_METRIC_REGIONS[i])?;
            let label = &mut self.labels[values::LOCATOR_METRIC_LABELS[i]];
            label.text.style440650(values::PANEL_CENTER_STYLE, 0, 0);
            label.text.extent440900(bounds)?;
            label.text.set_font(fonts, values::LOCATOR_FONT)?;
            label.text.line_mode = 0;
            Self::literal(label, fonts, &raw)?;
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.admitted()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            if host.selected()?.is_none() {
                return self.hide_inner(host, group);
            }
            self.controls[3].visual.scalars.insert(0x333, 1);
            self.controls[3].visual.scalars.insert(0x335, 0);
            self.refresh_owner(host, fonts)?;
            self.refresh_list(host, fonts, group)?;
            self.refresh_metrics(host, fonts, group)?;
            self.owner.finish_show();
            Ok(())
        })();
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn hide_inner(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            host.queue_notices()?;
            host.present_toolbar()?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        self.admitted()?;
        let result = self.hide_inner(host, group);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    /// The specialized update/clear-selection slots are RET. Reset never
    /// reconstructs children or clears the two metric modes.
    pub fn reset(&mut self) -> Result<(), String> {
        self.admitted()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        event: u32,
        detail: u32,
        selection: u32,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.admitted()?;
        let result = self.event_inner(event, detail, selection, host, fonts, group);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn event_inner(
        &mut self,
        event: u32,
        detail: u32,
        selection: u32,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        let Some(selected) = host.selected()? else {
            return self.hide_inner(host, group);
        };
        match event {
            1 => {
                if self.remembered != Some(selected) {
                    self.remembered = Some(selected);
                    self.refresh_owner(host, fonts)?;
                    self.refresh_list(host, fonts, group)?;
                }
                return Ok(());
            }
            11 => {}
            12 => match detail {
                0 | 1 => {
                    let c = self.composite.as_ref().unwrap();
                    if !c.entries.is_empty() {
                        let next = (c.chosen + if detail == 0 { c.entries.len() - 1 } else { 1 })
                            % c.entries.len();
                        self.choose(next, host, fonts, group)?;
                    }
                }
                2 => self.hide_inner(host, group)?,
                3 => {
                    self.controls[3].visual.scalars.insert(0x333, 1);
                    self.controls[3].visual.scalars.insert(0x335, 0);
                    host.queue_notices()?;
                }
                4..=7 => {
                    let which = ((detail - 4) / 2) as usize;
                    self.ratio_modes[which] = self.ratio_modes[which].wrapping_sub(1) & 1;
                    self.toggle_text(which, fonts)?;
                }
                8 | 9 => {
                    host.adjust_rent(detail == 9)?;
                    self.controls[3].visual.scalars.insert(0x333, 0);
                }
                _ => {}
            },
            27 if selection != u32::MAX => {
                return self.choose(selection as usize, host, fonts, group);
            }
            _ => return Ok(()),
        }
        self.refresh_metrics(host, fonts, group)
    }
}
impl Primary {
    pub fn construct_locator(
        &mut self,
        resources: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.locator.is_some() || self.phase == Phase::Failed {
            return Err("Locator construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .ok_or("D must register first")?
            .links
            .len();
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::H) {
            return Err("Locator requires Primary registration slot 5".into());
        }
        let result = (|| {
            self.locator = Some(Locator::begin(&mut self.builder)?);
            let l = self.locator.as_mut().unwrap();
            l.layout_prefix(&mut self.builder, &resources.controls, fonts)?;
            l.finish(&mut self.builder, resources, fonts)?;
            let mut l = self.locator.take().unwrap();
            let result = self.register_panel(&mut l.owner);
            self.locator = Some(l);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn show_locator(&mut self, host: &mut impl Host, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.locator.as_mut().ok_or("Locator absent")?.show(
            host,
            fonts,
            self.group.as_mut().ok_or("Primary absent")?,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_locator(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .locator
            .as_mut()
            .ok_or("Locator absent")?
            .hide(host, self.group.as_mut().ok_or("Primary absent")?);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn locator_event(
        &mut self,
        event: u32,
        detail: u32,
        selection: u32,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.locator.as_mut().ok_or("Locator absent")?.event(
            event,
            detail,
            selection,
            host,
            fonts,
            self.group.as_mut().ok_or("Primary absent")?,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn reset_locator(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.locator.as_mut().ok_or("Locator absent")?.reset()
    }
    pub fn locator(&self) -> Option<&Locator> {
        self.locator.as_ref()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    use crate::ui_text::case_zero_text::fixtures;
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/harbor-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                if entry.id == PanelId::H {
                    regions(|name| {
                        let mut record = [0; 35];
                        record[..name.len()].copy_from_slice(name.as_bytes());
                        record[33] = 1;
                        model.records35.push(record);
                        Ok([2., 4., 120., 42.])
                    })
                    .unwrap();
                }
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn fonts() -> Fonts {
        let mut f = fixtures::fonts();
        let base = f.fonts[&0].clone();
        f.fonts.insert(values::LOCATOR_FONT, base);
        f
    }
    fn input() -> Input {
        Input {
            images: (0..400)
                .map(|i| {
                    (
                        i,
                        super::super::super::super::visual_construction::ImageRef::Invalid,
                    )
                })
                .collect(),
            initial_text: b"quartz".to_vec(),
            empty: Vec::new(),
        }
    }
    #[test]
    fn prefix_retains_embedded_texts_and_allocated_order_without_registering() {
        let mut p = primary();
        let mut l = Locator::begin(&mut p.builder).unwrap();
        let mut f = fonts();
        l.layout_prefix(&mut p.builder, &input(), &mut f).unwrap();
        assert_eq!(l.owner.descriptor, DescriptorIdentity::Archive(PanelId::H));
        assert_eq!(registration::PRIMARY[5].id, l.owner.id);
        assert_eq!(l.labels.len(), 17);
        assert_eq!(l.controls.len(), 10);
        assert_eq!(
            l.owner
                .panel
                .children
                .iter()
                .map(|id| id.kind)
                .collect::<Vec<_>>(),
            (0..10).map(WidgetKind::PrimaryChild).collect::<Vec<_>>()
        );
        assert_eq!(l.stage, Stage::Controls);
        assert!(!l.owner.layout_complete());
        assert!(l.owner.show().is_err());
        assert!(p.register_panel(&mut l.owner).is_err());
        for (index, _, _, _, _, id) in values::LOCATOR_LABEL_LAYOUT {
            if id.is_some() {
                assert!(l.labels[index].text.group.count > 0);
            }
        }
        assert_eq!(l.regions[9], None);
        assert_eq!(l.regions[15], None);
        assert!(l.layout_prefix(&mut p.builder, &input(), &mut f).is_err());
    }
    #[test]
    fn failed_prefix_keeps_reached_children_and_disallows_replay() {
        let mut p = primary();
        let mut l = Locator::begin(&mut p.builder).unwrap();
        let mut resources = input();
        resources.images.clear();
        assert!(
            l.layout_prefix(&mut p.builder, &resources, &mut fonts())
                .is_err()
        );
        assert_eq!(l.controls.len(), 1);
        assert_eq!(l.owner.panel.children.len(), 1);
        assert_eq!(l.stage, Stage::Failed);
        assert!(!l.owner.layout_complete());
        assert!(l.labels[3].text.group.count > 0);
        assert!(
            l.layout_prefix(&mut p.builder, &input(), &mut fonts())
                .is_err()
        );
    }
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
    pub(crate) fn resources() -> Resources {
        Resources {
            controls: input(),
            composite_sample: b"fennel".to_vec(),
        }
    }
    fn complete() -> (Primary, Fonts) {
        let mut p = primary();
        frontier(&mut p, 5);
        let mut f = fonts();
        p.construct_locator(&resources(), &mut f).unwrap();
        (p, f)
    }
    #[derive(Default)]
    struct World {
        calls: Vec<&'static str>,
        selected: Option<usize>,
        fail: bool,
    }
    impl Host for World {
        fn selected(&mut self) -> Result<Option<usize>, String> {
            Ok(self.selected)
        }
        fn owner_update(&mut self) -> Result<OwnerUpdate, String> {
            self.calls.push("owner");
            Ok(OwnerUpdate {
                local_owner: true,
                caption: b"sable".to_vec(),
            })
        }
        fn business_list(&mut self) -> Result<BusinessList, String> {
            self.calls.push("list");
            Ok(BusinessList {
                entries: vec![
                    Entry {
                        business: 41,
                        caption: b"tern".to_vec(),
                    },
                    Entry {
                        business: 72,
                        caption: b"reed".to_vec(),
                    },
                ],
                selected: Some(0),
            })
        }
        fn metrics(&mut self, _: [u8; 2]) -> Result<[Vec<u8>; 4], String> {
            self.calls.push("metrics");
            Ok(std::array::from_fn(|_| b"9".to_vec()))
        }
        fn select_business(&mut self, business: usize) -> Result<(), String> {
            self.calls.push("select");
            self.selected = Some(business);
            Ok(())
        }
        fn adjust_rent(&mut self, _: bool) -> Result<(), String> {
            self.calls.push("rent");
            Ok(())
        }
        fn queue_notices(&mut self) -> Result<(), String> {
            self.calls.push("notices");
            Ok(())
        }
        fn present_toolbar(&mut self) -> Result<(), String> {
            self.calls.push("toolbar");
            if self.fail {
                Err("invented refusal".into())
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn containing_registration_retains_composite_without_aliasing_first_visual() {
        let mut p = primary();
        assert!(p.construct_locator(&resources(), &mut fonts()).is_err());
        assert!(p.locator().is_none());
        frontier(&mut p, 4);
        assert!(p.construct_locator(&resources(), &mut fonts()).is_err());
        frontier(&mut p, 5);
        p.construct_locator(&resources(), &mut fonts()).unwrap();
        let l = p.locator().unwrap();
        assert_eq!(l.stage, Stage::Complete);
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::H));
        assert_eq!(p.group().unwrap().links.len(), 6);
        assert!(p.require_complete().is_err());
        let c = l.composite.as_ref().unwrap();
        assert_ne!(c.id, l.owner.panel.children[0]);
        assert_eq!(l.owner.panel.children.last(), Some(&c.id));
        assert!(!c.visible);
        assert!(c.entries.is_empty());
        assert_eq!(c.primary.text.group.count, 0);
        assert_eq!(c.secondary.text.group.count, 0);
        assert_eq!(c.secondary.text.line_mode, 0);
        assert_eq!(
            l.publications[&Publication::Close],
            l.owner.panel.children[2]
        );
        assert_eq!(l.owner.events.last(), Some(&ConstructionEvent::Registered));
        assert!(p.construct_locator(&resources(), &mut fonts()).is_err());
    }
    #[test]
    fn show_hide_reset_and_event_consumers_keep_exact_owners() {
        let (mut p, mut f) = complete();
        let mut l = p.locator.take().unwrap();
        let controls = l
            .controls
            .iter()
            .map(|c| &**c as *const Control)
            .collect::<Vec<_>>();
        let composite = &**l.composite.as_ref().unwrap() as *const Composite;
        let mut host = World {
            selected: Some(41),
            ..Default::default()
        };
        let g = p.group.as_mut().unwrap();
        l.show(&mut host, &mut f, g).unwrap();
        assert_eq!(
            host.calls,
            ["owner", "list", "select", "owner", "metrics", "metrics"]
        );
        assert_eq!(l.composite.as_ref().unwrap().chosen, 0);
        assert_eq!(l.composite.as_ref().unwrap().entries.len(), 2);
        let count = host.calls.len();
        l.show(&mut host, &mut f, g).unwrap();
        assert_eq!(count, host.calls.len());
        l.event(12, 1, 0, &mut host, &mut f, g).unwrap();
        assert_eq!(host.selected, Some(72));
        assert_eq!(l.composite.as_ref().unwrap().chosen, 1);
        l.event(12, 4, 0, &mut host, &mut f, g).unwrap();
        assert_eq!(l.ratio_modes, [1, 0]);
        assert_eq!(l.labels[15].text.line_mode, 1);
        assert_eq!(l.labels[11].text.line_mode, 0);
        l.event(12, 9, 0, &mut host, &mut f, g).unwrap();
        assert_eq!(l.controls[3].visual.scalars[&0x333], 0);
        l.event(12, 3, 0, &mut host, &mut f, g).unwrap();
        assert_eq!(l.controls[3].visual.scalars[&0x333], 1);
        g.selected = Some(l.owner.panel.children[0]);
        l.hide(&mut host, g).unwrap();
        assert_eq!(g.selected, None);
        assert_eq!(&host.calls[host.calls.len() - 2..], ["notices", "toolbar"]);
        l.reset().unwrap();
        assert_eq!(l.ratio_modes, [1, 0]);
        assert_eq!(l.composite.as_ref().unwrap().entries.len(), 2);
        assert_eq!(
            controls,
            l.controls
                .iter()
                .map(|c| &**c as *const Control)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            composite,
            &**l.composite.as_ref().unwrap() as *const Composite
        );
        assert_eq!(
            l.labels[1].text.group.row(0).unwrap(),
            b"sable".iter().map(|b| b - 32).collect::<Vec<_>>()
        );
    }
    #[test]
    fn failed_hide_retains_selection_and_cannot_replay_callbacks() {
        let (mut p, mut f) = complete();
        let mut l = p.locator.take().unwrap();
        let g = p.group.as_mut().unwrap();
        let mut host = World {
            selected: Some(41),
            ..Default::default()
        };
        l.show(&mut host, &mut f, g).unwrap();
        g.selected = Some(l.owner.panel.children[2]);
        host.fail = true;
        assert!(l.hide(&mut host, g).is_err());
        assert!(g.selected.is_some());
        assert_eq!(l.owner.panel.requested, 0);
        assert_eq!(l.owner.panel.moving, 1);
        let calls = host.calls.clone();
        assert!(l.hide(&mut host, g).is_err());
        assert_eq!(host.calls, calls);
        assert!(l.reset().is_err());
    }
    #[test]
    fn composite_failure_retains_new_subtype_and_containing_failure_closes_all_events() {
        let mut p = primary();
        frontier(&mut p, 5);
        let mut r = resources();
        r.controls.images.remove(&93);
        assert!(p.construct_locator(&r, &mut fonts()).is_err());
        let l = p.locator().unwrap();
        assert!(l.composite.is_some());
        assert_eq!(l.owner.panel.children.len(), 11);
        assert!(l.composite.as_ref().unwrap().primary.text.group.count > 0);
        assert_eq!(p.phase(), Phase::Failed);
        assert!(p.construct_locator(&resources(), &mut fonts()).is_err());
        let (mut p, mut f) = complete();
        let mut host = World {
            selected: Some(41),
            ..Default::default()
        };
        p.show_locator(&mut host, &mut f).unwrap();
        host.fail = true;
        assert!(p.hide_locator(&mut host).is_err());
        assert_eq!(p.phase(), Phase::Failed);
        let calls = host.calls.clone();
        assert!(p.locator_event(12, 1, 0, &mut host, &mut f).is_err());
        assert_eq!(host.calls, calls);
    }
}
