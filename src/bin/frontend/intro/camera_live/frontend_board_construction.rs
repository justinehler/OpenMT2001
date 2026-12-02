//! Secondary19 board selector. Only the first two of its ten embedded Texts
//! are initialized by layout; the source creates one action and two key0 subtypes.
use super::super::frontend_controls::{RowGroup, Scroll, ScrollEvents, ScrollResources};
use super::{frontend_text::*, typed_panel::*, *};
use crate::intro::camera_live::ui_graph::WidgetKind;
pub struct Resources<'a> {
    pub regions: [&'a str; 5],
    pub scroll: ScrollResources,
}
pub struct Board<'a> {
    pub name: &'a [u8],
    pub caption: &'a [u8],
    pub current: bool,
}
pub trait Host {
    fn normalize_scroll_width(&mut self) -> Result<i32, String>;
    fn marker_before_rows(&mut self) -> Result<i32, String>;
    fn select_board_name(&mut self, name: &[u8]) -> Result<(), String>;
    fn overlay_board_font(&mut self, name: &[u8]) -> Result<bool, String>;
    fn currency_format(&mut self) -> Result<(), String>;
    fn rebuild_properties(&mut self) -> Result<(), String>;
    fn read_board_parameters(&mut self, name: &[u8]) -> Result<(), String>;
    fn select_board_texture(&mut self) -> Result<(), String>;
    fn input_activity(&mut self) -> Result<(), String>;
    fn present_options(&mut self) -> Result<(), String>;
}
pub struct BoardSelector {
    pub owner: PanelOwner,
    pub texts: [RetainedText; 10],
    pub regions: [[f32; 4]; 5],
    pub action: Option<Box<Action>>,
    pub listing: Option<Box<RowGroup>>,
    pub scroll: Option<Box<Scroll>>,
    pub names: Vec<Vec<u8>>,
    started: bool,
    failed: bool,
}
// The source Board::event handles12 and29; indicator event25 is a real RET.
struct BoardScrollEvent;
impl ScrollEvents for BoardScrollEvent {
    fn changed(&mut self, _: u32, _: i32) -> Result<(), String> {
        Ok(())
    }
}
impl BoardSelector {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(19), values::FRONTEND_BOARD_SPAN, None)?,
            texts: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            regions: [[0.; 4]; 5],
            action: None,
            listing: None,
            scroll: None,
            names: Vec::new(),
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.started {
            return Err("Board layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (bounds, name) in self.regions.iter_mut().zip(r.regions) {
                *bounds = named(b, self.owner.id, name)?;
            }
            for row in 0..values::FRONTEND_BOARD_LABEL_IDS.len() {
                let text = &mut self.texts[row];
                text.text.style440650(
                    values::PANEL_CENTER_STYLE,
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                text.text.extent440900(self.regions[row])?;
                text.text
                    .set_font(f, values::FRONTEND_BOARD_LABEL_FONTS[row])?;
                text.clear()?;
                text.text.line_mode = 1;
                text.identifier(f, values::FRONTEND_BOARD_LABEL_IDS[row])?;
            }
            self.owner.child(1);
            self.action = Some(Box::new(Action::new(values::FRONTEND_STATS_OK_RGB)));
            let spec = ActionResource {
                region: r.regions[4],
                identifier: values::FRONTEND_STATS_OK,
                rgb: values::FRONTEND_STATS_OK_RGB,
            };
            self.action.as_mut().unwrap().initialize(
                self.regions[4],
                f,
                spec.identifier,
                values::FRONTEND_ACTION_FONT,
            )?;
            let width = host.normalize_scroll_width()? as f32;
            let mut bounds = self.regions[2];
            bounds[2] -= width;
            bounds[3] += values::FRONTEND_BOARD_LIST_BOTTOM;
            let id = self.owner.frontend_control(0, WidgetKind::FrontendRow(0))?;
            self.listing = Some(Box::new(RowGroup::new(id, 0, bounds)));
            let list = self.listing.as_mut().unwrap();
            list.initialize(f)?;
            list.set_capacity(f, values::FRONTEND_BOARD_CAPACITY)?;
            let id = self
                .owner
                .frontend_control(0, WidgetKind::FrontendScroll(0))?;
            self.scroll = Some(Box::new(Scroll::new(id, 0, true)));
            let scroll = self.scroll.as_mut().unwrap();
            scroll.initialize(
                integer(self.regions[2][2] - width)?,
                integer(self.regions[2][1])?,
                integer(self.regions[2][3] - self.regions[2][1])?,
                &r.scroll,
            )?;
            list.attach(scroll)?;
            scroll.attach(list.id)?;
            self.owner.finish_layout(b)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Board failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Board layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        boards: &[Board<'_>],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            let before = host.marker_before_rows()?;
            let list = self.listing.as_mut().unwrap();
            if before != -1 {
                list.selected = Some(-1);
            }
            if boards.len() > values::FRONTEND_BOARD_CAPACITY {
                return Err("Board list exceeds source fixed capacity".into());
            }
            list.set_capacity(f, boards.len())?;
            self.names.clear();
            for (row, board) in boards.iter().enumerate() {
                list.append_with_scroll(f, row, board.caption, self.scroll.as_deref_mut())?;
                list.set_marker(row, row as i32);
                self.names.push(board.name.to_vec());
                if board.current {
                    list.selected = Some(row as i32);
                }
            }
            if let Some(selected) = list.selected.filter(|&v| v != -1) {
                let visible = list.text.text.visible;
                let first = if selected as u32 >= visible && visible > 0 {
                    (selected + 1 - visible as i32).max(0)
                } else {
                    0
                };
                list.text.text.first = first as u32;
                list.current = Some(first);
                self.scroll
                    .as_mut()
                    .unwrap()
                    .apply(first, &mut BoardScrollEvent)?;
            }
            self.owner.finish_show();
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(g).map(|_| ())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        value: i32,
        host: &mut impl Host,
        g: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match (code, action) {
                (12, 1) => {
                    let list = self.listing.as_ref().unwrap();
                    if let Some(selected) = list.selected.filter(|&v| v != -1) {
                        let name = self
                            .names
                            .get(
                                usize::try_from(selected)
                                    .map_err(|_| "Board index before name table")?,
                            )
                            .ok_or("Board index beyond name table")?
                            .clone();
                        host.select_board_name(&name)?;
                        if host.overlay_board_font(&name)? {
                            host.currency_format()?;
                            host.rebuild_properties()?;
                            host.read_board_parameters(&name)?;
                            host.select_board_texture()?;
                        }
                        host.input_activity()?;
                    }
                    self.hide(g)?;
                    host.present_options()?;
                }
                (12, 0) => {
                    self.hide(g)?;
                    host.present_options()?;
                }
                (29, 0) => {
                    let list = self.listing.as_ref().unwrap();
                    let _marker = list.marker(value);
                }
                _ => (),
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
impl Secondary {
    pub fn board_selector(&self) -> Option<&BoardSelector> {
        self.board_selector.as_ref()
    }
    pub fn construct_board_selector(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.admit(19)?;
        let result = (|| {
            self.board_selector = Some(BoardSelector::begin(&mut self.builder)?);
            let p = self.board_selector.as_mut().unwrap();
            p.layout(&mut self.builder, f, r, host)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_board_selector(
        &mut self,
        f: &mut Fonts,
        boards: &[Board<'_>],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .board_selector
            .as_mut()
            .ok_or("Board selector absent")?
            .show(f, boards, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_board_selector(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.board_selector
            .as_mut()
            .ok_or("Board selector absent")?
            .hide(&mut self.group)
    }
    pub fn reset_board_selector(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.board_selector
            .as_mut()
            .ok_or("Board selector absent")?
            .reset()
    }
    pub fn board_selector_event(
        &mut self,
        code: u32,
        action: u32,
        value: i32,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .board_selector
            .as_mut()
            .ok_or("Board selector absent")?
            .event(code, action, value, host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    use crate::intro::camera_live::visual_construction::ImageRef;
    #[derive(Default)]
    struct Effects {
        calls: Vec<&'static str>,
        overlay: bool,
        fail_width: bool,
        fail_parameters: bool,
    }
    impl Host for Effects {
        fn normalize_scroll_width(&mut self) -> Result<i32, String> {
            self.calls.push("width");
            if self.fail_width {
                Err("authored image query failure".into())
            } else {
                Ok(7)
            }
        }
        fn marker_before_rows(&mut self) -> Result<i32, String> {
            self.calls.push("marker");
            Ok(-1)
        }
        fn select_board_name(&mut self, name: &[u8]) -> Result<(), String> {
            assert_eq!(name, b"Jade");
            self.calls.push("select");
            Ok(())
        }
        fn overlay_board_font(&mut self, name: &[u8]) -> Result<bool, String> {
            assert_eq!(name, b"Jade");
            self.calls.push("font");
            Ok(self.overlay)
        }
        fn currency_format(&mut self) -> Result<(), String> {
            self.calls.push("currency");
            Ok(())
        }
        fn rebuild_properties(&mut self) -> Result<(), String> {
            self.calls.push("properties");
            Ok(())
        }
        fn read_board_parameters(&mut self, name: &[u8]) -> Result<(), String> {
            assert_eq!(name, b"Jade");
            self.calls.push("parameters");
            if self.fail_parameters {
                Err("authored parameter failure".into())
            } else {
                Ok(())
            }
        }
        fn select_board_texture(&mut self) -> Result<(), String> {
            self.calls.push("texture");
            Ok(())
        }
        fn input_activity(&mut self) -> Result<(), String> {
            self.calls.push("activity");
            Ok(())
        }
        fn present_options(&mut self) -> Result<(), String> {
            self.calls.push("options");
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            regions: ["main", "main", "BOARD ROWS", "main", "main"],
            scroll: ScrollResources {
                metric: [7, 9],
                arrow_metric: [8, 10],
                previous: [ImageRef::Null; 4],
                next: [ImageRef::Invalid; 4],
            },
        }
    }
    fn boards() -> [Board<'static>; 2] {
        [
            Board {
                name: b"Opal",
                caption: b"Aster",
                current: false,
            },
            Board {
                name: b"Jade",
                caption: b"Cedar",
                current: true,
            },
        ]
    }
    fn setup() -> (Builder, BoardSelector, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(19, &["BOARD ROWS"]);
        let mut p = BoardSelector::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, &resources(), &mut h).unwrap();
        let mut g = fixture::group(19);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn board_retains_two_initialized_embedded_labels_and_distinct_key_zero_subtypes() {
        let (mut b, mut p, mut f, mut g, mut h) = setup();
        assert_eq!(
            p.owner.events,
            [
                ConstructionEvent::Bound,
                ConstructionEvent::Child(1),
                ConstructionEvent::Child(0),
                ConstructionEvent::Child(0),
                ConstructionEvent::LayoutReturned,
                ConstructionEvent::Registered
            ]
        );
        assert_eq!(g.links.head, Some(PanelId::Frontend(19)));
        assert_eq!(p.texts.len(), 10);
        assert!(p.texts[..2].iter().all(|t| t.text.group.count > 0));
        assert!(p.texts[2..].iter().all(|t| t.text.group.count == 0));
        let list = p.listing.as_ref().unwrap();
        let scroll = p.scroll.as_ref().unwrap();
        assert_ne!(list.id, scroll.id);
        assert_eq!(list.source_key, scroll.source_key);
        assert_eq!(list.indicator, Some(scroll.id));
        let label = &p.texts[0] as *const RetainedText;
        let bytes = p.texts[0].text.group.bytes.clone();
        p.show(&mut f, &boards(), &mut h).unwrap();
        assert_eq!(p.listing.as_ref().unwrap().selected, Some(1));
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(label, &p.texts[0] as *const RetainedText);
        assert_eq!(bytes, p.texts[0].text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
    }
    #[test]
    fn board_selection_runs_font_replacement_effects_before_hiding() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        h.overlay = true;
        p.show(&mut f, &boards(), &mut h).unwrap();
        h.calls.clear();
        p.event(12, 1, 0, &mut h, &mut g).unwrap();
        assert_eq!(
            h.calls,
            [
                "select",
                "font",
                "currency",
                "properties",
                "parameters",
                "texture",
                "activity",
                "options"
            ]
        );
        assert_eq!(p.owner.panel.requested, 0);
        let (_, mut p, mut f, mut g, mut h) = setup();
        p.show(&mut f, &boards(), &mut h).unwrap();
        h.calls.clear();
        p.event(12, 1, 0, &mut h, &mut g).unwrap();
        assert_eq!(h.calls, ["select", "font", "activity", "options"]);
    }
    #[test]
    fn board_layout_and_parameter_failure_retain_prefix_and_close_replay() {
        let mut b = fixture::builder(19, &["BOARD ROWS"]);
        let mut p = BoardSelector::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects {
            fail_width: true,
            ..Default::default()
        };
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        assert!(p.action.is_some());
        assert!(p.listing.is_none());
        assert!(p.register(&mut fixture::group(19)).is_err());
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        let (_, mut p, mut f, mut g, mut h) = setup();
        h.overlay = true;
        h.fail_parameters = true;
        p.show(&mut f, &boards(), &mut h).unwrap();
        h.calls.clear();
        assert!(p.event(12, 1, 0, &mut h, &mut g).is_err());
        assert_eq!(p.owner.panel.requested, 1);
        let calls = h.calls.clone();
        assert!(p.event(12, 1, 0, &mut h, &mut g).is_err());
        assert!(p.reset().is_err());
        assert_eq!(h.calls, calls);
    }
    #[test]
    fn containing_board_constructor_requires_nineteenth_frontier() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(
            s.construct_board_selector(&mut f, &resources(), &mut h)
                .is_err()
        );
        assert!(s.board_selector().is_none());
        s.group = fixture::group(19);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(19))
            .unwrap();
        let mut record = [0; 35];
        record[..10].copy_from_slice(b"BOARD ROWS");
        record[33] = 1;
        model.records35.push(record);
        s.construct_board_selector(&mut f, &resources(), &mut h)
            .unwrap();
        s.show_board_selector(&mut f, &boards(), &mut h).unwrap();
        s.hide_board_selector().unwrap();
        s.reset_board_selector().unwrap();
        assert!(
            s.construct_board_selector(&mut f, &resources(), &mut h)
                .is_err()
        );
        assert!(s.require_complete().is_err());
    }
}
