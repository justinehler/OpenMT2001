//! Auction(5) uses the native clock family with a distinct retained owner.
use super::primary_construction::clock_construction::{Clock, Input};
use super::*;
impl Tertiary {
    pub fn construct_clock(&mut self, input: &Input, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(5))?;
        if self.clock.is_some() {
            return Err("Auction clock cannot replay".into());
        }
        let result = (|| {
            self.clock = Some(Clock::begin_for(&mut self.builder, PanelId::Auction(5))?);
            self.clock
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, input, fonts)?;
            let mut clock = self.clock.take().unwrap();
            let result = self.register(&mut clock.owner);
            self.clock = Some(clock);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::super::visual_construction::ImageRef;
    use super::super::tests::{HostLog, fonts, modal, tertiary};
    use super::primary_construction::clock_construction::{Action, CurrencyText, Event};
    use super::*;
    use crate::intro::camera_live::ui_graph::WidgetKind;
    use openmt2001::{card_panel::Entry, gameplay_values::panels as values};
    pub(super) fn input() -> Input {
        Input {
            images: (0..400).map(|i| (i, ImageRef::Null)).collect(),
            initial_text: b"Seed".to_vec(),
            empty: Vec::new(),
        }
    }
    #[test]
    fn auction_clock_retains_order_labels_and_second_registration() {
        let (mut t, mut f) = (tertiary(), fonts());
        assert!(t.construct_clock(&input(), &mut f).is_err());
        assert!(t.clock.is_none());
        modal(&mut t, &mut f, &mut HostLog::default()).unwrap();
        t.construct_clock(&input(), &mut f).unwrap();
        assert_eq!(t.group.links.head, Some(PanelId::Auction(5)));
        assert_eq!(t.group.links.tail, Some(PanelId::Auction(6)));
        let q = t.clock.as_mut().unwrap();
        assert_eq!(
            q.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Auction(5))
        );
        assert_eq!(q.owner.panel.group, Group::Tertiary);
        assert_eq!(
            q.owner
                .panel
                .children
                .iter()
                .map(|c| c.kind)
                .collect::<Vec<_>>(),
            (0..3).map(WidgetKind::AuctionChild).collect::<Vec<_>>()
        );
        assert_eq!(
            q.events,
            (0..3)
                .map(Event::Embedded)
                .chain((0..12).map(Event::Region))
                .chain((0..3).map(Event::Label))
                .chain((0..3).map(Event::Icon))
                .chain([Event::Reset])
                .collect::<Vec<_>>()
        );
        assert!(
            q.labels
                .iter()
                .all(|l| l.text.group.row(0).unwrap() == f.map(b"Seed").unwrap())
        );
        let pointers = q.icons.iter().map(|v| &**v as *const _).collect::<Vec<_>>();
        let mut runtime = openmt2001::time_panel::Runtime::default();
        let currency = CurrencyText {
            raw_symbol: b"W",
            suffix: true,
        };
        q.show(
            &mut runtime,
            9.,
            0,
            &mut f,
            b"Lumen",
            &currency,
            b"Interval",
        )
        .unwrap();
        assert_eq!(
            q.labels[0].text.group.row(0).unwrap(),
            f.map(b"Lumen").unwrap()
        );
        q.owner.panel.moving = 0;
        let entry = Entry {
            enabled: true,
            mode: 1,
            target: false,
        };
        q.tick(
            &mut runtime,
            9.,
            entry,
            false,
            &mut f,
            b"Morrow",
            &currency,
            b"Span",
        )
        .unwrap();
        assert_eq!(
            q.labels[0].text.group.row(0).unwrap(),
            f.map(b"Morrow").unwrap()
        );
        assert_eq!(q.action(12, 0, entry).unwrap(), Some(Action::Options));
        t.group.selected = Some(q.owner.panel.children[1]);
        q.hide(&mut t.group).unwrap();
        assert_eq!(t.group.selected, None);
        q.reset().unwrap();
        assert_eq!(
            pointers,
            q.icons.iter().map(|v| &**v as *const _).collect::<Vec<_>>()
        );
        assert!(t.construct_clock(&input(), &mut f).is_err());
        assert!(t.require_complete().is_err());
    }
    #[test]
    fn auction_clock_failure_retains_first_control_without_registering() {
        let (mut t, mut f) = (tertiary(), fonts());
        modal(&mut t, &mut f, &mut HostLog::default()).unwrap();
        f.fonts.remove(&values::CLOCK_ICON_FONT);
        assert!(t.construct_clock(&input(), &mut f).is_err());
        let q = t.clock.as_ref().unwrap();
        assert_eq!(q.icons.len(), 1);
        assert_eq!(
            q.labels[2].text.group.row(0).unwrap(),
            f.map(b"Seed").unwrap()
        );
        assert!(!q.owner.layout_complete());
        assert!(q.owner.require_registered().is_err());
        assert_eq!(t.group.links.len(), 1);
        assert!(t.failed());
    }
}
