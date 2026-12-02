//! Secondary22 custom scenarios: two distinct list types, paired indicators,
//! and three linked image triggers retained by this owning panel.
use super::super::{
    frontend_controls::{OrdinaryList, Scroll, ScrollResources},
    frontend_selectable_list::SelectableList,
    frontend_toggle::{Events, Toggle},
};
use super::{
    frontend_rich_ops as rich,
    frontend_scenario_content::Host,
    frontend_text::*,
    frontend_tutorial_construction::{configure_ordinary, configure_selectable},
    typed_panel::*,
    *,
};
use crate::intro::camera_live::ui_graph::WidgetKind;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 2],
    /// Title, list/details/extra/difficulty backings, list/details headings,
    /// difficulty/info labels, detail rows, then the three cup regions.
    pub regions: [&'a str; 13],
    pub toggle_regions: [&'a str; 3],
    pub toggle_labels: [&'a str; 3],
    pub caption_color: u32,
    pub scroll: ScrollResources,
}
pub trait CustomHost: Host {
    fn normalize_scroll_width(&mut self) -> Result<i32, String>;
    fn normalize_scroll_height(&mut self) -> Result<i32, String>;
    fn click_sound(&mut self) -> Result<(), String>;
}
pub struct Custom {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub bounds: [[f32; 4]; 13],
    pub details: Option<Box<OrdinaryList>>,
    pub details_scroll: Option<Box<Scroll>>,
    pub list: Option<Box<SelectableList>>,
    pub list_scroll: Option<Box<Scroll>>,
    pub radios: Vec<Box<Toggle>>,
    pub radio_labels: Vec<Box<RetainedText>>,
    pub radio_ordinals: [u32; 3],
    pub list_ordinal: u32,
    pub active: u8,
    started: bool,
    failed: bool,
}
struct RadioEvents<'a, H> {
    left: &'a mut [Box<Toggle>],
    right: &'a mut [Box<Toggle>],
    host: &'a mut H,
    ordinals: [u32; 3],
}
impl<H: CustomHost> Events for RadioEvents<'_, H> {
    fn click_sound(&mut self) -> Result<(), String> {
        self.host.click_sound()
    }
    fn clear_peer(&mut self, id: WidgetId) -> Result<(), String> {
        let peer = self
            .left
            .iter_mut()
            .chain(self.right.iter_mut())
            .find(|p| p.id == id)
            .ok_or("Custom trigger peer is not the retained owner")?;
        peer.active = 0;
        Ok(())
    }
    fn message(&mut self, code: u32, key: u32, _: u32) -> Result<(), String> {
        // The specialized handler only consumes changed36; hover34/35 return.
        if code == values::FRONTEND_TRIGGER_CHANGED {
            if let Some(index) = self.ordinals.iter().position(|&v| v == key) {
                self.host.apply(index as u32)?;
            }
        }
        Ok(())
    }
}
impl Custom {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(22), values::FRONTEND_CUSTOM_SPAN, None)?,
            actions: Vec::new(),
            labels: Vec::new(),
            bounds: [[0.; 4]; 13],
            details: None,
            details_scroll: None,
            list: None,
            list_scroll: None,
            radios: Vec::new(),
            radio_labels: Vec::new(),
            radio_ordinals: [0; 3],
            list_ordinal: 0,
            active: 0,
            started: false,
            failed: false,
        })
    }
    fn caption(
        &mut self,
        f: &mut Fonts,
        key: u32,
        region: usize,
        id: u32,
        font: u32,
    ) -> Result<(), String> {
        self.owner.child(key);
        self.labels
            .push(Box::new(RetainedText::new(self.bounds[region])));
        label(
            self.labels.last_mut().unwrap(),
            f,
            id,
            font,
            values::PANEL_CENTER_STYLE,
        )
    }
    pub fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl CustomHost,
    ) -> Result<(), String> {
        if self.started {
            return Err("Custom scenario layout cannot replay".into());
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
            self.bounds[0] = named(b, self.owner.id, r.regions[0])?;
            self.caption(
                f,
                2,
                0,
                values::FRONTEND_CUSTOM_TITLE,
                values::FRONTEND_TUTORIAL_LABEL_FONTS[0],
            )?;
            for index in 1..5 {
                self.bounds[index] = named(b, self.owner.id, r.regions[index])?;
            }
            for (index, &identifier) in values::FRONTEND_CUSTOM_CAPTIONS.iter().enumerate() {
                let region = index + 5;
                self.bounds[region] = named(b, self.owner.id, r.regions[region])?;
                self.caption(
                    f,
                    region as u32 - 2,
                    region,
                    identifier,
                    values::FRONTEND_ACTION_FONT,
                )?;
                if index >= 2 {
                    let text = self.labels.last_mut().unwrap();
                    text.text.background_color = r.caption_color;
                    text.text.background = 1;
                    text.text.colors[..text.text.group.count as usize]
                        .fill(values::FRONTEND_SAVE_LABEL_COLOR);
                }
            }
            let mut area = named(b, self.owner.id, r.regions[9])?;
            self.bounds[9] = area;
            let width = host.normalize_scroll_width()?;
            area[2] -= width as f32;
            let id = self.owner.frontend_control(7, WidgetKind::FrontendRow(7))?;
            self.details = Some(Box::new(OrdinaryList::new(id, 7, area)));
            let details = self.details.as_mut().unwrap();
            details.initialize(f)?;
            configure_ordinary(details, f)?;
            let id = self
                .owner
                .frontend_control(8, WidgetKind::FrontendScroll(8))?;
            self.details_scroll = Some(Box::new(Scroll::new(id, 8, true)));
            let scroll = self.details_scroll.as_mut().unwrap();
            scroll.initialize(
                integer(area[2])?,
                integer(area[1])?,
                integer(area[3] - area[1])?,
                &r.scroll,
            )?;
            details.indicator = Some(scroll.id);
            scroll.attach(details.id)?;
            area = named(b, self.owner.id, r.regions[1])?;
            area[2] -= width as f32;
            let id = self.owner.frontend_control(9, WidgetKind::FrontendRow(9))?;
            self.list = Some(Box::new(SelectableList::new(id, 9, area)));
            self.list_ordinal = 9;
            let list = self.list.as_mut().unwrap();
            list.initialize()?;
            configure_selectable(list, f)?;
            let id = self
                .owner
                .frontend_control(10, WidgetKind::FrontendScroll(10))?;
            self.list_scroll = Some(Box::new(Scroll::new(id, 10, true)));
            let scroll = self.list_scroll.as_mut().unwrap();
            scroll.initialize(
                integer(area[2])?,
                integer(area[1] + values::FRONTEND_PROFILE_SCROLL_Y)?,
                integer(area[3] - area[1])?,
                &r.scroll,
            )?;
            list.attach(scroll.id)?;
            scroll.attach(list.id)?;
            host.normalize_scroll_height()?;
            list.selectable = 1;
            for index in 10..13 {
                self.bounds[index] = named(b, self.owner.id, r.regions[index])?;
            }
            for (index, &key) in values::FRONTEND_CUSTOM_RADIO_ORDINALS.iter().enumerate() {
                let bounds = named(b, self.owner.id, r.toggle_regions[index])?;
                let id = self
                    .owner
                    .frontend_control(key, WidgetKind::FrontendRadio(key))?;
                self.radios.push(Box::new(Toggle::new(id, key)));
                self.radio_ordinals[index] = key;
                let radio = self.radios.last_mut().unwrap();
                radio.initialize(bounds)?;
                radio.set_images(values::FRONTEND_CUSTOM_RADIO_IMAGES)?;
                let bounds = named(b, self.owner.id, r.toggle_labels[index])?;
                self.owner.child(key + 1);
                self.radio_labels.push(Box::new(RetainedText::new(bounds)));
                label(
                    self.radio_labels.last_mut().unwrap(),
                    f,
                    values::FRONTEND_CUSTOM_RADIO_LABELS[index],
                    values::FRONTEND_ACTION_FONT,
                    values::FRONTEND_CUSTOM_RADIO_LABEL_STYLE,
                )?;
            }
            for (index, peers) in values::FRONTEND_CUSTOM_PEERS.into_iter().enumerate() {
                self.radios[index].peers = peers.map(|p| Some(self.radios[p].id));
            }
            self.owner.finish_layout(b)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Custom scenarios failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Custom scenario layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    fn group(path: &[u8]) -> Result<&[u8], String> {
        let path = &path[..path.iter().position(|&v| v == 0).unwrap_or(path.len())];
        if path.len() >= values::FRONTEND_CUSTOM_PATH_LIMIT {
            return Err("Custom path leaves finite source buffer domain".into());
        }
        let start = path
            .iter()
            .position(|&v| v == b'\\')
            .map(|v| v + 1)
            .unwrap_or(path.len());
        let tail = &path[start..];
        let end = tail.iter().position(|&v| v == b'\\').unwrap_or(tail.len());
        if end >= values::FRONTEND_CUSTOM_GROUP_LIMIT {
            return Err("Custom group has no proved terminator within the source buffer".into());
        }
        Ok(&tail[..end])
    }
    fn rebuild(&mut self, f: &mut Fonts, blank: &[u8], host: &mut impl Host) -> Result<(), String> {
        let list = self.list.as_mut().unwrap();
        list.clear_with_scroll(self.list_scroll.as_deref_mut())?;
        let mut row = 0;
        let mut previous = Vec::new();
        let mut have_group = false;
        host.levels(&mut |level| {
            if !level.tutorial && level.kind == values::FRONTEND_CUSTOM_LEVEL_KIND {
                let group = Self::group(&level.path)?;
                if previous != group {
                    if have_group {
                        rich::selectable_blank(list, f, blank)?;
                        row += 1;
                    }
                    rich::selectable_header(
                        list,
                        f,
                        rich::Caption::Literal(group),
                        blank,
                        self.list_scroll.as_deref_mut(),
                    )?;
                    list.associate(row, -1)?;
                    previous = group.to_vec();
                    have_group = true;
                    row += 1;
                }
                rich::selectable_row(
                    list,
                    f,
                    level.title.caption(),
                    1,
                    blank,
                    self.list_scroll.as_deref_mut(),
                )?;
                list.associate(row, level.identifier)?;
                row += 1;
            }
            Ok(true)
        })
    }
    fn select_parts(
        title: &mut RetainedText,
        details: &mut OrdinaryList,
        scroll: &mut Scroll,
        action: &mut Action,
        id: i32,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        host.select_level(id, 0)?;
        let level = host
            .selected_level()?
            .ok_or("Custom selection has no actual controller record")?;
        title.clear()?;
        level.title.append(title, f)?;
        details.clear_with_scroll(f, Some(scroll))?;
        rich::ordinary_pair(details, f, level.description.caption(), blank, Some(scroll))?;
        action.set_disabled(false);
        Ok(())
    }
    pub fn select_row(
        &mut self,
        row: usize,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = rich::select(self.list.as_mut().unwrap(), row, &mut |list, _, row| {
            Self::select_parts(
                &mut self.labels[2],
                self.details.as_mut().unwrap(),
                self.details_scroll.as_mut().unwrap(),
                &mut self.actions[0],
                list.row_value(row as i32)?,
                f,
                blank,
                host,
            )
        })
        .map(|_| ());
        self.failed = result.is_err();
        result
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
            let list = self.list.as_mut().unwrap();
            list.clear_with_scroll(self.list_scroll.as_deref_mut())?;
            list.clear_selection()?;
            self.active = 1;
            self.rebuild(f, blank, host)?;
            self.details
                .as_mut()
                .unwrap()
                .clear_with_scroll(f, self.details_scroll.as_deref_mut())?;
            self.actions[0].set_disabled(true);
            self.labels[2].clear()?;
            self.labels[2].identifier(f, values::FRONTEND_SCENARIO_EMPTY_DETAILS)?;
            host.apply(0)?;
            for (radio, &active) in self
                .radios
                .iter_mut()
                .zip(&values::FRONTEND_CUSTOM_INITIAL_RADIOS)
            {
                radio.active = active;
            }
            let (mut pending, mut target) = (0, None);
            host.levels(&mut |level| {
                if target.is_none()
                    && !level.tutorial
                    && level.kind == values::FRONTEND_CUSTOM_LEVEL_KIND
                {
                    if level.completed == [0; 3] {
                        target = Some(pending);
                    } else {
                        pending += 1;
                    }
                }
                Ok(target.is_none())
            })?;
            if let Some(row) = target {
                self.select_row(row, f, blank, host)?;
            }
            self.owner.finish_show();
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_hide()? {
            self.active = 0;
            self.owner.finish_hide(g);
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn radio_event(
        &mut self,
        index: usize,
        phase: u32,
        detail: u32,
        host: &mut impl CustomHost,
    ) -> Result<(), String> {
        self.ready()?;
        if index >= self.radios.len() {
            return Err("Custom trigger index outside retained owners".into());
        }
        let (left, tail) = self.radios.split_at_mut(index);
        let (current, right) = tail.split_first_mut().unwrap();
        let result = current.event(
            &mut RadioEvents {
                left,
                right,
                host,
                ordinals: self.radio_ordinals,
            },
            phase,
            detail,
        );
        self.failed = result.is_err();
        result
    }
    pub fn event(
        &mut self,
        code: u32,
        key: u32,
        value: i32,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
        g: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match code {
                11 => self.rebuild(f, blank, host)?,
                28 if key == self.list_ordinal => {
                    let id = self.list.as_ref().unwrap().row_value(value)?;
                    Self::select_parts(
                        &mut self.labels[2],
                        self.details.as_mut().unwrap(),
                        self.details_scroll.as_mut().unwrap(),
                        &mut self.actions[0],
                        id,
                        f,
                        blank,
                        host,
                    )?;
                }
                36 => {
                    if let Some(index) = self.radio_ordinals.iter().position(|&v| v == key) {
                        host.apply(index as u32)?;
                    }
                }
                12 if key == 1 => {
                    self.hide(g)?;
                    host.present(PanelId::Frontend(21))?;
                }
                12 if key == 0 => {
                    if host.selected_level()?.is_some() {
                        self.hide(g)?;
                        host.present(PanelId::Frontend(10))?;
                    }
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
    pub fn construct_custom(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl CustomHost,
    ) -> Result<(), String> {
        self.admit(22)?;
        self.custom = Some(Custom::begin(&mut self.builder)?);
        let result = (|| {
            let p = self.custom.as_mut().unwrap();
            p.layout(&mut self.builder, f, r, host)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn custom(&self) -> Option<&Custom> {
        self.custom.as_ref()
    }
    pub fn show_custom(
        &mut self,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .custom
            .as_mut()
            .ok_or("Custom scenarios absent")?
            .show(f, blank, host);
        self.failed = result.is_err();
        result
    }
    pub fn hide_custom(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.custom
            .as_mut()
            .ok_or("Custom scenarios absent")?
            .hide(&mut self.group)
    }
    pub fn reset_custom(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.custom
            .as_mut()
            .ok_or("Custom scenarios absent")?
            .reset()
    }
    pub fn custom_event(
        &mut self,
        code: u32,
        key: u32,
        value: i32,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .custom
            .as_mut()
            .ok_or("Custom scenarios absent")?
            .event(code, key, value, f, blank, host, &mut self.group);
        self.failed = result.is_err();
        result
    }
    pub fn custom_radio_event(
        &mut self,
        index: usize,
        phase: u32,
        detail: u32,
        host: &mut impl CustomHost,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .custom
            .as_mut()
            .ok_or("Custom scenarios absent")?
            .radio_event(index, phase, detail, host);
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::super::frontend_scenario_content::{Content, Level};
    use super::*;
    use crate::intro::camera_live::visual_construction::ImageRef;
    #[derive(Default)]
    struct Effects {
        calls: Vec<String>,
        selected: Option<i32>,
        fail_height: bool,
        fail_apply: bool,
        completed_first: bool,
    }
    fn level(id: i32, path: &[u8], completed: bool) -> Level {
        Level {
            identifier: id,
            tutorial: false,
            kind: values::FRONTEND_CUSTOM_LEVEL_KIND,
            path: path.to_vec(),
            completed: [u8::from(completed); 3],
            title: Content::Literal(b"Q".to_vec()),
            description: Content::Literal(b"Z".to_vec()),
        }
    }
    impl Host for Effects {
        fn levels(
            &mut self,
            visit: &mut dyn FnMut(&Level) -> Result<bool, String>,
        ) -> Result<(), String> {
            self.calls.push("levels".into());
            if visit(&level(87, b"a\\G\\q", self.completed_first))? {
                visit(&level(93, b"a\\H\\q", false))?;
            }
            Ok(())
        }
        fn select_level(&mut self, id: i32, mode: u32) -> Result<(), String> {
            self.calls.push(format!("select {id} {mode}"));
            self.selected = Some(id);
            Ok(())
        }
        fn selected_level(&mut self) -> Result<Option<Level>, String> {
            self.calls.push("selected".into());
            Ok(self.selected.map(|id| level(id, b"a\\G\\q", false)))
        }
        fn apply(&mut self, value: u32) -> Result<(), String> {
            self.calls.push(format!("apply {value}"));
            if self.fail_apply {
                Err("authored difficulty refusal".into())
            } else {
                Ok(())
            }
        }
        fn present(&mut self, panel: PanelId) -> Result<(), String> {
            self.calls.push(format!("present {panel:?}"));
            Ok(())
        }
    }
    impl CustomHost for Effects {
        fn normalize_scroll_width(&mut self) -> Result<i32, String> {
            self.calls.push("width".into());
            Ok(5)
        }
        fn normalize_scroll_height(&mut self) -> Result<i32, String> {
            self.calls.push("height".into());
            if self.fail_height {
                Err("authored height refusal".into())
            } else {
                Ok(7)
            }
        }
        fn click_sound(&mut self) -> Result<(), String> {
            self.calls.push("click".into());
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: std::array::from_fn(|_| ActionResource {
                region: "FRAME",
                identifier: 7,
                rgb: [23, 41, 89],
            }),
            regions: ["FRAME"; 13],
            toggle_regions: ["FRAME"; 3],
            toggle_labels: ["FRAME"; 3],
            caption_color: 0x513729,
            scroll: ScrollResources {
                metric: [5, 7],
                arrow_metric: [6, 8],
                previous: [ImageRef::Null; 4],
                next: [ImageRef::Invalid; 4],
            },
        }
    }
    fn setup() -> (Builder, Custom, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(22, &["FRAME"]);
        let mut p = Custom::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, &resources(), &mut h).unwrap();
        let mut g = fixture::group(22);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn custom_constructs_seventeen_children_with_two_lists_and_linked_radios() {
        let (mut b, mut p, mut f, mut g, mut h) = setup();
        assert_eq!(
            p.owner.events,
            std::iter::once(ConstructionEvent::Bound)
                .chain((0..17).map(ConstructionEvent::Child))
                .chain([
                    ConstructionEvent::LayoutReturned,
                    ConstructionEvent::Registered
                ])
                .collect::<Vec<_>>()
        );
        assert_eq!(g.links.head, Some(PanelId::Frontend(22)));
        assert_eq!(p.labels.len(), 5);
        assert_eq!(p.radio_labels.len(), 3);
        for (index, radio) in p.radios.iter().enumerate() {
            assert_eq!(radio.peers.iter().flatten().count(), 2);
            assert!(
                radio
                    .peers
                    .iter()
                    .flatten()
                    .all(|&id| id != p.radios[index].id)
            );
            assert!(radio.images.is_some());
        }
        assert_eq!(
            p.list.as_ref().unwrap().indicator,
            Some(p.list_scroll.as_ref().unwrap().id)
        );
        assert_eq!(
            p.details.as_ref().unwrap().indicator,
            Some(p.details_scroll.as_ref().unwrap().id)
        );
        let label = &*p.labels[0] as *const _;
        let bytes = p.labels[0].text.group.bytes.clone();
        p.show(&mut f, b".", &mut h).unwrap();
        assert_eq!(p.active, 1);
        assert!(p.actions[0].disabled());
        assert_eq!(h.selected, None);
        assert_eq!(
            p.radios.iter().map(|r| r.active).collect::<Vec<_>>(),
            vec![1, 0, 0]
        );
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(p.active, 0);
        assert_eq!(label, &*p.labels[0] as *const _);
        assert_eq!(bytes, p.labels[0].text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
    }
    #[test]
    fn grouped_rows_preserve_source_pending_index_and_synchronous_controller_selection() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        h.completed_first = true;
        p.show(&mut f, b".", &mut h).unwrap();
        assert_eq!(h.selected, Some(87));
        let list = p.list.as_ref().unwrap();
        assert_eq!(list.row_value(0).unwrap(), -1);
        assert_eq!(list.row_value(1).unwrap(), 87);
        assert_eq!(list.enabled[0], 0);
        assert!(list.primary.text.group.count >= 5);
        assert!(!p.actions[0].disabled());
        assert!(
            p.details
                .as_ref()
                .unwrap()
                .product
                .as_ref()
                .unwrap()
                .primary
                .group
                .count
                > 0
        );
        assert!(!p.details.as_ref().unwrap().row_visuals.is_empty());
        p.event(12, 0, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(p.active, 0);
        assert_eq!(h.calls.last(), Some(&"present Frontend(10)".into()));
        p.show(&mut f, b".", &mut h).unwrap();
        p.event(12, 1, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(h.calls.last(), Some(&"present Frontend(21)".into()));
    }
    #[test]
    fn radio_click_clears_actual_peers_before_applying_difficulty_and_failure_stops_replay() {
        let (_, mut p, mut f, _, mut h) = setup();
        p.show(&mut f, b".", &mut h).unwrap();
        p.radio_event(1, 2, 0, &mut h).unwrap();
        p.radio_event(1, 5, 0, &mut h).unwrap();
        assert_eq!(
            p.radios.iter().map(|r| r.active).collect::<Vec<_>>(),
            vec![0, 1, 0]
        );
        assert!(h.calls.ends_with(&["click".into(), "apply 1".into()]));
        h.fail_apply = true;
        p.radio_event(2, 2, 0, &mut h).unwrap();
        assert!(p.radio_event(2, 5, 0, &mut h).is_err());
        assert_eq!(
            p.radios.iter().map(|r| r.active).collect::<Vec<_>>(),
            vec![0, 0, 1]
        );
        let calls = h.calls.clone();
        assert!(p.radio_event(2, 5, 0, &mut h).is_err());
        assert!(p.reset().is_err());
        assert_eq!(h.calls, calls);
    }
    #[test]
    fn custom_failed_height_retains_lists_and_arrows_without_registering_or_replaying() {
        let mut b = fixture::builder(22, &["FRAME"]);
        let mut p = Custom::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects {
            fail_height: true,
            ..Default::default()
        };
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        assert_eq!(p.labels.len(), 5);
        assert!(p.details.is_some());
        assert!(p.list_scroll.as_ref().unwrap().next.is_some());
        assert!(p.radios.is_empty());
        assert!(p.register(&mut fixture::group(22)).is_err());
        let calls = h.calls.clone();
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        assert_eq!(h.calls, calls);
        assert!(Custom::group(b"a\\G\\q").is_ok());
        assert!(Custom::group(&vec![b'x'; 271]).is_err());
    }
    #[test]
    fn containing_custom_refuses_skips_and_keeps_the_same_last_secondary_owner() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(s.construct_custom(&mut f, &resources(), &mut h).is_err());
        assert!(s.custom().is_none());
        s.group = fixture::group(22);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(22))
            .unwrap();
        let mut record = [0; 35];
        record[..5].copy_from_slice(b"FRAME");
        record[33] = 1;
        model.records35.push(record);
        s.construct_custom(&mut f, &resources(), &mut h).unwrap();
        s.show_custom(&mut f, b".", &mut h).unwrap();
        s.custom_radio_event(1, 2, 0, &mut h).unwrap();
        s.custom_radio_event(1, 5, 0, &mut h).unwrap();
        s.hide_custom().unwrap();
        s.reset_custom().unwrap();
        assert!(s.construct_custom(&mut f, &resources(), &mut h).is_err());
        assert!(s.require_complete().is_err());
    }
}
