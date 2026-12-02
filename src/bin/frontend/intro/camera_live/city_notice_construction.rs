//! Retained city-notice layout (0x420100). It can be constructed independently;
//! containing registration still requires every preceding Primary owner.
use super::typed_panel::PanelOwner;
use crate::intro::camera_live::{
    case_zero_text::{Fonts, Text},
    primitive_factory::Builder,
    ui_graph::{PanelId, PointerGroup, WidgetId, WidgetKind},
};
use openmt2001::gameplay_values::panel_notices as values;

pub const ID: PanelId = PanelId::OtherPrimary(17);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Bound,
    Layout,
    Ready,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    EmbeddedTexts,
    Bind,
    DescriptorReset,
    Label(u32),
    LayoutReturned,
    Show,
    Hide,
    Clear,
    Hover,
    Select,
}

/// The constructor does not write the extra word following each embedded Text.
/// Its actual preimage remains explicit rather than becoming a guessed zero.
pub struct Caption {
    pub text: Text,
    pub extra: Option<u32>,
}
pub struct Label {
    pub id: WidgetId,
    pub text: Text,
}
/// Non-null embedded descriptor ownership, independent of archive models.
pub struct CityDescriptor {
    pub reference: Option<PanelId>,
    pub position: [f32; 3],
    pub frame: u16,
    pub alpha: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Unused,
    Literal,
    Notice { category: u32 },
}
pub struct Row {
    pub caption: Caption,
    pub content: Content,
    pub glyphs: Vec<u8>,
    pub highlighted: u8,
    pub timer: u32,
    pub color: Option<u32>,
}
pub struct CityNotice {
    pub owner: PanelOwner,
    pub descriptor: CityDescriptor,
    pub embedded: [Text; values::CITY_EMBEDDED_TEXT_COUNT],
    pub rows: Box<[Row; values::CITY_LABEL_COUNT]>,
    pub entries: Box<[Caption; values::CITY_ENTRY_COUNT]>,
    pub entry_pairs: [[u32; 2]; values::CITY_ENTRY_COUNT],
    pub labels: Vec<Box<Label>>,
    pub bounds: [f32; 4],
    pub count: usize,
    pub selected: Option<usize>,
    pub expanded: u8,
    pub visible_count: usize,
    pub collapsed_height: u32,
    pub expanded_height: u32,
    pub current_height: u32,
    phase: Phase,
    events: Vec<Event>,
}
impl super::Primary {
    pub fn city_notice(&self) -> Option<&CityNotice> {
        self.city_notice.as_ref()
    }
    pub fn city_notice_mut(&mut self) -> Option<&mut CityNotice> {
        self.city_notice.as_mut()
    }
    pub fn hide_city_notice(&mut self) -> Result<(), String> {
        self.city_notice
            .as_mut()
            .ok_or("City notice absent")?
            .hide(self.group.as_mut().ok_or("Primary group absent")?)
    }
    /// Retain this real owner at its containing call boundary. Missing earlier
    /// registrations reject before construction and cannot become placeholders.
    pub fn construct_city_notice(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase == super::Phase::Failed
            || self.city_notice.is_some()
            || self
                .group
                .as_ref()
                .and_then(|g| crate::intro::camera_live::registration::PRIMARY.get(g.links.len()))
                .map(|e| e.id)
                != Some(ID)
        {
            return Err("City notice requires its exact next Primary slot".into());
        }
        let result = (|| {
            self.city_notice = Some(CityNotice::begin(&mut self.builder)?);
            let city = self.city_notice.as_mut().unwrap();
            city.layout(&mut self.builder, fonts)?;
            self.group.as_mut().unwrap().links.register(ID)?;
            city.owner.mark_registered()
        })();
        if result.is_err() {
            self.phase = super::Phase::Failed;
        }
        result
    }
}
impl CityNotice {
    /// Birth constructs the embedded texts before binding the non-null,
    /// model-less descriptor. The same shared font manager is borrowed later.
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let embedded = std::array::from_fn(|_| Text::normal_fields());
        let rows = Box::new(std::array::from_fn(|_| Row {
            caption: Caption {
                text: Text::normal_fields(),
                extra: None,
            },
            content: Content::Unused,
            glyphs: Vec::new(),
            highlighted: 1,
            timer: u32::MAX,
            color: None,
        }));
        let entries = Box::new(std::array::from_fn(|_| Caption {
            text: Text::normal_fields(),
            extra: None,
        }));
        let owner = PanelOwner::bind(builder, ID, 0xd1c8, None)?;
        Ok(Self {
            owner,
            embedded,
            rows,
            entries,
            descriptor: CityDescriptor {
                reference: None,
                position: [0.; 3],
                frame: 0,
                alpha: u8::MAX,
            },
            entry_pairs: [[0; 2]; values::CITY_ENTRY_COUNT],
            labels: Vec::new(),
            bounds: values::CITY_BOUNDS,
            count: 0,
            selected: None,
            expanded: 0,
            visible_count: values::CITY_COLLAPSED_ROWS,
            collapsed_height: values::CITY_INITIAL_HEIGHT,
            expanded_height: values::CITY_INITIAL_HEIGHT,
            current_height: 0,
            phase: Phase::Bound,
            events: vec![Event::EmbeddedTexts, Event::Bind],
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn events(&self) -> &[Event] {
        &self.events
    }
    /// A reached failure retains the allocated child and all preceding writes.
    pub fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase != Phase::Bound {
            return Err("City notice layout cannot replay".into());
        }
        self.phase = Phase::Layout;
        let result = self.layout_inner(builder, fonts);
        self.phase = if result.is_ok() {
            Phase::Ready
        } else {
            Phase::Failed
        };
        result
    }
    fn layout_inner(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        self.events.push(Event::DescriptorReset);
        self.descriptor.position = [0.; 3];
        self.descriptor.frame = 0;
        self.descriptor.alpha = u8::MAX;
        for index in 0..values::CITY_LABEL_COUNT {
            let id = self.owner.child(index as u32);
            let mut text = Text::normal_fields();
            text.bounds = [
                self.bounds[0],
                values::CITY_ROW_TOP + index as f32 * values::CITY_ROW_STEP,
                self.bounds[2],
                values::CITY_ROW_BOTTOM + index as f32 * values::CITY_ROW_STEP,
            ];
            // Native copies the empty newly allocated Text into an embedded
            // caption BEFORE setting its font. Both identities remain owned;
            // no shared mutable text storage exists at this empty-copy boundary.
            self.rows[index].caption.text = text.clone();
            self.labels.push(Box::new(Label { id, text }));
            self.events.push(Event::Label(index as u32));
            let row = &mut self.rows[index];
            row.caption.text.set_font(fonts, values::CITY_ROW_FONT)?;
            row.caption.text.reset(fonts)?;
            row.caption.text.colors.fill(0);
        }
        self.expanded = 1;
        self.current_height = self.expanded_height;
        self.visible_count = values::CITY_LABEL_COUNT;
        self.owner.panel.requested = 1;
        self.owner.finish_layout(builder)?;
        self.events.push(Event::LayoutReturned);
        Ok(())
    }
    fn ready(&self) -> Result<(), String> {
        if self.phase != Phase::Ready {
            return Err("City notice requires completed layout".into());
        }
        self.owner.require_registered()
    }
    pub fn set_expanded(&mut self, expanded: u8) -> Result<(), String> {
        self.ready()?;
        self.expanded = expanded;
        if expanded == 1 {
            self.visible_count = values::CITY_LABEL_COUNT;
            self.current_height = self.expanded_height;
        } else {
            self.visible_count = values::CITY_COLLAPSED_ROWS;
            self.current_height = self.collapsed_height;
        }
        Ok(())
    }
    /// The city-notice refresh callback is RET; showing keeps every row intact.
    pub fn show(&mut self) -> Result<(), String> {
        self.ready()?;
        if self.owner.show()? {
            self.events.push(Event::Show);
        }
        Ok(())
    }
    /// Common hide clears selection in the containing group; its caller owns
    /// that group. The independent descriptor completes without frame motion.
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        if self.owner.hide(group)? {
            self.events.push(Event::Hide);
        }
        Ok(())
    }
    /// 0x420a20 clears display rows, preserving all allocated Text identities,
    /// entry captions, colors, expansion and the descriptor.
    pub fn clear_selection(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.ready()?;
        for row in &mut *self.rows {
            row.caption.text.reset(fonts)?;
            row.content = Content::Unused;
            row.highlighted = 1;
            row.timer = u32::MAX;
            row.glyphs.clear();
        }
        self.count = 0;
        self.events.push(Event::Clear);
        Ok(())
    }
    /// Reuse the existing supplied-language formatter; no second archive/font
    /// loader or English caption table is introduced for this graph owner.
    pub fn append_notice(
        &mut self,
        assets: &crate::notice_panel::Assets,
        notice: &openmt2001::notifications::Notice,
        fonts: &mut Fonts,
    ) -> Result<bool, String> {
        self.ready()?;
        if self.count >= values::CITY_NOTICE_LIMIT {
            return Ok(false);
        }
        let glyphs = assets.text(notice)?;
        let color = assets.color(notice)?;
        self.append(
            fonts,
            Content::Notice {
                category: notice.category,
            },
            &glyphs,
            Some(color),
        )
    }
    fn append(
        &mut self,
        fonts: &mut Fonts,
        content: Content,
        glyphs: &[u8],
        color: Option<u32>,
    ) -> Result<bool, String> {
        self.ready()?;
        if self.count >= values::CITY_NOTICE_LIMIT {
            return Ok(false);
        }
        let row = &mut self.rows[self.count];
        row.caption.text.reset(fonts)?;
        row.caption.text.append_glyphs(fonts, glyphs)?;
        row.caption.text.colors.fill(0);
        row.content = content;
        row.glyphs = glyphs.to_vec();
        row.color = color;
        row.timer = values::CITY_NOTICE_TICKS;
        self.count += 1;
        Ok(true)
    }
    /// Phase 1 hover scans visible rows even when no notice is under the pointer.
    /// Phase 4 returns the retained category for the containing selection join.
    pub fn handle_phase(
        &mut self,
        phase: u32,
        pointer: Option<[f32; 2]>,
        blocked: bool,
    ) -> Result<Option<u32>, String> {
        self.ready()?;
        self.selected = None;
        let offset = self.owner.panel.position;
        let hit = |text: &Text| {
            pointer.is_some_and(|[x, y]| {
                !blocked
                    && x > text.bounds[0] + offset[0]
                    && x < text.bounds[2] + offset[0]
                    && y >= text.bounds[1] + offset[1]
                    && y <= text.bounds[3] + offset[1]
            })
        };
        if phase == 1 {
            for (index, row) in self.rows.iter_mut().take(self.visible_count).enumerate() {
                row.highlighted = 0;
                if row.content != Content::Unused && hit(&row.caption.text) {
                    row.highlighted = 1;
                    self.selected = Some(index);
                }
            }
            self.events.push(Event::Hover);
        } else if phase == 4 {
            self.selected = self
                .rows
                .iter()
                .take(self.count)
                .position(|row| hit(&row.caption.text));
            if let Some(index) = self.selected {
                self.events.push(Event::Select);
                if let Content::Notice { category } = self.rows[index].content {
                    return Ok(Some(category));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::{
        primitive_factory::{self, primary_construction::Primary},
        process_image::Cells,
        registration,
    };
    fn builder() -> Builder {
        Builder::new(Cells::interface_birth(), primitive_factory::tests::data())
    }
    fn fonts() -> Fonts {
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        fonts
            .fonts
            .insert(values::CITY_ROW_FONT, fonts.fonts[&0].clone());
        fonts
    }
    fn panel() -> (CityNotice, Fonts) {
        let mut builder = builder();
        let mut panel = CityNotice::begin(&mut builder).unwrap();
        let mut fonts = fonts();
        panel.layout(&mut builder, &mut fonts).unwrap();
        panel.owner.mark_registered().unwrap();
        (panel, fonts)
    }
    #[test]
    fn layout_retains_allocated_children_and_embedded_caption_copies_in_order() {
        let (panel, _) = panel();
        assert_eq!(panel.phase(), Phase::Ready);
        assert_eq!(panel.owner.id, ID);
        assert!(panel.descriptor.reference.is_none());
        assert_eq!(
            panel.owner.descriptor,
            primitive_factory::DescriptorIdentity::EmbeddedCityNotice
        );
        assert_eq!(
            registration::PRIMARY.iter().position(|e| e.id == ID),
            Some(17)
        );
        assert_eq!(panel.labels.len(), values::CITY_LABEL_COUNT);
        assert_eq!(
            panel.owner.panel.children,
            panel.labels.iter().map(|l| l.id).collect::<Vec<_>>()
        );
        assert_eq!(
            panel.events(),
            std::iter::once(Event::EmbeddedTexts)
                .chain([Event::Bind, Event::DescriptorReset])
                .chain((0..values::CITY_LABEL_COUNT as u32).map(Event::Label))
                .chain([Event::LayoutReturned])
                .collect::<Vec<_>>()
        );
        for (i, label) in panel.labels.iter().enumerate() {
            assert_eq!(label.id.kind, WidgetKind::PrimaryChild(i as u32));
            assert_eq!(label.text.font, 0);
            assert_eq!(panel.rows[i].caption.text.font, values::CITY_ROW_FONT);
            assert_eq!(label.text.bounds, panel.rows[i].caption.text.bounds);
            assert_eq!(panel.rows[i].caption.extra, None);
            assert_eq!(panel.rows[i].timer, u32::MAX);
        }
        assert_eq!(
            (panel.owner.panel.independent, panel.owner.panel.requested),
            (1, 1)
        );
        assert_eq!(panel.visible_count, values::CITY_LABEL_COUNT);
        assert!(panel.entry_pairs.iter().all(|pair| *pair == [0; 2]));
    }
    #[test]
    fn failed_layout_retains_first_child_and_forbids_replay() {
        let mut builder = builder();
        let mut panel = CityNotice::begin(&mut builder).unwrap();
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        assert!(panel.layout(&mut builder, &mut fonts).is_err());
        assert_eq!(panel.phase(), Phase::Failed);
        assert_eq!(panel.labels.len(), 1);
        assert_eq!(panel.rows[0].caption.text.font, values::CITY_ROW_FONT);
        assert!(!panel.events().contains(&Event::LayoutReturned));
        assert!(panel.layout(&mut builder, &mut fonts).is_err());
        assert!(panel.show().is_err());
    }
    #[test]
    fn clear_preserves_text_owners_descriptor_expansion_and_history() {
        let (mut panel, mut fonts) = panel();
        let owners = panel
            .labels
            .iter()
            .map(|l| &**l as *const Label)
            .collect::<Vec<_>>();
        panel.entries[2].extra = Some(73);
        panel
            .append(
                &mut fonts,
                Content::Notice { category: 7 },
                &[2, 3, 4],
                Some(0x12345678),
            )
            .unwrap();
        assert_eq!(panel.rows[0].caption.text.group.count, 1);
        panel.set_expanded(0).unwrap();
        panel.clear_selection(&mut fonts).unwrap();
        assert_eq!(panel.count, 0);
        assert_eq!(panel.visible_count, values::CITY_COLLAPSED_ROWS);
        assert_eq!(panel.entries[2].extra, Some(73));
        assert_eq!(panel.rows[0].color, Some(0x12345678));
        assert_eq!(panel.rows[0].caption.text.group.count, 0);
        assert_eq!(panel.rows[0].content, Content::Unused);
        assert_eq!(
            owners,
            panel
                .labels
                .iter()
                .map(|l| &**l as *const Label)
                .collect::<Vec<_>>()
        );
        assert!(panel.layout(&mut builder(), &mut fonts).is_err());
    }
    #[test]
    fn show_hide_preserve_rows_and_only_clear_own_group_selection() {
        let (mut panel, mut fonts) = panel();
        panel
            .append(&mut fonts, Content::Notice { category: 9 }, &[4, 5], None)
            .unwrap();
        let mut group = PointerGroup::after_constructor(vec![ID], None);
        group.selected = Some(panel.labels[0].id);
        panel.hide(&mut group).unwrap();
        assert_eq!(group.selected, None);
        assert_eq!(panel.owner.panel.requested, 0);
        let count = panel.events().len();
        panel.hide(&mut group).unwrap();
        assert_eq!(panel.events().len(), count);
        panel.show().unwrap();
        panel.show().unwrap();
        assert_eq!(panel.rows[0].content, Content::Notice { category: 9 });
        assert_eq!(panel.rows[0].caption.text.group.count, 1);
        assert_eq!(panel.owner.panel.moving, 0);
    }
    #[test]
    fn pointer_events_use_retained_caption_bounds_and_descriptor_offset() {
        let (mut panel, mut fonts) = panel();
        panel
            .append(&mut fonts, Content::Notice { category: 11 }, &[1], None)
            .unwrap();
        panel.owner.panel.position = [13., 7.];
        let [left, top, right, bottom] = panel.rows[0].caption.text.bounds;
        let point = [left + 14., top + 7.];
        panel.handle_phase(1, Some(point), false).unwrap();
        assert_eq!(panel.selected, Some(0));
        assert_eq!(panel.handle_phase(4, Some(point), false).unwrap(), Some(11));
        assert_eq!(
            panel
                .handle_phase(4, Some([left + 13., bottom + 7.]), false)
                .unwrap(),
            None
        );
        assert_eq!(
            panel
                .handle_phase(4, Some([right + 13., top + 7.]), false)
                .unwrap(),
            None
        );
        assert_eq!(panel.handle_phase(4, Some(point), true).unwrap(), None);
    }
    #[test]
    fn containing_registration_rejects_skips_then_retains_city_at_actual_slot() {
        let mut data = (*primitive_factory::tests::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(ordinal) = entry.descriptor {
                let path = format!("invented/notice-slot-{ordinal}.tm");
                data.models.primary[ordinal as usize] = path.as_bytes().to_vec();
                let mut model = primitive_factory::tests::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                models.push(model);
            }
        }
        let mut primary = Primary::new(std::sync::Arc::new(data), models).unwrap();
        let input = crate::intro::camera_live::ui_graph::ReportInputs {
            buildings: std::array::from_fn(|_| crate::intro::camera_live::ui_graph::Building {
                active: 0,
                owner_color: None,
            }),
            properties: std::array::from_fn(|_| crate::intro::camera_live::ui_graph::Property {
                active: 0,
                excluded: 0,
                title: i32::MAX,
            }),
            titles: Vec::new(),
        };
        let mut fonts = fonts();
        primary
            .construct_world(&input, [0; 600], &mut fonts)
            .unwrap();
        assert!(primary.construct_city_notice(&mut fonts).is_err());
        assert!(primary.city_notice().is_none());
        assert_eq!(primary.group().unwrap().links.len(), 1);
        // Invented predecessor-link fixture tests only this call boundary; it
        // does not claim any missing preceding layouts or full graph activation.
        primary.group = Some(PointerGroup::after_constructor(
            registration::PRIMARY
                .iter()
                .take_while(|e| e.id != ID)
                .map(|e| e.id)
                .collect(),
            None,
        ));
        primary.construct_city_notice(&mut fonts).unwrap();
        assert_eq!(primary.group().unwrap().links.head, Some(ID));
        assert_eq!(primary.group().unwrap().links.tail, Some(PanelId::D));
        assert_eq!(
            primary.group().unwrap().links.len(),
            registration::PRIMARY.len()
        );
        assert!(
            primary
                .city_notice()
                .unwrap()
                .owner
                .require_registered()
                .is_ok()
        );
        assert!(primary.construct_city_notice(&mut fonts).is_err());
        assert!(primary.require_complete().is_err());
    }
}
