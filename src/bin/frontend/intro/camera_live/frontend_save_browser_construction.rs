//! Secondary12 save browser. The source owns four actions, thirteen label
//! objects and two selectable lists with their actual paired indicators.
use super::super::{
    frontend_controls::{Scroll, ScrollResources},
    frontend_selectable_list::SelectableList,
};
use super::{frontend_rich_ops as rich, frontend_text::*, typed_panel::*, *};
use crate::intro::camera_live::ui_graph::WidgetKind;
pub struct TextResource<'a> {
    pub region: &'a str,
    pub identifier: u32,
}
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 4],
    pub title: &'a str,
    pub labels: [TextResource<'a>; 5],
    pub values: [TextResource<'a>; 5],
    pub backings: [&'a str; 2],
    pub headings: [&'a str; 2],
    pub information_rows: &'a str,
    pub scroll: ScrollResources,
    pub blank: &'a [u8],
}
pub enum Content {
    Literal(Vec<u8>),
    Identifier(u32),
}
impl Content {
    fn caption(&self) -> rich::Caption<'_> {
        match self {
            Self::Literal(bytes) => rich::Caption::Literal(bytes),
            Self::Identifier(id) => rich::Caption::Identifier(*id),
        }
    }
}
pub struct LevelDetails {
    pub title: Content,
    pub description: Content,
}
pub struct Details {
    pub filename: Vec<u8>,
    pub year: Vec<u8>,
    pub cash: Vec<u8>,
    pub levels: Vec<LevelDetails>,
}
pub struct SaveRow<'a> {
    pub filename: &'a [u8],
    pub date: &'a [u8],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirmation {
    Overwrite,
    Delete,
}
pub trait Host {
    fn normalize_scroll_width(&mut self) -> Result<i32, String>;
    /// The date is the actual formatted buffer or its known preimage; refuse
    /// before visiting a row when the original date buffer is unavailable.
    fn enumerate(
        &mut self,
        visit: &mut dyn FnMut(SaveRow<'_>) -> Result<(), String>,
    ) -> Result<(), String>;
    fn details(&mut self, selected: i32) -> Result<Option<Details>, String>;
    fn present_name_entry(&mut self) -> Result<(), String>;
    /// Configure, show and raise the same retained modal with its real reply
    /// callback and timeout disabled, before returning to this owning screen.
    fn confirmation(&mut self, kind: Confirmation, selected: i32) -> Result<(), String>;
    fn present_resume(&mut self) -> Result<(), String>;
}
pub struct SaveBrowser {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub title: Option<Box<RetainedText>>,
    pub labels: Vec<Box<RetainedText>>,
    pub values: Vec<Box<RetainedText>>,
    pub headings: Vec<Box<RetainedText>>,
    pub title_bounds: [f32; 4],
    pub label_bounds: [[f32; 4]; 6],
    pub value_bounds: [[f32; 4]; 6],
    pub backings: [[f32; 4]; 2],
    pub heading_bounds: [[f32; 4]; 2],
    pub listing: Option<Box<SelectableList>>,
    pub information: Option<Box<SelectableList>>,
    pub list_scroll: Option<Box<Scroll>>,
    pub info_scroll: Option<Box<Scroll>>,
    pub selected: i32,
    started: bool,
    failed: bool,
}
fn configure_list(list: &mut SelectableList, f: &mut Fonts) -> Result<(), String> {
    list.primary.text.style440650(
        values::FRONTEND_SAVE_LIST_STYLES[0],
        values::FRONTEND_SAVE_LIST_OFFSETS[0],
        values::FRONTEND_SAVE_LIST_OFFSETS[1],
    );
    list.secondary.text.style440650(
        values::FRONTEND_SAVE_LIST_STYLES[1],
        values::FRONTEND_SAVE_LIST_OFFSETS[1],
        values::FRONTEND_SAVE_LIST_OFFSETS[1],
    );
    list.primary.text.gap = values::FRONTEND_ROW_GAP;
    list.secondary.text.gap = values::FRONTEND_ROW_GAP;
    list.primary
        .text
        .set_font(f, values::FRONTEND_SAVE_LIST_FONT)?;
    list.secondary
        .text
        .set_font(f, values::FRONTEND_SAVE_LIST_FONT)
}
impl SaveBrowser {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(12),
                values::FRONTEND_SAVE_BROWSER_SPAN,
                None,
            )?,
            actions: Vec::new(),
            title: None,
            labels: Vec::new(),
            values: Vec::new(),
            headings: Vec::new(),
            title_bounds: [0.; 4],
            label_bounds: [[0.; 4]; 6],
            value_bounds: [[0.; 4]; 6],
            backings: [[0.; 4]; 2],
            heading_bounds: [[0.; 4]; 2],
            listing: None,
            information: None,
            list_scroll: None,
            info_scroll: None,
            selected: -1,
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
            return Err("Save browser layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (key, spec) in r.actions.iter().enumerate() {
                let bounds = named(b, self.owner.id, spec.region)?;
                self.owner.child(key as u32);
                self.actions.push(Box::new(Action::new(spec.rgb)));
                self.actions.last_mut().unwrap().initialize(
                    bounds,
                    f,
                    spec.identifier,
                    values::FRONTEND_ACTION_FONT,
                )?;
            }
            self.title_bounds = named(b, self.owner.id, r.title)?;
            self.owner.child(4);
            self.title = Some(Box::new(RetainedText::new(self.title_bounds)));
            label(
                self.title.as_mut().unwrap(),
                f,
                values::FRONTEND_SAVE_BROWSER_TITLE,
                values::FRONTEND_MODE_MENU_FONT,
                values::PANEL_CENTER_STYLE,
            )?;
            let mut key = 5;
            for row in 0..r.labels.len() {
                let spec = &r.labels[row];
                let bounds = named(b, self.owner.id, spec.region)?;
                self.owner.child(key);
                key += 1;
                self.labels.push(Box::new(RetainedText::new(bounds)));
                let text = self.labels.last_mut().unwrap();
                label(
                    text,
                    f,
                    spec.identifier,
                    values::FRONTEND_ACTION_FONT,
                    values::FRONTEND_INPUT_STYLE,
                )?;
                self.label_bounds[row] = named(b, self.owner.id, spec.region)?;
                text.text.colors[..text.text.group.count as usize]
                    .fill(values::FRONTEND_SAVE_LABEL_COLOR);
                let spec = &r.values[row];
                let bounds = named(b, self.owner.id, spec.region)?;
                self.owner.child(key);
                key += 1;
                self.values.push(Box::new(RetainedText::new(bounds)));
                label(
                    self.values.last_mut().unwrap(),
                    f,
                    spec.identifier,
                    values::FRONTEND_ACTION_FONT,
                    values::FRONTEND_INPUT_STYLE,
                )?;
                self.value_bounds[row] = named(b, self.owner.id, spec.region)?;
            }
            for (bounds, name) in self.backings.iter_mut().zip(r.backings) {
                *bounds = named(b, self.owner.id, name)?;
            }
            for row in 0..r.headings.len() {
                self.heading_bounds[row] = named(b, self.owner.id, r.headings[row])?;
                self.owner.child(key);
                key += 1;
                self.headings
                    .push(Box::new(RetainedText::new(self.heading_bounds[row])));
                label(
                    self.headings.last_mut().unwrap(),
                    f,
                    values::FRONTEND_SAVE_HEADING_IDS[row],
                    values::FRONTEND_ACTION_FONT,
                    values::PANEL_CENTER_STYLE,
                )?;
            }
            let width = host.normalize_scroll_width()? as f32;
            let mut bounds = self.backings[0];
            bounds[3] -= values::FRONTEND_SAVE_LIST_BOTTOM;
            bounds[2] -= width;
            let id = self
                .owner
                .frontend_control(key, WidgetKind::FrontendRow(key))?;
            self.listing = Some(Box::new(SelectableList::new(id, key, bounds)));
            key += 1;
            let list = self.listing.as_mut().unwrap();
            list.initialize()?;
            configure_list(list, f)?;
            let id = self
                .owner
                .frontend_control(key, WidgetKind::FrontendScroll(key))?;
            self.list_scroll = Some(Box::new(Scroll::new(id, key, true)));
            key += 1;
            let scroll = self.list_scroll.as_mut().unwrap();
            scroll.initialize(
                integer(bounds[2])?,
                integer(bounds[1])?,
                integer(bounds[3] - bounds[1] + values::FRONTEND_SAVE_LIST_BOTTOM)?,
                &r.scroll,
            )?;
            list.attach(scroll.id)?;
            scroll.attach(list.id)?;
            list.selectable = 1;
            list.hover_enabled = 0;
            let mut bounds = named(b, self.owner.id, r.information_rows)?;
            bounds[2] -= width;
            let id = self
                .owner
                .frontend_control(key, WidgetKind::FrontendRow(key))?;
            self.information = Some(Box::new(SelectableList::new(id, key, bounds)));
            key += 1;
            let info = self.information.as_mut().unwrap();
            info.initialize()?;
            configure_list(info, f)?;
            let id = self
                .owner
                .frontend_control(key, WidgetKind::FrontendScroll(key))?;
            self.info_scroll = Some(Box::new(Scroll::new(id, key, true)));
            let scroll = self.info_scroll.as_mut().unwrap();
            scroll.initialize(
                integer(bounds[2])?,
                integer(bounds[1])?,
                integer(bounds[3] - bounds[1])?,
                &r.scroll,
            )?;
            info.attach(scroll.id)?;
            scroll.attach(info.id)?;
            self.selected = -1;
            self.owner.finish_layout(b)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Save browser failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Save browser layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    fn refresh_details(
        &mut self,
        f: &mut Fonts,
        selected: i32,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.information
            .as_mut()
            .unwrap()
            .clear_with_scroll(self.info_scroll.as_deref_mut())?;
        for value in &mut self.values {
            literal(value, f, b"")?;
        }
        if selected == -1 {
            return Ok(());
        }
        let Some(details) = host.details(selected)? else {
            return Ok(());
        };
        for level in &details.levels {
            let info = self.information.as_mut().unwrap();
            info.clear_with_scroll(self.info_scroll.as_deref_mut())?;
            let title = &mut self.values[1];
            title.clear()?;
            match &level.title {
                Content::Literal(bytes) => {
                    title.text.literal441770_unaligned(f, bytes, &mut title.x)?
                }
                Content::Identifier(id) => title.identifier(f, *id)?,
            };
            rich::selectable_row(
                info,
                f,
                level.description.caption(),
                0,
                blank,
                self.info_scroll.as_deref_mut(),
            )?;
        }
        literal(&mut self.values[0], f, &details.filename)?;
        literal(&mut self.values[2], f, &details.year)?;
        literal(&mut self.values[3], f, &details.cash)?;
        Ok(())
    }
    fn rebuild_rows(
        &mut self,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.listing
            .as_mut()
            .unwrap()
            .clear_with_scroll(self.list_scroll.as_deref_mut())?;
        host.enumerate(&mut |row| {
            let list = self.listing.as_mut().unwrap();
            rich::selectable_row(
                list,
                f,
                rich::Caption::Literal(row.filename),
                1,
                blank,
                self.list_scroll.as_deref_mut(),
            )?;
            rich::selectable_column(list, f, rich::Caption::Literal(row.date), blank)?;
            list.associate(
                values::FRONTEND_SAVE_ASSOCIATION_ROW,
                values::FRONTEND_SAVE_ASSOCIATION_VALUE,
            )?;
            Ok(())
        })?;
        self.selected = -1;
        Ok(())
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            self.listing.as_mut().unwrap().clear_selection()?;
            self.refresh_details(f, -1, blank, host)?;
            self.rebuild_rows(f, blank, host)?;
            for slot in values::FRONTEND_SAVE_SELECTION_ACTIONS {
                self.actions[slot].set_disabled(true);
            }
            let list = self.listing.as_mut().unwrap();
            list.selectable = 1;
            list.hover_enabled = 0;
            list.disabled = 0;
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
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
        g: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match (code, action) {
                (28, 17) => {
                    self.selected = value;
                    self.actions[3].set_disabled(false);
                    self.actions[1].set_disabled(false);
                    self.refresh_details(f, value, blank, host)?;
                }
                (12, 0) => {
                    host.present_name_entry()?;
                    self.listing.as_mut().unwrap().disabled = 1;
                }
                (12, 1 | 3) => {
                    if self.selected != -1 {
                        host.confirmation(
                            if action == 1 {
                                Confirmation::Overwrite
                            } else {
                                Confirmation::Delete
                            },
                            self.selected,
                        )?;
                        self.listing.as_mut().unwrap().disabled = 1;
                    }
                }
                (12, 2) => {
                    self.hide(g)?;
                    host.present_resume()?;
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
    pub fn save_browser(&self) -> Option<&SaveBrowser> {
        self.save_browser.as_ref()
    }
    pub fn construct_save_browser(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.admit(12)?;
        let result = (|| {
            self.save_browser = Some(SaveBrowser::begin(&mut self.builder)?);
            let p = self.save_browser.as_mut().unwrap();
            p.layout(&mut self.builder, f, r, host)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_save_browser(
        &mut self,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .show(f, blank, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_save_browser(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .hide(&mut self.group)
    }
    pub fn reset_save_browser(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .reset()
    }
    pub fn save_browser_event(
        &mut self,
        code: u32,
        action: u32,
        value: i32,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .event(code, action, value, f, blank, host, &mut self.group);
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
        calls: Vec<String>,
        fail_width: bool,
        fail_rows: bool,
    }
    impl Host for Effects {
        fn normalize_scroll_width(&mut self) -> Result<i32, String> {
            self.calls.push("width".into());
            if self.fail_width {
                Err("authored image failure".into())
            } else {
                Ok(5)
            }
        }
        fn enumerate(
            &mut self,
            visit: &mut dyn FnMut(SaveRow<'_>) -> Result<(), String>,
        ) -> Result<(), String> {
            self.calls.push("scan".into());
            visit(SaveRow {
                filename: b"Opal",
                date: b"Ax",
            })?;
            if self.fail_rows {
                Err("authored save scan failure".into())
            } else {
                Ok(())
            }
        }
        fn details(&mut self, selected: i32) -> Result<Option<Details>, String> {
            self.calls.push(format!("details {selected}"));
            Ok(Some(Details {
                filename: b"Opal".to_vec(),
                year: b"87".to_vec(),
                cash: b"53".to_vec(),
                levels: vec![LevelDetails {
                    title: Content::Literal(b"Cedar".to_vec()),
                    description: Content::Literal(b"Jade".to_vec()),
                }],
            }))
        }
        fn present_name_entry(&mut self) -> Result<(), String> {
            self.calls.push("name entry".into());
            Ok(())
        }
        fn confirmation(&mut self, kind: Confirmation, selected: i32) -> Result<(), String> {
            self.calls.push(format!("confirm {kind:?} {selected}"));
            Ok(())
        }
        fn present_resume(&mut self) -> Result<(), String> {
            self.calls.push("resume".into());
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: std::array::from_fn(|_| ActionResource {
                region: "FRAME",
                identifier: 7,
                rgb: [19, 43, 71],
            }),
            title: "FRAME",
            labels: std::array::from_fn(|_| TextResource {
                region: "FRAME",
                identifier: 8,
            }),
            values: std::array::from_fn(|_| TextResource {
                region: "FRAME",
                identifier: 9,
            }),
            backings: ["FRAME"; 2],
            headings: ["FRAME"; 2],
            information_rows: "FRAME",
            scroll: ScrollResources {
                metric: [5, 7],
                arrow_metric: [6, 8],
                previous: [ImageRef::Null; 4],
                next: [ImageRef::Invalid; 4],
            },
            blank: b".",
        }
    }
    fn setup() -> (Builder, SaveBrowser, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(12, &["FRAME"]);
        let mut p = SaveBrowser::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, &resources(), &mut h).unwrap();
        let mut g = fixture::group(12);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn save_browser_constructs_twenty_one_children_in_interleaved_order() {
        let (mut b, mut p, mut f, mut g, mut h) = setup();
        assert_eq!(
            p.owner.events,
            std::iter::once(ConstructionEvent::Bound)
                .chain((0..21).map(ConstructionEvent::Child))
                .chain([
                    ConstructionEvent::LayoutReturned,
                    ConstructionEvent::Registered
                ])
                .collect::<Vec<_>>()
        );
        assert_eq!(g.links.head, Some(PanelId::Frontend(12)));
        assert_eq!(p.labels.len(), 5);
        assert_eq!(p.values.len(), 5);
        assert_eq!(p.headings.len(), 2);
        assert_eq!(
            p.listing.as_ref().unwrap().indicator,
            Some(p.list_scroll.as_ref().unwrap().id)
        );
        assert_eq!(
            p.information.as_ref().unwrap().indicator,
            Some(p.info_scroll.as_ref().unwrap().id)
        );
        let text = &*p.values[1] as *const RetainedText;
        let title = p.title.as_ref().unwrap().text.group.bytes.clone();
        p.show(&mut f, b".", &mut h).unwrap();
        assert_eq!(p.selected, -1);
        assert!(p.listing.as_ref().unwrap().primary.text.group.count > 0);
        assert!(p.actions[1].disabled());
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(text, &*p.values[1] as *const RetainedText);
        assert_eq!(title, p.title.as_ref().unwrap().text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
    }
    #[test]
    fn selection_populates_same_values_and_confirmation_blocks_the_retained_list() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        p.show(&mut f, b".", &mut h).unwrap();
        p.event(28, 17, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(p.selected, 0);
        assert!(p.values[0].text.group.count > 0);
        assert!(p.information.as_ref().unwrap().primary.text.group.count > 0);
        assert!(!p.actions[3].disabled());
        p.event(12, 1, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(p.listing.as_ref().unwrap().disabled, 1);
        assert!(h.calls.contains(&"confirm Overwrite 0".to_string()));
        p.event(12, 2, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(p.owner.panel.requested, 0);
        assert_eq!(h.calls.last(), Some(&"resume".to_string()));
    }
    #[test]
    fn save_browser_failure_retains_constructed_rows_and_forbids_replay() {
        let mut b = fixture::builder(12, &["FRAME"]);
        let mut p = SaveBrowser::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects {
            fail_width: true,
            ..Default::default()
        };
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        assert_eq!(p.values.len(), 5);
        assert!(p.listing.is_none());
        assert!(p.register(&mut fixture::group(12)).is_err());
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        let (_, mut p, mut f, _, mut h) = setup();
        h.fail_rows = true;
        assert!(p.show(&mut f, b".", &mut h).is_err());
        assert!(p.listing.as_ref().unwrap().primary.text.group.count > 0);
        let calls = h.calls.clone();
        assert!(p.reset().is_err());
        assert!(p.show(&mut f, b".", &mut h).is_err());
        assert_eq!(h.calls, calls);
    }
    #[test]
    fn containing_save_browser_refuses_skips_then_retains_actual_slot_twelve() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(
            s.construct_save_browser(&mut f, &resources(), &mut h)
                .is_err()
        );
        assert!(s.save_browser().is_none());
        s.group = fixture::group(12);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(12))
            .unwrap();
        let mut record = [0; 35];
        record[..5].copy_from_slice(b"FRAME");
        record[33] = 1;
        model.records35.push(record);
        s.construct_save_browser(&mut f, &resources(), &mut h)
            .unwrap();
        s.show_save_browser(&mut f, b".", &mut h).unwrap();
        s.hide_save_browser().unwrap();
        s.reset_save_browser().unwrap();
        assert!(
            s.construct_save_browser(&mut f, &resources(), &mut h)
                .is_err()
        );
        assert!(s.require_complete().is_err());
    }
}
