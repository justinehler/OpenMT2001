//! Auction(3): one embedded title and a retained hover-only navigator map.
use super::typed_panel::{ConstructionEvent, PanelOwner, RetainedText, named};
use super::*;
use openmt2001::{
    auction_panel::{
        MapBlock,
        map_hover::{self, Hover, Request},
    },
    gameplay_values::panels as values,
};
pub trait Host {
    fn reset_cursor(&mut self) -> Result<(), String>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    EmbeddedTitle,
    EmbeddedNavigator,
    Title,
    TitleArea,
    MapArea,
}
pub struct MapPanel {
    pub owner: PanelOwner,
    pub title: RetainedText,
    pub title_area: [f32; 4],
    pub map_area: [f32; 4],
    pub backing: [f32; 4],
    pub hover: Hover,
    pub events: Vec<Event>,
    started: bool,
    failed: bool,
}
impl MapPanel {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Auction(3), 0x17a4, None)?,
            title: RetainedText::new([0.; 4]),
            title_area: [0.; 4],
            map_area: [0.; 4],
            backing: [0.; 4],
            hover: Hover::default(),
            events: vec![Event::EmbeddedTitle, Event::EmbeddedNavigator],
            started: false,
            failed: false,
        })
    }
    fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Auction map layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            self.title.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.title
                .text
                .extent440900(named(builder, self.owner.id, "AUCTION_MAP_TITLE")?)?;
            self.title
                .text
                .set_font(fonts, values::AUCTION_LABEL_FONT)?;
            self.title.clear()?;
            self.title.identifier(fonts, values::AUCTION_MAP_TITLE)?;
            self.events.push(Event::Title);
            self.title_area = named(builder, self.owner.id, "AUCTION_MAP_AREA")?;
            self.events.push(Event::TitleArea);
            self.map_area = named(builder, self.owner.id, "AUCTION_MAP_AREA")?;
            self.events.push(Event::MapArea);
            self.backing = named(builder, self.owner.id, "AUCTION_MAP_BACKING")?;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Auction map failed; no replay".into());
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
    /// Common clear-selection is RET; hover and embedded title remain retained.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        _code: u32,
        pointer: Option<[i32; 2]>,
        blocked: bool,
        modal: bool,
        restricted: Option<i32>,
        blocks: &[MapBlock],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if !self.owner.panel.body() || self.owner.panel.block34c != 0 {
            return Ok(());
        }
        let position = self.owner.panel.position;
        let request = Request {
            bounds: std::array::from_fn(|i| self.map_area[i] + position[i % 2]),
            pointer,
            blocked,
            modal,
            restricted,
        };
        let result = (|| {
            // Native cursor reset precedes hover mutation. A refused callback
            // leaves the previous hover in this same embedded map owner.
            if request.inside() {
                host.reset_cursor()?;
            }
            self.hover = map_hover::track(request, self.hover, blocks);
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
impl Tertiary {
    pub fn construct_map(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(3))?;
        if self.map.is_some() {
            return Err("Auction map already retained".into());
        }
        let result = (|| {
            self.map = Some(MapPanel::begin(&mut self.builder)?);
            self.map
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts)?;
            let mut panel = self.map.take().unwrap();
            let result = self.register(&mut panel.owner);
            self.map = Some(panel);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{fonts, tertiary, through_layout};
    use super::*;
    #[derive(Default)]
    struct Cursor {
        calls: usize,
        fail: bool,
    }
    impl Host for Cursor {
        fn reset_cursor(&mut self) -> Result<(), String> {
            self.calls += 1;
            if self.fail {
                Err("authored cursor failure".into())
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn map_retains_title_bounds_and_hover_at_fourth_slot() {
        let (mut t, mut f) = (tertiary(), fonts());
        assert!(t.construct_map(&mut f).is_err());
        through_layout(&mut t, &mut f);
        t.construct_map(&mut f).unwrap();
        assert_eq!(t.group.links.head, Some(PanelId::Auction(3)));
        assert_eq!(t.group.links.len(), 4);
        let q = t.map.as_mut().unwrap();
        assert_eq!(
            q.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Auction(3))
        );
        assert!(q.owner.panel.children.is_empty());
        assert_eq!(
            q.events,
            vec![
                Event::EmbeddedTitle,
                Event::EmbeddedNavigator,
                Event::Title,
                Event::TitleArea,
                Event::MapArea
            ]
        );
        assert_eq!(q.title.text.group.row(0).unwrap(), [1]);
        assert_eq!(q.title_area, q.map_area);
        let title = &q.title as *const _;
        let labels = q.title.text.group.bytes.clone();
        let mut host = Cursor::default();
        let block = MapBlock {
            category: 9,
            flags: 0,
            center: [0.; 2],
            size: [500.; 2],
            color: 0,
            owner: None,
        };
        let bounds = q.map_area;
        let point = [
            ((bounds[0] + bounds[2]) * 0.5) as i32,
            ((bounds[1] + bounds[3]) * 0.5) as i32,
        ];
        q.event(
            1,
            Some(point),
            false,
            false,
            None,
            &[block.clone()],
            &mut host,
        )
        .unwrap();
        assert_eq!(host.calls, 0);
        q.show().unwrap();
        q.owner.panel.moving = 0;
        q.event(
            12,
            Some(point),
            false,
            false,
            None,
            &[block.clone()],
            &mut host,
        )
        .unwrap();
        assert_eq!(q.hover.category, Some(9));
        assert_eq!(host.calls, 1);
        q.event(1, Some(point), false, true, None, &[], &mut host)
            .unwrap();
        assert_eq!(q.hover.category, Some(9));
        q.reset().unwrap();
        q.hide(&mut t.group).unwrap();
        assert_eq!(q.hover.category, Some(9));
        assert_eq!(title, &q.title as *const _);
        assert_eq!(labels, q.title.text.group.bytes);
        q.show().unwrap();
        q.owner.panel.moving = 0;
        q.event(1, None, false, false, None, &[], &mut host)
            .unwrap();
        assert_eq!(q.hover.category, None);
        assert!(t.construct_map(&mut f).is_err());
        assert!(t.require_complete().is_err());
    }
    #[test]
    fn map_failures_retain_title_and_close_callbacks() {
        let (mut t, mut f) = (tertiary(), fonts());
        through_layout(&mut t, &mut f);
        f.fonts.remove(&values::AUCTION_LABEL_FONT);
        assert!(t.construct_map(&mut f).is_err());
        let q = t.map.as_ref().unwrap();
        assert_ne!(q.title.text.bounds, [0.; 4]);
        assert!(!q.owner.layout_complete());
        assert_eq!(t.group.links.len(), 3);
        assert!(t.failed());
        let (mut t, mut f) = (tertiary(), fonts());
        through_layout(&mut t, &mut f);
        t.construct_map(&mut f).unwrap();
        let q = t.map.as_mut().unwrap();
        q.show().unwrap();
        q.owner.panel.moving = 0;
        let bounds = q.map_area;
        let point = [
            ((bounds[0] + bounds[2]) * 0.5) as i32,
            ((bounds[1] + bounds[3]) * 0.5) as i32,
        ];
        let previous = q.hover;
        let mut host = Cursor {
            calls: 0,
            fail: true,
        };
        assert!(
            q.event(1, Some(point), false, false, None, &[], &mut host)
                .is_err()
        );
        assert_eq!(q.hover, previous);
        assert!(q.reset().is_err());
        assert!(
            q.event(1, Some(point), false, false, None, &[], &mut host)
                .is_err()
        );
        assert_eq!(host.calls, 1);
    }
}
