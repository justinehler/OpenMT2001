//! Auction(4): embedded heading and action labels, with no allocated children.
use super::typed_panel::{ConstructionEvent, PanelOwner, RetainedText, named};
use super::*;
use openmt2001::gameplay_values::panels as values;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    EmbeddedLabel(usize),
    EmbeddedHeading,
    Heading,
    ClearLabel(usize),
}
pub struct LayoutPanel {
    pub owner: PanelOwner,
    pub heading: RetainedText,
    pub labels: [RetainedText; values::AUCTION_PARTICIPANTS],
    pub backing: [f32; 4],
    pub area: [f32; 4],
    pub events: Vec<Event>,
    started: bool,
    failed: bool,
}
impl LayoutPanel {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Auction(4), 0xf74, None)?,
            heading: RetainedText::new([0.; 4]),
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            backing: [0.; 4],
            area: [0.; 4],
            events: (0..values::AUCTION_PARTICIPANTS)
                .map(Event::EmbeddedLabel)
                .chain([Event::EmbeddedHeading])
                .collect(),
            started: false,
            failed: false,
        })
    }
    fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Auction layout cannot replay".into());
        }
        self.started = true;
        let result: Result<(), String> = (|| {
            self.heading.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.heading.text.extent440900(named(
                builder,
                self.owner.id,
                "AUCTION_LAYOUT_TITLE",
            )?)?;
            self.heading
                .text
                .set_font(fonts, values::AUCTION_LABEL_FONT)?;
            self.heading.clear()?;
            self.heading
                .identifier(fonts, values::AUCTION_LAYOUT_TITLE)?;
            self.events.push(Event::Heading);
            for (i, label) in self.labels.iter_mut().enumerate() {
                label.text.set_font(fonts, values::AUCTION_LABEL_FONT)?;
                label.clear()?;
                self.events.push(Event::ClearLabel(i));
            }
            self.backing = named(builder, self.owner.id, "AUCTION_LAYOUT_BACKING")?;
            self.area = named(builder, self.owner.id, "AUCTION_LAYOUT_AREA")?;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Auction layout failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn show(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.show()?;
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    /// Source specialized reset and phase handlers return without mutations.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(&self, _code: u32, _action: u32) -> Result<(), String> {
        self.ready()
    }
    /// Projection/label providers supply the actual per-player action text and
    /// bounds. Update the same embedded Text; callers retain the draw gates.
    pub fn action_label(
        &mut self,
        slot: usize,
        bounds: [f32; 4],
        text: Option<&[u8]>,
        fonts: &mut Fonts,
    ) -> Result<&RetainedText, String> {
        self.ready()?;
        let label = self
            .labels
            .get_mut(slot)
            .ok_or("Auction action label slot absent")?;
        let result: Result<(), String> = (|| {
            label.text.extent440900(bounds)?;
            label.clear()?;
            if let Some(text) = text {
                label
                    .text
                    .literal441770_unaligned(fonts, text, &mut label.x)?;
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result?;
        Ok(label)
    }
}
impl Tertiary {
    pub fn construct_layout(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(4))?;
        if self.layout.is_some() {
            return Err("Auction layout already retained".into());
        }
        let result: Result<(), String> = (|| {
            self.layout = Some(LayoutPanel::begin(&mut self.builder)?);
            self.layout
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts)?;
            let mut panel = self.layout.take().unwrap();
            let result = self.register(&mut panel.owner);
            self.layout = Some(panel);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{fonts, tertiary, through_clock};
    use super::*;
    use crate::intro::camera_live::ui_graph::WidgetKind;
    #[test]
    fn layout_owns_seven_embedded_texts_at_third_slot() {
        let (mut t, mut f) = (tertiary(), fonts());
        assert!(t.construct_layout(&mut f).is_err());
        assert!(t.layout.is_none());
        through_clock(&mut t, &mut f);
        t.construct_layout(&mut f).unwrap();
        assert_eq!(t.group.links.head, Some(PanelId::Auction(4)));
        assert_eq!(t.group.links.len(), 3);
        let q = t.layout.as_mut().unwrap();
        assert_eq!(
            q.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Auction(4))
        );
        assert!(q.owner.panel.children.is_empty());
        assert_eq!(
            q.events,
            (0..values::AUCTION_PARTICIPANTS)
                .map(Event::EmbeddedLabel)
                .chain([Event::EmbeddedHeading, Event::Heading])
                .chain((0..values::AUCTION_PARTICIPANTS).map(Event::ClearLabel))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            q.owner.events,
            vec![
                ConstructionEvent::Bound,
                ConstructionEvent::LayoutReturned,
                ConstructionEvent::Registered
            ]
        );
        assert_eq!(q.heading.text.group.row(0).unwrap(), [1]);
        assert_eq!(q.heading.text.font, values::AUCTION_LABEL_FONT);
        assert!(
            q.labels
                .iter()
                .all(|l| l.text.group.count == 0 && l.text.font == values::AUCTION_LABEL_FONT)
        );
        let heading = &q.heading as *const _;
        q.show().unwrap();
        q.action_label(2, [1., 3., 81., 43.], Some(b"Explore"), &mut f)
            .unwrap();
        assert_eq!(
            q.labels[2].text.group.row(0).unwrap(),
            f.map(b"Explore").unwrap()
        );
        q.event(12, 1).unwrap();
        q.reset().unwrap();
        assert_eq!(
            q.labels[2].text.group.row(0).unwrap(),
            f.map(b"Explore").unwrap()
        );
        t.group.selected = Some(WidgetId {
            panel: q.owner.id,
            kind: WidgetKind::Panel,
        });
        q.hide(&mut t.group).unwrap();
        assert_eq!(t.group.selected, None);
        assert_eq!(heading, &q.heading as *const _);
        assert!(t.construct_layout(&mut f).is_err());
        assert!(t.require_complete().is_err());
    }
    #[test]
    fn layout_font_failure_keeps_bound_heading_and_no_registration() {
        let (mut t, mut f) = (tertiary(), fonts());
        through_clock(&mut t, &mut f);
        f.fonts.remove(&values::AUCTION_LABEL_FONT);
        assert!(t.construct_layout(&mut f).is_err());
        let q = t.layout.as_ref().unwrap();
        assert_ne!(q.heading.text.bounds, [0.; 4]);
        assert!(!q.owner.layout_complete());
        assert!(q.owner.require_registered().is_err());
        assert_eq!(t.group.links.len(), 2);
        assert!(t.failed());
        assert!(t.construct_layout(&mut f).is_err());
    }
}
