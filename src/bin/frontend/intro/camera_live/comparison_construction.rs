//! Retained Comparison graph and 425ee0/426b30/426ba0/427210 consumers.
use super::{
    clock_construction::{Input, assign_images},
    typed_panel::{PanelOwner, RetainedText},
    *,
};
use crate::{
    intro::camera_live::visual_construction::{ImageRef, Visual},
    ui_text::images::Images,
};
use openmt2001::{
    comparison::{Data, Runtime, State, order},
    gameplay_values::panels as values,
};

pub struct Line {
    pub name: RetainedText,
    pub amount: RetainedText,
    pub manager_slot: Option<usize>,
}
pub struct Row {
    pub slot: u32,
    pub visual: Visual,
    pub shown: bool,
    pub extra: Option<u32>,
}
pub struct Resources {
    pub controls: Input,
    pub name_width: u32,
}
impl Resources {
    pub fn from_images(empty: Vec<u8>, images: &mut Images) -> Result<Self, String> {
        let controls = Input::from_images(Vec::new(), empty, images)?;
        let name_width =
            images.dimension(0x68ae28 + values::COMPARISON_NAME_WIDTH_IMAGE as u32 * 4, 0)?;
        Ok(Self {
            controls,
            name_width,
        })
    }
}
pub struct Player {
    pub name: Vec<u8>,
    pub portraits: [ImageRef; 4],
}
pub struct Update {
    pub data: Data,
    pub players: BTreeMap<usize, Player>,
    pub raw_currency: Vec<u8>,
    pub currency_suffix: bool,
    pub selection_enabled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleChatRecipient(usize),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    pub action: Option<Action>,
    pub tutorial: Option<u32>,
}
pub struct Comparison {
    pub owner: PanelOwner,
    pub regions: [[f32; 4]; 51],
    pub mode_label: RetainedText,
    pub lines: [Line; 6],
    pub rows: Vec<Box<Row>>,
    pub state: State,
    pub display_count: usize,
    pub ranking: Vec<usize>,
    pub opened_for_city_view: bool,
    pub runtime: Option<Runtime>,
    pub failed: bool,
    images: BTreeMap<usize, ImageRef>,
}
impl Comparison {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let owner = PanelOwner::bind(builder, PanelId::Comparison, 0x1f84, None)?;
        let model = builder.resources.model(PanelId::Comparison)?;
        let last = model
            .frame_count()
            .checked_sub(1)
            .ok_or("Comparison model has no frames")? as usize;
        let regions = crate::comparison::retained_regions(|part| {
            model
                .region(part, last)?
                .ok_or("Comparison model region absent".into())
        })?;
        Ok(Self {
            owner,
            regions,
            mode_label: RetainedText::new([0.; 4]),
            lines: std::array::from_fn(|_| Line {
                name: RetainedText::new([0.; 4]),
                amount: RetainedText::new([0.; 4]),
                manager_slot: None,
            }),
            rows: Vec::new(),
            state: State {
                mode: 0,
                enabled: [false; 9],
                open: true,
            },
            display_count: 0,
            ranking: Vec::new(),
            opened_for_city_view: false,
            runtime: None,
            failed: false,
            images: BTreeMap::new(),
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.failed || !self.rows.is_empty() {
            return Err("Comparison layout cannot replay".into());
        }
        let result = self.layout_inner(builder, input, fonts);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn layout_inner(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.images = input.controls.images.clone();
        for (slot, region) in values::COMPARISON_CONTROL_REGIONS.into_iter().enumerate() {
            self.rows.push(Box::new(Row {
                slot: slot as u32,
                visual: Visual::normal_fields(),
                shown: false,
                extra: (slot == 8).then_some(2),
            }));
            self.owner.child(slot as u32);
            let row = self.rows.last_mut().unwrap();
            let bounds = self.regions[region];
            row.visual.initialize442600(bounds)?;
            let indices = if slot < self.lines.len() {
                [usize::MAX; 4]
            } else {
                values::COMPARISON_CONTROL_IMAGES[slot - self.lines.len()]
            };
            assign_images(
                &mut row.visual,
                &self.images,
                indices.map(|i| (i != usize::MAX).then_some(i)),
            )?;
            row.visual
                .scalars
                .insert(0x13c, values::BOTTOM_CONTROL_MODE);
            row.visual
                .caption_literal442a20(fonts, &input.controls.empty)?;
            row.visual.caption.extent440900(bounds)?;
            row.visual
                .caption
                .set_font(fonts, values::COMPARISON_TEXT_FONT)?;
            row.visual.caption.style440650(
                values::COMPARISON_CAPTION_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            row.shown = true;
        }
        // Native constructor has open_flag=1 but initially installs the closed contour.
        self.contour(false)?;
        self.mode_label.text.style440650(
            values::COMPARISON_NAME_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        self.mode_label
            .text
            .set_font(fonts, values::COMPARISON_TEXT_FONT)?;
        self.mode_label.text.extent440900(self.regions[48])?;
        for (i, line) in self.lines.iter_mut().enumerate().rev() {
            let mut bounds = self.regions[i * 6 + 1];
            bounds[0] += values::COMPARISON_NAME_INSET;
            line.name
                .text
                .set_font(fonts, values::COMPARISON_TEXT_FONT)?;
            line.name.text.style440650(
                values::COMPARISON_NAME_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            line.name.text.extent440900(bounds)?;
            line.amount
                .text
                .set_font(fonts, values::COMPARISON_TEXT_FONT)?;
            line.amount.text.style440650(
                values::COMPARISON_AMOUNT_STYLE,
                input.name_width as i32,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            line.amount.text.extent440900(bounds)?;
        }
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Comparison failed lifecycle cannot replay".into());
        }
        self.owner.require_registered()
    }
    fn contour(&mut self, open: bool) -> Result<(), String> {
        let row = self.rows.get_mut(8).ok_or("Comparison toggle absent")?;
        let bounds = self.regions[49];
        row.visual.icon_bounds = [bounds[0], bounds[1], bounds[2], bounds[3], 0.5];
        let image = values::COMPARISON_TOGGLE_IMAGES[usize::from(open)];
        row.visual.images.insert(
            0x32c,
            *self
                .images
                .get(&image)
                .ok_or("Comparison toggle image absent")?,
        );
        Ok(())
    }
    fn set_open(&mut self, open: bool) -> Result<(), String> {
        self.state.open = open;
        self.contour(open)?;
        let target = values::COMPARISON_FRAME_TARGETS[usize::from(open)];
        if target > self.owner.panel.frame_count {
            return Err("Comparison target exceeds bound model frames".into());
        }
        self.owner.panel.target = target;
        self.owner.panel.seeking = 1;
        self.rows[8].extra = Some(if open { 2 } else { 1 });
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            self.opened_for_city_view = false;
            self.display_count = 0;
            self.state.mode = 0;
            if let Some(runtime) = &mut self.runtime {
                runtime.snapshot.mode = 0;
            }
            self.set_open(true)?;
            self.owner
                .events
                .push(typed_panel::ConstructionEvent::Reset);
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show(&mut self, update: &Update, fonts: &mut Fonts) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.show()? {
                let previous = self.state.mode;
                let mut state = State::new(update.data.objective);
                if update.data.objective == 0 || !(1..=6).contains(&update.data.objective) {
                    state.mode = previous;
                }
                state.open = self.state.open;
                self.state = state;
                if let Some(runtime) = &mut self.runtime {
                    runtime.select(self.state.mode, update.data.clone())?;
                } else {
                    self.runtime = Some(Runtime::before_activity_refresh(
                        update.data.clone(),
                        self.state.mode,
                    )?);
                }
                self.update_labels(update, fonts, true)?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    fn literal(label: &mut RetainedText, fonts: &mut Fonts, raw: &[u8]) -> Result<(), String> {
        label.clear()?;
        label.text.literal441770_unaligned(fonts, raw, &mut label.x)
    }
    fn amount_raw(amount: f32, mode: usize, update: &Update) -> Result<Vec<u8>, String> {
        let integer = openmt2001::x87::Sum::from_f32(amount)
            .map_err(str::to_owned)?
            .ftol_low_word();
        Ok(if matches!(mode, 0 | 3 | 4 | 5) {
            let mut raw = Vec::new();
            if integer < 0 {
                raw.push(b'-');
            }
            if !update.currency_suffix {
                raw.extend_from_slice(&update.raw_currency);
            }
            raw.extend(integer.wrapping_abs().to_string().bytes());
            if update.currency_suffix {
                raw.extend_from_slice(&update.raw_currency);
            }
            raw
        } else {
            integer.to_string().into_bytes()
        })
    }
    fn refresh_amount_labels(
        &mut self,
        update: &Update,
        fonts: &mut Fonts,
        changed: &[bool],
    ) -> Result<(), String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or("Comparison activity owner absent")?;
        for (pair, &changed) in changed.iter().enumerate() {
            if changed {
                let raw = Self::amount_raw(
                    runtime.snapshot.presentation.amounts[pair].displayed,
                    self.state.mode,
                    update,
                )?;
                Self::literal(&mut self.lines[pair].amount, fonts, &raw)?;
            }
        }
        Ok(())
    }
    fn update_labels(
        &mut self,
        update: &Update,
        fonts: &mut Fonts,
        label_mode: bool,
    ) -> Result<(), String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or("Comparison activity owner absent")?;
        if runtime.snapshot.data.rows.len() > self.lines.len() {
            return Err("Comparison players exceed retained lines".into());
        }
        if label_mode {
            self.mode_label.clear()?;
            self.mode_label.identifier(fonts, self.state.label())?;
        }
        let data = &runtime.snapshot.data;
        self.display_count = data.rows.len();
        let values = data
            .values(self.state.mode)
            .iter()
            .map(|row| row.1)
            .collect::<Vec<_>>();
        self.ranking = order(&values);
        for (pair, &(slot, _)) in data.rows.iter().enumerate() {
            let player = update
                .players
                .get(&slot)
                .ok_or("Comparison active player text/resources absent")?;
            let line = &mut self.lines[pair];
            line.manager_slot = Some(slot);
            Self::literal(&mut line.name, fonts, &player.name)?;
            let amount = runtime.snapshot.presentation.amounts[pair].displayed;
            let raw = Self::amount_raw(amount, self.state.mode, update)?;
            Self::literal(&mut line.amount, fonts, &raw)?;
        }
        for row in self.rows.iter_mut().take(self.lines.len()) {
            row.shown = false;
        }
        for (rank, &pair) in self.ranking.iter().enumerate() {
            let mut bounds = self.regions[rank * 6 + 1];
            bounds[0] += values::COMPARISON_NAME_INSET;
            self.lines[pair].name.text.extent440900(bounds)?;
            self.lines[pair].amount.text.extent440900(bounds)?;
            let slot = data.rows[pair].0;
            let player = &update.players[&slot];
            self.rows[rank].shown = true;
            let portraits = if update.selection_enabled {
                player.portraits
            } else {
                [player.portraits[0]; 4]
            };
            for (offset, image) in [0x300, 0x304, 0x308, 0x30c].into_iter().zip(portraits) {
                self.rows[rank].visual.images.insert(offset, image);
            }
            self.rows[rank].visual.images.insert(0x348, portraits[0]);
        }
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        slot: u32,
        mode: u32,
        update: &Update,
        fonts: &mut Fonts,
    ) -> Result<Effect, String> {
        self.ready()?;
        let result = self.event_inner(code, slot, mode, update, fonts);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn event_inner(
        &mut self,
        code: u32,
        slot: u32,
        mode: u32,
        update: &Update,
        fonts: &mut Fonts,
    ) -> Result<Effect, String> {
        if mode == values::BOTTOM_STRATEGIC_MODE {
            if !self.state.open {
                self.opened_for_city_view = true;
                self.set_open(true)?;
            }
            self.rows[8].shown = false;
        } else {
            if self.opened_for_city_view {
                self.opened_for_city_view = false;
                self.set_open(!self.state.open)?;
            }
            self.rows[8].shown = true;
        }
        let mut effect = Effect::default();
        match code {
            1 if self.display_count != 0 => {
                let runtime = self
                    .runtime
                    .as_mut()
                    .ok_or("Comparison activity owner absent")?;
                let changed = runtime.snapshot.presentation.amounts[..self.display_count]
                    .iter()
                    .map(|a| a.remaining != 0)
                    .collect::<Vec<_>>();
                runtime.interface_tick();
                self.refresh_amount_labels(update, fonts, &changed)?;
            }
            11 => {
                if update.data.rows.len() > self.lines.len() {
                    return Err("Comparison players exceed retained lines".into());
                }
                self.runtime
                    .as_mut()
                    .ok_or("Comparison activity owner absent")?
                    .refresh(update.data.clone());
                self.update_labels(update, fonts, false)?;
            }
            12 => match slot {
                0..=5 if update.selection_enabled => {
                    if let Some(&pair) = self.ranking.get(slot as usize) {
                        effect.action = self.lines[pair]
                            .manager_slot
                            .map(Action::ToggleChatRecipient);
                    }
                }
                6 | 7 => {
                    self.state.cycle(slot == 7);
                    self.runtime
                        .as_mut()
                        .ok_or("Comparison activity owner absent")?
                        .select(self.state.mode, update.data.clone())?;
                    self.update_labels(update, fonts, true)?;
                    effect.tutorial = Some(values::COMPARISON_TUTORIALS[(slot - 6) as usize]);
                }
                8 => {
                    self.set_open(!self.state.open)?;
                    effect.tutorial = Some(values::COMPARISON_TUTORIALS[2]);
                }
                _ => {}
            },
            _ => {}
        }
        Ok(effect)
    }
}
impl Primary {
    pub fn construct_comparison(
        &mut self,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.comparison.is_some() || self.phase == Phase::Failed {
            return Err("Comparison construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .map(|g| g.links.len())
            .ok_or("D must register first")?;
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::Comparison) {
            return Err("Comparison construction requires Primary registration slot 13".into());
        }
        let result = (|| {
            self.comparison = Some(Comparison::begin(&mut self.builder)?);
            self.comparison
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, input, fonts)?;
            let mut comparison = self.comparison.take().unwrap();
            let result = self.register_panel(&mut comparison.owner);
            self.comparison = Some(comparison);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn comparison(&self) -> Option<&Comparison> {
        self.comparison.as_ref()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{
        intro::camera_live::{
            group_dispatch::Links, panel_models::CpuPart, primitive_factory::tests as primitive,
        },
        ui_text::case_zero_text::fixtures,
    };
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/source-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(values::COMPARISON_FRAME_TARGETS[1] as u16);
                model.source.panel = entry.id;
                model.source.path = path;
                if entry.id == PanelId::Comparison {
                    while model.parts.len() <= 70 {
                        model.parts.push(CpuPart {
                            header: model.parts[0].header,
                            indices: model.parts[0].indices.clone(),
                        });
                    }
                }
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    pub(crate) fn resources() -> Resources {
        Resources {
            controls: Input {
                images: (0..400).map(|i| (i, ImageRef::Invalid)).collect(),
                initial_text: Vec::new(),
                empty: Vec::new(),
            },
            name_width: 2,
        }
    }
    fn fonts() -> Fonts {
        let mut f = fixtures::fonts();
        let base = f.fonts[&0].clone();
        f.fonts.insert(values::COMPARISON_TEXT_FONT, base);
        f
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
    fn update() -> Update {
        Update {
            data: Data {
                objective: 0,
                rows: vec![(4, [-3.; 9]), (1, [9.; 9])],
            },
            players: BTreeMap::from([
                (
                    4,
                    Player {
                        name: b"invented row".to_vec(),
                        portraits: [ImageRef::Invalid; 4],
                    },
                ),
                (
                    1,
                    Player {
                        name: b"another row".to_vec(),
                        portraits: [ImageRef::Invalid; 4],
                    },
                ),
            ]),
            raw_currency: b"Q".to_vec(),
            currency_suffix: false,
            selection_enabled: true,
        }
    }
    fn comparison() -> (Primary, Comparison, Fonts) {
        let mut p = primary();
        let mut c = Comparison::begin(&mut p.builder).unwrap();
        // Authored extents permit both the name inset and amount alignment.
        c.regions = std::array::from_fn(|i| [0., i as f32, 200., i as f32 + 30.]);
        let mut f = fonts();
        c.layout(&mut p.builder, &resources(), &mut f).unwrap();
        (p, c, f)
    }
    #[test]
    fn ordered_children_embedded_texts_and_thirteenth_registration() {
        let (mut p, mut c, _) = comparison();
        assert_eq!(c.owner.id, PanelId::Comparison);
        assert_eq!(
            c.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Comparison)
        );
        assert!(matches!(
            registration::PRIMARY[13].descriptor,
            registration::Descriptor::Model(3)
        ));
        assert_eq!(
            c.rows.iter().map(|r| r.slot).collect::<Vec<_>>(),
            (0..9).collect::<Vec<_>>()
        );
        assert_eq!(c.owner.panel.children.len(), 9); // thirteen embedded texts are distinct
        assert_eq!(c.lines.len() * 2 + 1, 13);
        assert_eq!(c.mode_label.text.group.count, 0);
        for line in &c.lines {
            assert_eq!(line.name.text.font, values::COMPARISON_TEXT_FONT);
            assert_eq!(line.amount.text.style, values::COMPARISON_AMOUNT_STYLE);
        }
        frontier(&mut p, 12);
        assert!(p.register_panel(&mut c.owner).is_err());
        frontier(&mut p, 13);
        p.register_panel(&mut c.owner).unwrap();
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::Comparison));
        assert_eq!(p.group().unwrap().links.len(), 14);
        assert!(p.require_complete().is_err());
    }
    #[test]
    fn show_defers_activity_history_and_retains_labels_across_hide_reset() {
        let (mut p, mut c, mut f) = comparison();
        frontier(&mut p, 13);
        p.register_panel(&mut c.owner).unwrap();
        let owners = c
            .rows
            .iter()
            .map(|r| &**r as *const Row)
            .collect::<Vec<_>>();
        let update = update();
        c.show(&update, &mut f).unwrap();
        assert_eq!(c.ranking, [1, 0]);
        assert!(c.runtime.as_ref().unwrap().snapshot.up[0][0]);
        c.event(11, 0, 0, &update, &mut f).unwrap();
        assert!(!c.runtime.as_ref().unwrap().snapshot.up[0][0]);
        assert_eq!(c.lines[0].manager_slot, Some(4));
        let label = c.lines[0].name.text.group.row(0).unwrap().to_vec();
        p.group.as_mut().unwrap().selected = Some(c.owner.panel.children[0]);
        c.hide(p.group.as_mut().unwrap()).unwrap();
        assert_eq!(p.group().unwrap().selected, None);
        c.reset().unwrap();
        assert_eq!(c.display_count, 0);
        assert_eq!(c.state.mode, 0);
        assert!(c.state.open);
        assert_eq!(c.owner.panel.target, values::COMPARISON_FRAME_TARGETS[1]);
        assert_eq!(c.lines[0].name.text.group.row(0).unwrap(), label);
        assert_eq!(
            owners,
            c.rows
                .iter()
                .map(|r| &**r as *const Row)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn city_mode_toggle_metric_and_chat_commands_use_retained_rows() {
        let (mut p, mut c, mut f) = comparison();
        frontier(&mut p, 13);
        p.register_panel(&mut c.owner).unwrap();
        let mut update = update();
        c.show(&update, &mut f).unwrap();
        let old_name = c.lines[0].name.text.group.row(0).unwrap().to_vec();
        update.players.get_mut(&4).unwrap().name = b"quasar".to_vec();
        c.event(1, 0, 0, &update, &mut f).unwrap();
        assert_eq!(c.lines[0].name.text.group.row(0).unwrap(), old_name);
        c.event(11, 0, 0, &update, &mut f).unwrap();
        assert_ne!(c.lines[0].name.text.group.row(0).unwrap(), old_name);
        let effect = c.event(12, 0, 0, &update, &mut f).unwrap();
        assert_eq!(effect.action, Some(Action::ToggleChatRecipient(1)));
        assert_eq!(
            c.event(12, 8, 0, &update, &mut f).unwrap().tutorial,
            Some(values::COMPARISON_TUTORIALS[2])
        );
        assert!(!c.state.open);
        c.event(1, 0, values::BOTTOM_STRATEGIC_MODE, &update, &mut f)
            .unwrap();
        assert!(c.state.open);
        assert!(c.opened_for_city_view);
        assert!(!c.rows[8].shown);
        c.event(1, 0, 0, &update, &mut f).unwrap();
        assert!(!c.state.open);
        assert!(!c.opened_for_city_view);
        assert!(c.rows[8].shown);
        assert_eq!(
            c.event(12, 7, 0, &update, &mut f).unwrap().tutorial,
            Some(values::COMPARISON_TUTORIALS[1])
        );
        assert!(c.state.enabled[c.state.mode]);
    }
    #[test]
    fn layout_and_refresh_failures_retain_partial_products_and_close_replay() {
        let mut p = primary();
        let mut c = Comparison::begin(&mut p.builder).unwrap();
        let mut bad = resources();
        bad.controls.images.clear();
        assert!(c.layout(&mut p.builder, &bad, &mut fonts()).is_err());
        // Player rows have null images; the first reached non-null arrow refuses.
        assert_eq!(c.rows.len(), 7);
        assert!(!c.owner.layout_complete());
        assert!(
            c.layout(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
        let (mut p, mut c, mut f) = comparison();
        frontier(&mut p, 13);
        p.register_panel(&mut c.owner).unwrap();
        let mut update = update();
        update.players.remove(&4);
        assert!(c.show(&update, &mut f).is_err());
        assert_eq!(c.owner.panel.requested, 1);
        assert!(c.failed);
        assert!(c.event(11, 0, 0, &update, &mut f).is_err());
        assert!(c.reset().is_err());
    }
    #[test]
    fn containing_constructor_cannot_skip_missing_prior_panels() {
        let mut p = primary();
        assert!(p.construct_comparison(&resources(), &mut fonts()).is_err());
        assert!(p.comparison().is_none());
        frontier(&mut p, 13);
        p.construct_comparison(&resources(), &mut fonts()).unwrap();
        assert!(p.comparison().unwrap().owner.require_registered().is_ok());
        assert!(p.construct_comparison(&resources(), &mut fonts()).is_err());
    }
}
