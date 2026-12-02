//! Secondary18 tutorial selection with distinct ordinary and selectable lists.
use super::super::{frontend_controls::OrdinaryList, frontend_selectable_list::SelectableList};
use super::{
    frontend_rich_ops as rich, frontend_scenario_content::Host, frontend_text::*, typed_panel::*, *,
};
use crate::intro::camera_live::ui_graph::WidgetKind;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 2],
    /// Title, list backing, details backing, list heading, details heading.
    pub regions: [&'a str; 5],
    pub blank: &'a [u8],
}
pub trait TutorialHost: Host {
    /// Preserve the image-scale write and width query, even though the source
    /// does not subtract that width from this particular details rectangle.
    fn normalize_scroll_width(&mut self) -> Result<i32, String>;
}
pub struct Tutorial {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub bounds: [[f32; 4]; 5],
    pub details: Option<Box<OrdinaryList>>,
    pub list: Option<Box<SelectableList>>,
    pub list_ordinal: u32,
    pub visible: u8,
    started: bool,
    failed: bool,
}
impl Tutorial {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(18),
                values::FRONTEND_TUTORIAL_SPAN,
                None,
            )?,
            actions: Vec::new(),
            labels: Vec::new(),
            bounds: [[0.; 4]; 5],
            details: None,
            list: None,
            list_ordinal: 0,
            visible: 0,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl TutorialHost,
    ) -> Result<(), String> {
        if self.started {
            return Err("Tutorial layout cannot replay".into());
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
            self.make_label(
                f,
                2,
                0,
                values::FRONTEND_TUTORIAL_LABEL_IDS[0],
                values::FRONTEND_TUTORIAL_LABEL_FONTS[0],
            )?;
            self.bounds[1] = named(b, self.owner.id, r.regions[1])?;
            self.bounds[2] = named(b, self.owner.id, r.regions[2])?;
            for (key, region, index) in values::FRONTEND_TUTORIAL_LATE_LABELS {
                self.bounds[region] = named(b, self.owner.id, r.regions[region])?;
                self.make_label(
                    f,
                    key,
                    region,
                    values::FRONTEND_TUTORIAL_LABEL_IDS[index],
                    values::FRONTEND_TUTORIAL_LABEL_FONTS[index],
                )?;
            }
            let bounds = named(b, self.owner.id, r.regions[2])?;
            host.normalize_scroll_width()?;
            let id = self.owner.frontend_control(5, WidgetKind::FrontendRow(5))?;
            self.details = Some(Box::new(OrdinaryList::new(id, 5, bounds)));
            let details = self.details.as_mut().unwrap();
            details.initialize(f)?;
            configure_ordinary(details, f)?;
            rich::ordinary_pair(details, f, rich::Caption::Literal(r.blank), r.blank, None)?;
            let bounds = named(b, self.owner.id, r.regions[1])?;
            let id = self.owner.frontend_control(6, WidgetKind::FrontendRow(6))?;
            self.list = Some(Box::new(SelectableList::new(id, 6, bounds)));
            self.list_ordinal = 6;
            let list = self.list.as_mut().unwrap();
            list.initialize()?;
            configure_selectable(list, f)?;
            list.selectable = 1;
            self.owner.finish_layout(b)
        })();
        self.failed = result.is_err();
        result
    }
    fn make_label(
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
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Tutorial failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Tutorial layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    fn rebuild(&mut self, f: &mut Fonts, blank: &[u8], host: &mut impl Host) -> Result<(), String> {
        let list = self.list.as_mut().unwrap();
        list.clear()?;
        let mut row = 0;
        host.levels(&mut |level| {
            if level.tutorial {
                rich::selectable_row(list, f, level.title.caption(), 1, blank, None)?;
                list.associate(row, level.identifier)?;
                row += 1;
            }
            Ok(true)
        })
    }
    fn selection(
        title: &mut RetainedText,
        details: &mut OrdinaryList,
        action: &mut Action,
        identifier: i32,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        host.select_level(identifier, 0)?;
        let level = host
            .selected_level()?
            .ok_or("Tutorial selection has no actual controller record")?;
        title.clear()?;
        details.clear(f)?;
        level.title.append(title, f)?;
        rich::ordinary_pair(details, f, level.description.caption(), blank, None)?;
        host.apply(0)?;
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
            Self::selection(
                &mut self.labels[2],
                self.details.as_mut().unwrap(),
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
            self.visible = 1;
            self.details.as_mut().unwrap().clear(f)?;
            self.rebuild(f, blank, host)?;
            self.list.as_mut().unwrap().clear_selection()?;
            self.actions[0].set_disabled(true);
            self.labels[2].clear()?;
            self.labels[2].identifier(f, values::FRONTEND_SCENARIO_EMPTY_DETAILS)?;
            let mut pending = 0;
            let mut found = false;
            host.levels(&mut |level| {
                if !found && level.tutorial {
                    if level.completed == [0; 3] {
                        found = true;
                    } else {
                        pending += 1;
                    }
                }
                Ok(!found)
            })?;
            self.select_row(pending, f, blank, host)?;
            self.owner.finish_show();
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_hide()? {
            self.visible = 0;
            self.owner.finish_hide(g);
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
                28 if key == self.list_ordinal => {
                    let identifier = self.list.as_ref().unwrap().row_value(value)?;
                    Self::selection(
                        &mut self.labels[2],
                        self.details.as_mut().unwrap(),
                        &mut self.actions[0],
                        identifier,
                        f,
                        blank,
                        host,
                    )?;
                }
                12 if key == 1 => {
                    self.hide(g)?;
                    host.present(PanelId::Frontend(4))?;
                }
                12 if key == 0 => {
                    if host.selected_level()?.is_some() {
                        self.hide(g)?;
                        host.present(PanelId::Frontend(10))?;
                    }
                }
                11 => self.rebuild(f, blank, host)?,
                _ => (),
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
pub(super) fn configure_ordinary(list: &mut OrdinaryList, f: &mut Fonts) -> Result<(), String> {
    let p = list
        .product
        .as_mut()
        .ok_or("Scenario details list absent")?;
    for (text, style) in [&mut p.primary, &mut p.secondary]
        .into_iter()
        .zip(values::FRONTEND_SAVE_LIST_STYLES)
    {
        text.style440650(
            style,
            values::FRONTEND_SCENARIO_INSET,
            values::FRONTEND_SCENARIO_INSET,
        );
        text.gap = values::FRONTEND_ROW_GAP;
        text.set_font(f, values::FRONTEND_SAVE_LIST_FONT)?;
    }
    Ok(())
}
pub(super) fn configure_selectable(list: &mut SelectableList, f: &mut Fonts) -> Result<(), String> {
    for (text, style) in [&mut list.primary.text, &mut list.secondary.text]
        .into_iter()
        .zip(values::FRONTEND_SAVE_LIST_STYLES)
    {
        text.style440650(
            style,
            values::FRONTEND_SCENARIO_INSET,
            values::FRONTEND_SCENARIO_INSET,
        );
        text.gap = values::FRONTEND_ROW_GAP;
        text.set_font(f, values::FRONTEND_SAVE_LIST_FONT)?;
    }
    Ok(())
}
impl Secondary {
    pub fn construct_tutorial(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl TutorialHost,
    ) -> Result<(), String> {
        self.admit(18)?;
        let panel = Tutorial::begin(&mut self.builder)?;
        self.tutorial = Some(panel);
        let result = (|| {
            let p = self.tutorial.as_mut().unwrap();
            p.layout(&mut self.builder, f, r, host)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn tutorial(&self) -> Option<&Tutorial> {
        self.tutorial.as_ref()
    }
    pub fn show_tutorial(
        &mut self,
        f: &mut Fonts,
        blank: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .tutorial
            .as_mut()
            .ok_or("Tutorial absent")?
            .show(f, blank, host);
        self.failed = result.is_err();
        result
    }
    pub fn hide_tutorial(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.tutorial
            .as_mut()
            .ok_or("Tutorial absent")?
            .hide(&mut self.group)
    }
    pub fn reset_tutorial(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.tutorial.as_mut().ok_or("Tutorial absent")?.reset()
    }
    pub fn tutorial_event(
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
        let result = self.tutorial.as_mut().ok_or("Tutorial absent")?.event(
            code,
            key,
            value,
            f,
            blank,
            host,
            &mut self.group,
        );
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::super::frontend_scenario_content::{Content, Level};
    use super::*;
    #[derive(Default)]
    struct Effects {
        calls: Vec<String>,
        selected: Option<i32>,
        fail_width: bool,
        fail_apply: bool,
        complete: bool,
    }
    fn level(identifier: i32, tutorial: bool, complete: bool) -> Level {
        Level {
            identifier,
            tutorial,
            kind: 7,
            path: b"invented".to_vec(),
            completed: [u8::from(complete); 3],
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
            if visit(&level(43, false, false))? {
                visit(&level(87, true, self.complete))?;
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
            Ok(self.selected.map(|id| level(id, true, self.complete)))
        }
        fn apply(&mut self, value: u32) -> Result<(), String> {
            self.calls.push(format!("apply {value}"));
            if self.fail_apply {
                Err("authored apply refusal".into())
            } else {
                Ok(())
            }
        }
        fn present(&mut self, panel: PanelId) -> Result<(), String> {
            self.calls.push(format!("present {panel:?}"));
            Ok(())
        }
    }
    impl TutorialHost for Effects {
        fn normalize_scroll_width(&mut self) -> Result<i32, String> {
            self.calls.push("width".into());
            if self.fail_width {
                Err("authored image refusal".into())
            } else {
                Ok(7)
            }
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: std::array::from_fn(|_| ActionResource {
                region: "FRAME",
                identifier: 7,
                rgb: [23, 41, 89],
            }),
            regions: ["FRAME"; 5],
            blank: b".",
        }
    }
    fn setup() -> (Builder, Tutorial, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(18, &["FRAME"]);
        let mut p = Tutorial::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, &resources(), &mut h).unwrap();
        let mut g = fixture::group(18);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn tutorial_constructs_seven_children_and_retains_both_actual_list_types() {
        let (mut b, mut p, mut f, mut g, mut h) = setup();
        assert_eq!(
            p.owner.events,
            std::iter::once(ConstructionEvent::Bound)
                .chain((0..7).map(ConstructionEvent::Child))
                .chain([
                    ConstructionEvent::LayoutReturned,
                    ConstructionEvent::Registered
                ])
                .collect::<Vec<_>>()
        );
        assert_eq!(g.links.head, Some(PanelId::Frontend(18)));
        assert_eq!(p.labels.len(), 3);
        assert!(!p.details.as_ref().unwrap().row_visuals.is_empty());
        assert_eq!(p.list.as_ref().unwrap().capacity, 0);
        let label = &*p.labels[0] as *const _;
        let bytes = p.labels[0].text.group.bytes.clone();
        p.show(&mut f, b".", &mut h).unwrap();
        assert_eq!(p.visible, 1);
        assert_eq!(h.selected, Some(87));
        assert!(!p.actions[0].disabled());
        assert_eq!(h.calls.iter().filter(|s| s.as_str() == "levels").count(), 2);
        assert!(
            h.calls
                .ends_with(&["select 87 0".into(), "selected".into(), "apply 0".into()])
        );
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(p.visible, 0);
        assert_eq!(label, &*p.labels[0] as *const _);
        assert_eq!(bytes, p.labels[0].text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
    }
    #[test]
    fn tutorial_selection_and_navigation_use_actual_controller_before_hiding() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        p.show(&mut f, b".", &mut h).unwrap();
        p.event(28, 6, 0, &mut f, b".", &mut h, &mut g).unwrap();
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
        p.event(12, 0, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(p.owner.panel.requested, 0);
        assert_eq!(p.visible, 0);
        assert_eq!(h.calls.last(), Some(&"present Frontend(10)".into()));
        p.show(&mut f, b".", &mut h).unwrap();
        p.event(12, 1, 0, &mut f, b".", &mut h, &mut g).unwrap();
        assert_eq!(h.calls.last(), Some(&"present Frontend(4)".into()));
    }
    #[test]
    fn tutorial_preserves_failed_constructor_and_callback_prefixes_without_replay() {
        let mut b = fixture::builder(18, &["FRAME"]);
        let mut p = Tutorial::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects {
            fail_width: true,
            ..Default::default()
        };
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        assert_eq!(p.labels.len(), 3);
        assert!(p.details.is_none());
        assert!(p.register(&mut fixture::group(18)).is_err());
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
        let (_, mut p, mut f, _, mut h) = setup();
        h.fail_apply = true;
        assert!(p.show(&mut f, b".", &mut h).is_err());
        assert_eq!(h.selected, Some(87));
        assert_eq!(p.list.as_ref().unwrap().first_selected().unwrap(), 0);
        assert!(p.actions[0].disabled());
        let calls = h.calls.clone();
        assert!(p.show(&mut f, b".", &mut h).is_err());
        assert!(p.reset().is_err());
        assert_eq!(h.calls, calls);
    }
    #[test]
    fn containing_tutorial_requires_slot_eighteen_and_retains_the_registered_owner() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(s.construct_tutorial(&mut f, &resources(), &mut h).is_err());
        assert!(s.tutorial().is_none());
        s.group = fixture::group(18);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(18))
            .unwrap();
        let mut record = [0; 35];
        record[..5].copy_from_slice(b"FRAME");
        record[33] = 1;
        model.records35.push(record);
        s.construct_tutorial(&mut f, &resources(), &mut h).unwrap();
        s.show_tutorial(&mut f, b".", &mut h).unwrap();
        s.hide_tutorial().unwrap();
        s.reset_tutorial().unwrap();
        assert!(s.construct_tutorial(&mut f, &resources(), &mut h).is_err());
        assert!(s.require_complete().is_err());
    }
}
