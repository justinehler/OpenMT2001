//! Common typed binding and lifecycle shell. Specialized owners retain their
//! children before initialization, finish only after layout, then register in order.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionEvent {
    Bound,
    Child(u32),
    LayoutReturned,
    Registered,
    Show,
    Hide,
    Reset,
}
pub struct PanelOwner {
    pub id: PanelId,
    pub panel: ui_graph::Panel,
    pub descriptor: DescriptorIdentity,
    pub caption: Text,
    /// Common source hit-test policy (+350), retained for input adoption.
    pub hit_mode: u32,
    pub events: Vec<ConstructionEvent>,
    complete: bool,
    registered: bool,
}
impl PanelOwner {
    pub fn bind(
        builder: &mut Builder,
        id: PanelId,
        span: u32,
        names: Option<[Option<&[u8]>; 2]>,
    ) -> Result<Self, String> {
        let group = match id {
            PanelId::Frontend(_) => Group::Secondary,
            PanelId::Auction(_) => Group::Tertiary,
            _ => Group::Primary,
        };
        Self::bind_group(builder, id, group, span, names)
    }
    pub fn bind_group(
        builder: &mut Builder,
        id: PanelId,
        group: Group,
        span: u32,
        names: Option<[Option<&[u8]>; 2]>,
    ) -> Result<Self, String> {
        let entry = registration::entries(group)
            .into_iter()
            .find(|e| e.id == id)
            .ok_or("Unknown panel in supplied group")?;
        let identity = match entry.descriptor {
            registration::Descriptor::Model(_) => DescriptorIdentity::Archive(id),
            registration::Descriptor::Special(_) if id == PanelId::OtherPrimary(17) => {
                DescriptorIdentity::EmbeddedCityNotice
            }
            _ => return Err("Embedded descriptor requires its specialized bind producer".into()),
        };
        let p = entry.object;
        builder.admit_span(p, span)?;
        builder.panel(p)?;
        builder.spans.insert(p, span);
        builder.bind_descriptor_prefix(p, identity, names, group)?;
        let c = &builder.cells;
        let panel = Self::bound_fields(c, &builder.resources, id, p)?;
        Ok(Self {
            id,
            panel,
            descriptor: identity,
            caption: super::super::super::case_zero_factories::text_owner(c, p + 0x188)?,
            hit_mode: c.word(p + 0x350)?,
            events: vec![ConstructionEvent::Bound],
            complete: false,
            registered: false,
        })
    }
    pub(super) fn bound_fields(
        c: &Cells,
        resources: &CpuResources,
        id: PanelId,
        p: u32,
    ) -> Result<ui_graph::Panel, String> {
        let (frame, position, alpha) = if id == PanelId::OtherPrimary(17) {
            (0, [0.; 3], u8::MAX)
        } else {
            let descriptor = resources.descriptor(id)?;
            (descriptor.frame, descriptor.position, descriptor.alpha)
        };
        Ok(ui_graph::Panel {
            group: match id {
                PanelId::Frontend(_) => Group::Secondary,
                PanelId::Auction(_) => Group::Tertiary,
                _ => Group::Primary,
            },
            requested: c.byte(p + 0x345)?,
            moving: c.byte(p + 0x344)?,
            seeking: c.byte(p + 0x347)?,
            draw_enabled: c.byte(p + 0x348)?,
            force_show: c.byte(p + 0x185)?,
            independent: c.byte(p + 0x34e)?,
            block34c: c.byte(p + 0x34c)?,
            disabled1d: c.byte(p + 0x1d)?,
            node_shown1c: c.byte(p + 0x1c)?,
            promote34b: c.byte(p + 0x34b)?,
            block34d: c.byte(p + 0x34d)?,
            f_pointer: None,
            children: Vec::new(),
            frame_count: c.word(p + 0x178)? as i32,
            target: c.word(p + 0x17c)? as i32,
            transition_end: c.word(p + 0x180)? as i32,
            frame,
            position: [position[0], position[1]],
            velocity: [c.float(p + 0x364)?, c.float(p + 0x368)?],
            main_region: match c.word(p + 0x33c)? {
                u32::MAX => None,
                part => Some(part),
            },
            alpha,
            fading: c.byte(p + 0x349)?,
            fade_step: c.byte(p + 0x34a)? as i8,
        })
    }
    /// Transfer the actual caption and primitive metadata after layout returned.
    /// Frozen construction cells are read once; live consumers use this owner.
    pub(super) fn take_bound(
        primitives: &mut Primitives,
        id: PanelId,
    ) -> Result<(Self, super::super::Panel), String> {
        let p = registration::PRIMARY
            .iter()
            .find(|e| e.id == id)
            .ok_or("Unknown panel transfer")?
            .object;
        let primitive = primitives
            .panels
            .get(&p)
            .ok_or("Retained primitive absent")?;
        if primitive.phase != super::super::Phase::Bound
            || primitive.descriptor != Some(DescriptorIdentity::Archive(id))
            || primitives.cells().byte(p + 0x184)? != 1
        {
            return Err("Transfer requires actual bound primitive".into());
        }
        let panel = Self::bound_fields(primitives.cells(), &primitives.resources, id, p)?;
        let hit_mode = primitives.cells().word(p + 0x350)?;
        let caption = primitives
            .texts
            .remove(&(p + 0x188))
            .ok_or("Actual caption already transferred")?;
        let primitive = primitives.panels.remove(&p).unwrap();
        Ok((
            Self {
                id,
                panel,
                descriptor: DescriptorIdentity::Archive(id),
                caption,
                hit_mode,
                events: vec![ConstructionEvent::Bound, ConstructionEvent::LayoutReturned],
                complete: true,
                registered: false,
            },
            primitive,
        ))
    }
    pub fn child(&mut self, key: u32) -> WidgetId {
        let id = WidgetId {
            panel: self.id,
            kind: match self.panel.group {
                Group::Primary => WidgetKind::PrimaryChild(key),
                Group::Secondary => WidgetKind::FrontendChild(key),
                Group::Tertiary => WidgetKind::AuctionChild(key),
            },
        };
        self.panel.children.push(id);
        self.events.push(ConstructionEvent::Child(key));
        id
    }
    pub fn finish_layout(&mut self, builder: &mut Builder) -> Result<(), String> {
        if self.complete {
            return Err("Panel layout cannot replay".into());
        }
        let p = registration::entries(self.panel.group)
            .into_iter()
            .find(|e| e.id == self.id)
            .ok_or("Unknown panel")?
            .object;
        builder.cells.set_byte(p + 0x184, 1)?;
        builder
            .panels
            .get_mut(&p)
            .ok_or("Panel primitive missing")?
            .phase = super::super::Phase::Bound;
        self.complete = true;
        self.events.push(ConstructionEvent::LayoutReturned);
        Ok(())
    }
    pub fn layout_complete(&self) -> bool {
        self.complete
    }
    pub fn mark_registered(&mut self) -> Result<(), String> {
        if !self.complete || self.registered {
            return Err("Panel registration boundary".into());
        }
        self.registered = true;
        self.events.push(ConstructionEvent::Registered);
        Ok(())
    }
    /// Containing caller keeps the specialized owner. Existing typed links
    /// must describe the exact earlier registration prefix; no skipped layout
    /// or reconstruction from frozen construction cells is admitted here.
    pub fn register_in_group(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        let entries = registration::entries(self.panel.group);
        let next = entries
            .get(group.links.len())
            .ok_or("Panel group is full")?;
        if next.id != self.id || !self.complete || self.registered {
            return Err("Registration requires completed next panel slot".into());
        }
        let expected: BTreeSet<_> = entries[..group.links.len()].iter().map(|e| e.id).collect();
        if group.links.identities().collect::<BTreeSet<_>>() != expected {
            return Err("Panel group lacks exact predecessor identities".into());
        }
        group.links.register(self.id)?;
        self.mark_registered()
    }
    pub fn require_registered(&self) -> Result<(), String> {
        if self.registered {
            Ok(())
        } else {
            Err("Panel lifecycle requires registration".into())
        }
    }
    /// Prefix before the specialized refresh. Errors in that refresh retain
    /// moving=1 even for an independent descriptor; finish only after success.
    pub fn begin_show(&mut self) -> Result<bool, String> {
        self.require_registered()?;
        if self.panel.requested != 0 && self.panel.force_show == 0 {
            return Ok(false);
        }
        self.panel.requested = 1;
        self.panel.moving = 1;
        self.events.push(ConstructionEvent::Show);
        Ok(true)
    }
    pub fn finish_show(&mut self) {
        if self.panel.independent != 0 {
            self.panel.moving = 0;
        }
    }
    /// Convenience only when the specialized refresh is RET.
    pub fn show(&mut self) -> Result<bool, String> {
        let changed = self.begin_show()?;
        if changed {
            self.finish_show();
        }
        Ok(changed)
    }
    pub fn begin_hide(&mut self) -> Result<bool, String> {
        self.require_registered()?;
        if self.panel.requested == 0 {
            if self.panel.independent != 0 {
                self.panel.moving = 0;
            }
            return Ok(false);
        }
        self.panel.requested = 0;
        self.panel.moving = 1;
        if self.panel.transition_end > 1 {
            self.panel.velocity = self
                .panel
                .position
                .map(|v| (-f64::from(v) / f64::from(self.panel.transition_end - 1)) as f32);
        }
        self.events.push(ConstructionEvent::Hide);
        Ok(true)
    }
    /// Selection cleanup follows the specialized clear callback, not its prefix.
    pub fn finish_hide(&mut self, group: &mut PointerGroup) {
        if group.selected.is_some_and(|id| id.panel == self.id) {
            group.selected = None;
        }
        if self.panel.independent != 0 {
            self.panel.moving = 0;
        }
    }
    /// Convenience only when the specialized clear callback is RET.
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<bool, String> {
        let changed = self.begin_hide()?;
        if changed {
            self.finish_hide(group);
        }
        Ok(changed)
    }
}
/// Uses the retained bound catalog; no archive reload or second mutable model.
/// Missing normal-field names yield the same empty extent as the native query.
pub fn named(builder: &mut Builder, id: PanelId, name: &str) -> Result<[f32; 4], String> {
    let model = builder
        .resources
        .models
        .get_mut(&id)
        .ok_or("Bound model absent")?;
    let part = model.find(Some(name.as_bytes()))?;
    Ok(model
        .region(
            part,
            model.frame_count().checked_sub(1).ok_or("Empty model")? as usize,
        )?
        .unwrap_or([0.; 4]))
}
pub struct RetainedText {
    pub text: Text,
    pub x: Vec<Option<i16>>,
}
impl RetainedText {
    pub fn new(bounds: [f32; 4]) -> Self {
        let mut text = Text::normal_fields();
        text.bounds = bounds;
        Self {
            text,
            x: Vec::new(),
        }
    }
    pub fn identifier(&mut self, fonts: &mut Fonts, id: u32) -> Result<(), String> {
        self.text.identifier441220_unaligned(fonts, id, &mut self.x)
    }
    pub fn clear(&mut self) -> Result<(), String> {
        self.text.reset_unaligned(&mut self.x)
    }
}

/// Common 43f340 input child. Its Text is embedded; it is not a Visual subtype.
/// Unknown constructor fields stay unknown until their actual writer runs.
pub struct InputControl {
    pub id: WidgetId,
    pub bounds: [f32; 4],
    pub text: RetainedText,
    pub buffer: Vec<u8>,
    pub focused: bool,
    pub caret_visible: Option<bool>,
    pub max_width: i32,
    pub max_length: i32,
    pub enabled: u8,
    pub node_disabled: u8,
    pub flag381: u8,
    pub file_name: bool,
    pub caret_color: u32,
    pub flag388: u8,
    pub caret_alpha: u32,
}
impl InputControl {
    pub fn new(id: WidgetId, bounds: [f32; 4]) -> Self {
        Self {
            id,
            bounds,
            text: RetainedText::new(bounds),
            buffer: Vec::new(),
            focused: false,
            caret_visible: None,
            max_width: -1,
            max_length: -1,
            enabled: 0,
            node_disabled: 0,
            flag381: 1,
            file_name: false,
            caret_color: values::INPUT_CARET_COLOR,
            flag388: 1,
            caret_alpha: 0,
        }
    }
    pub fn focus(&mut self) {
        self.focused = true;
        self.caret_visible = Some(true);
    }
    /// Caller supplies keyboard flush/target effects at the owning boundary.
    pub fn release(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.focused {
            self.refresh(fonts)?;
        }
        self.caret_visible = Some(false);
        self.focused = false;
        Ok(())
    }
    pub fn refresh(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.text.clear()?;
        self.text
            .text
            .literal441770_unaligned(fonts, &self.buffer, &mut self.text.x)
    }
    /// The sample is supplied from the resource owner; never embed game text.
    pub fn set_text(
        &mut self,
        fonts: &mut Fonts,
        bytes: &[u8],
        height_sample: &[u8],
    ) -> Result<(), String> {
        if bytes.len() > values::INPUT_BUFFER_LIMIT || bytes.contains(&0) {
            return Err("Input text leaves bounded byte domain".into());
        }
        self.buffer.clear();
        self.buffer.extend_from_slice(bytes);
        self.text.clear()?;
        self.caret_visible = Some(self.focused);
        self.text.clear()?;
        self.text
            .text
            .literal441770_unaligned(fonts, height_sample, &mut self.text.x)?;
        self.text.align(fonts)?;
        self.refresh(fonts)
    }
}
impl PanelOwner {
    /// Key numbers can repeat across distinct native subtypes (Chat uses zero
    /// for both its first Visual and its input); identity must not alias them.
    pub fn input_child(&mut self, key: u32) -> WidgetId {
        let id = WidgetId {
            panel: self.id,
            kind: match self.panel.group {
                Group::Primary => WidgetKind::PrimaryInput(key),
                Group::Secondary => WidgetKind::FrontendInput(key),
                Group::Tertiary => WidgetKind::AuctionInput(key),
            },
        };
        self.panel.children.push(id);
        self.events.push(ConstructionEvent::Child(key));
        id
    }
}
impl RetainedText {
    /// Transfer alignment output back to the optional-X carrier. Supported
    /// styles write every active X before reading it; capacity tails stay unknown.
    pub fn align(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.text.style > 9 || !self.text.x.is_empty() {
            return Err(
                "Retained alignment requires a supported style and sole X authority".into(),
            );
        }
        self.text.x.resize(self.x.len(), 0);
        let result = self.text.layout(fonts);
        if result.is_ok() {
            for (out, &value) in self
                .x
                .iter_mut()
                .zip(&self.text.x)
                .take(self.text.group.count as usize)
            {
                *out = Some(value);
            }
        }
        self.text.x.clear();
        result
    }
}

impl RetainedText {
    pub fn append_caption(
        &mut self,
        fonts: &mut Fonts,
        caption: &crate::intro::camera_live::property_child::Caption,
    ) -> Result<(), String> {
        use crate::intro::camera_live::property_child::Caption;
        match caption {
            Caption::Empty => self.text.literal441770_unaligned(fonts, b"", &mut self.x),
            Caption::Id(id) => self.identifier(fonts, *id),
            Caption::Bytes(bytes) => self.text.literal441770_unaligned(fonts, bytes, &mut self.x),
            Caption::Glyphs(glyphs) => {
                self.text
                    .append_glyphs_unaligned(fonts, glyphs, &mut self.x)
            }
        }
    }
    pub fn clear_view(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.text.style > 9 || !self.text.x.is_empty() {
            return Err("Retained clear-view requires supported style and sole X owner".into());
        }
        if self.text.dirty != 0
            && self
                .x
                .iter()
                .take(self.text.group.count as usize)
                .any(Option::is_none)
        {
            return Err("Retained clear-view reaches unwritten aligned X".into());
        }
        self.text.x = self.x.iter().map(|x| x.unwrap_or(0)).collect();
        let result = self.text.clear_view(fonts);
        if result.is_ok() {
            for (out, &value) in self
                .x
                .iter_mut()
                .zip(&self.text.x)
                .take(self.text.group.count as usize)
            {
                *out = Some(value);
            }
        }
        self.text.x.clear();
        result
    }
}
