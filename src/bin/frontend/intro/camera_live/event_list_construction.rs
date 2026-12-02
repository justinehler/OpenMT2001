//! Event List retains construction order independently of its text draw order.
use super::{typed_panel::*, *};
pub struct EventList {
    pub owner: PanelOwner,
    pub layout: Vec<crate::event_list::Label>,
    pub labels: Vec<Box<RetainedText>>,
}
impl EventList {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let id = PanelId::OtherPrimary(2);
        let owner = PanelOwner::bind(builder, id, 0x490, None)?;
        Ok(Self {
            owner,
            layout: Vec::new(),
            labels: Vec::new(),
        })
    }
    pub fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if !self.layout.is_empty() {
            return Err("Event List layout cannot replay".into());
        }
        self.layout =
            crate::event_list::construction_labels(|name| named(builder, self.owner.id, name))?;
        for (key, region) in self.layout.iter().enumerate() {
            self.owner.child(key as u32);
            self.labels.push(Box::new(RetainedText::new(region.bounds)));
            let label = self.labels.last_mut().unwrap();
            label.text.set_font(fonts, values::EVENT_FONT)?;
            label.identifier(fonts, region.id)?;
            label.text.style440650(
                if region.centered {
                    values::PANEL_CENTER_STYLE
                } else {
                    values::PANEL_LEFT_STYLE
                },
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        self.owner.finish_layout(builder)
    }
    pub fn show(&mut self) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.owner.panel.position = values::EVENT_POSITION;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.owner.hide(group)?;
        Ok(())
    }
    /// Native specialized clear-selection and phase handlers are RET.
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(&self, _code: u32, _action: u32) -> Result<(), String> {
        self.owner.require_registered()
    }
    pub fn draw_labels(&self) -> impl Iterator<Item = &RetainedText> {
        values::EVENT_TEXT_ORDER
            .into_iter()
            .filter_map(|i| self.labels.get(i).map(Box::as_ref))
    }
}
