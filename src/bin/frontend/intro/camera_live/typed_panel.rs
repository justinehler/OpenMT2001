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
        let entry = registration::PRIMARY
            .iter()
            .find(|e| e.id == id)
            .ok_or("Unknown Primary panel")?;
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
        builder.bind_descriptor_prefix(p, identity, names, Group::Primary)?;
        let (frame, position, alpha) = if identity == DescriptorIdentity::EmbeddedCityNotice {
            (0, [0.; 3], u8::MAX)
        } else {
            let descriptor = builder.resources.descriptor(id)?;
            (descriptor.frame, descriptor.position, descriptor.alpha)
        };
        let c = &builder.cells;
        let panel = ui_graph::Panel {
            group: Group::Primary,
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
            frame: frame,
            position: [position[0], position[1]],
            velocity: [c.float(p + 0x364)?, c.float(p + 0x368)?],
            main_region: None,
            alpha: alpha,
            fading: c.byte(p + 0x349)?,
            fade_step: c.byte(p + 0x34a)? as i8,
        };
        Ok(Self {
            id,
            panel,
            descriptor: identity,
            caption: super::super::super::case_zero_factories::text_owner(c, p + 0x188)?,
            events: vec![ConstructionEvent::Bound],
            complete: false,
            registered: false,
        })
    }
    pub fn child(&mut self, key: u32) -> WidgetId {
        let id = WidgetId {
            panel: self.id,
            kind: WidgetKind::PrimaryChild(key),
        };
        self.panel.children.push(id);
        self.events.push(ConstructionEvent::Child(key));
        id
    }
    pub fn finish_layout(&mut self, builder: &mut Builder) -> Result<(), String> {
        if self.complete {
            return Err("Panel layout cannot replay".into());
        }
        let p = registration::PRIMARY
            .iter()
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
    pub fn require_registered(&self) -> Result<(), String> {
        if self.registered {
            Ok(())
        } else {
            Err("Panel lifecycle requires registration".into())
        }
    }
    /// Caller performs specialized refresh synchronously after this prefix.
    pub fn show(&mut self) -> Result<bool, String> {
        self.require_registered()?;
        if self.panel.requested != 0 && self.panel.force_show == 0 {
            return Ok(false);
        }
        self.panel.requested = 1;
        self.panel.moving = u8::from(self.panel.independent == 0);
        self.events.push(ConstructionEvent::Show);
        Ok(true)
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<bool, String> {
        self.require_registered()?;
        if self.panel.requested == 0 {
            return Ok(false);
        }
        self.panel.requested = 0;
        self.panel.moving = u8::from(self.panel.independent == 0);
        if self.panel.transition_end > 1 {
            self.panel.velocity = self
                .panel
                .position
                .map(|v| (-f64::from(v) / f64::from(self.panel.transition_end - 1)) as f32);
        }
        if group.selected.is_some_and(|id| id.panel == self.id) {
            group.selected = None;
        }
        self.events.push(ConstructionEvent::Hide);
        Ok(true)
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
