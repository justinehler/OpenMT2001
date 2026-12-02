//! Auction(0) retains the sale and high-bidder captions and original hide reentry.
use super::typed_panel::{ConstructionEvent, PanelOwner, RetainedText, named};
use super::*;
use openmt2001::gameplay_values::panels as values;
pub trait Host {
    fn active(&mut self) -> Result<bool, String>;
    fn lot_caption(&mut self, identifier: u32) -> Result<Vec<u8>, String>;
    fn bidder_caption(&mut self, identifier: u32) -> Result<Vec<u8>, String>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Embedded(u8),
    Label(u8),
}
pub struct SalePanel {
    pub owner: PanelOwner,
    pub labels: [RetainedText; 2],
    pub backing: [f32; 4],
    pub events: Vec<Event>,
    started: bool,
    failed: bool,
}
impl SalePanel {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Auction(0), 0x6f0, None)?,
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            backing: [0.; 4],
            events: vec![Event::Embedded(0), Event::Embedded(1)],
            started: false,
            failed: false,
        })
    }
    fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Auction sale layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (i, name) in ["AUCTION_TOP_SALE_AREA", "AUCTION_TOP_BID_INFO_LABEL"]
                .into_iter()
                .enumerate()
            {
                let label = &mut self.labels[i];
                label.text.style440650(
                    values::PANEL_CENTER_STYLE,
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                label
                    .text
                    .extent440900(named(builder, self.owner.id, name)?)?;
                label.text.set_font(fonts, values::AUCTION_SALE_FONTS[i])?;
                label.clear()?;
                label.identifier(fonts, values::AUCTION_SALE_INITIAL_IDS[i])?;
                self.events.push(Event::Label(i as u8));
            }
            self.backing = named(builder, self.owner.id, "AUCTION_TOP_BACKING")?;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Auction sale failed; no replay".into());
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
        if self.owner.begin_hide()? {
            // Native clear-layout calls present on this same object. Selection
            // cleanup still follows the synchronous nested show, even reopened.
            self.show()?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if code != 1 || !self.owner.panel.body() || self.owner.panel.block34c != 0 {
            return Ok(());
        }
        let result = (|| {
            if !host.active()? {
                return Ok(());
            }
            self.labels[0].clear()?;
            let bytes = host.lot_caption(values::AUCTION_SALE_FORMAT_IDS[0])?;
            self.labels[0]
                .text
                .literal441770_unaligned(fonts, &bytes, &mut self.labels[0].x)?;
            self.labels[1].clear()?;
            let bytes = host.bidder_caption(values::AUCTION_SALE_FORMAT_IDS[1])?;
            self.labels[1]
                .text
                .literal441770_unaligned(fonts, &bytes, &mut self.labels[1].x)?;
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
impl Tertiary {
    pub fn construct_sale(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(0))?;
        if self.sale.is_some() {
            return Err("Auction sale already retained".into());
        }
        let result = (|| {
            self.sale = Some(SalePanel::begin(&mut self.builder)?);
            self.sale
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts)?;
            let mut panel = self.sale.take().unwrap();
            let result = self.register(&mut panel.owner);
            self.sale = Some(panel);
            result
        })();
        self.failed = result.is_err();
        result
    }
    /// Seven real retained layouts are complete. This is a construction-only
    /// boundary; complete process installation still requires all three groups.
    pub fn require_layouts(&self) -> Result<(), String> {
        let owners = [
            self.prompt.as_ref().map(|p| &p.owner),
            self.clock.as_ref().map(|p| &p.owner),
            self.layout.as_ref().map(|p| &p.owner),
            self.map.as_ref().map(|p| &p.owner),
            self.bid.as_ref().map(|p| &p.owner),
            self.timer.as_ref().map(|p| &p.owner),
            self.sale.as_ref().map(|p| &p.owner),
        ];
        if self.failed || self.group.links.len() != owners.len() {
            return Err("Tertiary requires all completed real layouts".into());
        }
        let expected = registration::entries(Group::Tertiary)
            .into_iter()
            .map(|entry| entry.id)
            .collect::<BTreeSet<_>>();
        if self.group.links.identities().collect::<BTreeSet<_>>() != expected {
            return Err("Tertiary links contain different panel identities".into());
        }
        for (entry, owner) in registration::entries(Group::Tertiary)
            .into_iter()
            .zip(owners)
        {
            let owner = owner.ok_or("Tertiary typed owner absent")?;
            if owner.id != entry.id
                || owner.panel.group != Group::Tertiary
                || owner.descriptor != DescriptorIdentity::Archive(entry.id)
                || !owner.layout_complete()
            {
                return Err("Tertiary owner or descriptor identity differs".into());
            }
            owner.require_registered()?;
            if self.builder.resources.resolve(owner.id)? != Some(owner.id) {
                return Err("Tertiary source model identity differs".into());
            }
        }
        self.group.links.validate()
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{fonts, tertiary, through_timer};
    use super::*;
    use crate::intro::camera_live::ui_graph::WidgetKind;
    struct Services {
        active: bool,
        calls: Vec<u32>,
        fail_bidder: bool,
    }
    impl Default for Services {
        fn default() -> Self {
            Self {
                active: true,
                calls: Vec::new(),
                fail_bidder: false,
            }
        }
    }
    impl Host for Services {
        fn active(&mut self) -> Result<bool, String> {
            Ok(self.active)
        }
        fn lot_caption(&mut self, id: u32) -> Result<Vec<u8>, String> {
            self.calls.push(id);
            Ok(b"Lot".to_vec())
        }
        fn bidder_caption(&mut self, id: u32) -> Result<Vec<u8>, String> {
            self.calls.push(id);
            if self.fail_bidder {
                Err("invented format refusal".into())
            } else {
                Ok(b"Now".to_vec())
            }
        }
    }
    #[test]
    fn sale_retains_two_labels_and_completes_exact_seven_panel_order() {
        let (mut t, mut f) = (tertiary(), fonts());
        assert!(t.construct_sale(&mut f).is_err());
        assert!(t.require_layouts().is_err());
        through_timer(&mut t, &mut f);
        assert!(t.require_layouts().is_err());
        t.construct_sale(&mut f).unwrap();
        t.require_layouts().unwrap();
        assert!(t.require_complete().is_err());
        let actual_links = t.group.links.clone();
        t.group.links = Links::synthetic_draw_order(&[
            PanelId::D,
            PanelId::A,
            PanelId::B,
            PanelId::C,
            PanelId::E,
            PanelId::F,
            PanelId::G,
        ]);
        assert!(t.require_layouts().is_err());
        t.group.links = actual_links;
        t.require_layouts().unwrap();
        assert_eq!(t.group.links.len(), 7);
        assert_eq!(t.group.links.tail, Some(PanelId::Auction(6)));
        let mut id = t.group.links.head;
        for i in 0..7 {
            assert_eq!(id, Some(PanelId::Auction(i)));
            id = t.group.links.next(id.unwrap()).unwrap();
        }
        assert_eq!(id, None);
        assert_eq!(
            t.descriptors,
            (0..7).map(PanelId::Auction).collect::<Vec<_>>()
        );
        let q = t.sale.as_mut().unwrap();
        assert_eq!(
            q.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Auction(0))
        );
        assert_eq!(
            q.events,
            vec![
                Event::Embedded(0),
                Event::Embedded(1),
                Event::Label(0),
                Event::Label(1)
            ]
        );
        assert!(q.owner.panel.children.is_empty());
        assert!(q.labels.iter().all(|l| l.text.group.row(0).unwrap() == [1]));
        let pointers = q.labels.each_ref().map(|l| l as *const _);
        let mut host = Services::default();
        q.event(1, &mut f, &mut host).unwrap();
        assert!(host.calls.is_empty());
        q.show().unwrap();
        q.owner.panel.moving = 0;
        q.event(1, &mut f, &mut host).unwrap();
        assert_eq!(host.calls, values::AUCTION_SALE_FORMAT_IDS);
        assert_eq!(
            q.labels[0].text.group.row(0).unwrap(),
            f.map(b"Lot").unwrap()
        );
        assert_eq!(
            q.labels[1].text.group.row(0).unwrap(),
            f.map(b"Now").unwrap()
        );
        host.active = false;
        host.calls.clear();
        q.event(1, &mut f, &mut host).unwrap();
        assert!(host.calls.is_empty());
        let labels = q.labels.each_ref().map(|l| l.text.group.bytes.clone());
        q.reset().unwrap();
        t.group.selected = Some(WidgetId {
            panel: q.owner.id,
            kind: WidgetKind::Panel,
        });
        q.hide(&mut t.group).unwrap();
        assert_eq!(q.owner.panel.requested, 1);
        assert_eq!(t.group.selected, None);
        assert_eq!(
            q.owner.events[q.owner.events.len() - 2..],
            [ConstructionEvent::Hide, ConstructionEvent::Show]
        );
        assert_eq!(
            labels,
            q.labels.each_ref().map(|l| l.text.group.bytes.clone())
        );
        assert_eq!(pointers, q.labels.each_ref().map(|l| l as *const _));
        assert!(t.construct_sale(&mut f).is_err());
    }
    #[test]
    fn sale_layout_failure_keeps_first_caption_and_refuses_final_registration() {
        let (mut t, mut f) = (tertiary(), fonts());
        through_timer(&mut t, &mut f);
        f.fonts.remove(&values::AUCTION_SALE_FONTS[1]);
        assert!(t.construct_sale(&mut f).is_err());
        let q = t.sale.as_ref().unwrap();
        assert_eq!(q.labels[0].text.group.row(0).unwrap(), [1]);
        assert!(!q.owner.layout_complete());
        assert_eq!(t.group.links.len(), 6);
        assert!(t.failed());
        assert!(t.require_layouts().is_err());
        assert!(t.construct_sale(&mut f).is_err());
    }
    #[test]
    fn sale_format_failure_retains_first_update_and_forbids_replay() {
        let (mut t, mut f) = (tertiary(), fonts());
        through_timer(&mut t, &mut f);
        t.construct_sale(&mut f).unwrap();
        let q = t.sale.as_mut().unwrap();
        q.show().unwrap();
        q.owner.panel.moving = 0;
        let mut host = Services {
            fail_bidder: true,
            ..Default::default()
        };
        assert!(q.event(1, &mut f, &mut host).is_err());
        assert_eq!(
            q.labels[0].text.group.row(0).unwrap(),
            f.map(b"Lot").unwrap()
        );
        assert_eq!(q.labels[1].text.group.count, 0);
        assert_eq!(host.calls, values::AUCTION_SALE_FORMAT_IDS);
        assert!(q.event(1, &mut f, &mut host).is_err());
        assert_eq!(host.calls.len(), 2);
        assert!(q.reset().is_err());
    }
}
