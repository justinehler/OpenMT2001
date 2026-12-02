//! Profile selector at Secondary16. Directory enumeration feeds the retained
//! row owner synchronously, so a failed scan keeps every earlier accepted row.
use super::super::frontend_controls::{RowGroup, Scroll, ScrollEvents, ScrollResources};
use super::{frontend_text::*, typed_panel::*, *};
use crate::intro::camera_live::ui_graph::WidgetKind;

pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 4],
    pub listing: &'a str,
    pub heading: &'a str,
    pub scroll: ScrollResources,
}
pub trait Host {
    fn normalize_scroll_width(&mut self) -> Result<i32, String>;
    fn start_music(&mut self) -> Result<(), String>;
    /// Supply the actual marker immediately before the fixed marker array.
    /// Source select(-1) reads it; callers without that containing storage fail.
    fn marker_before_rows(&mut self) -> Result<i32, String>;
    fn scan_profiles(
        &mut self,
        accept: &mut dyn FnMut(&[u8], bool) -> Result<(), String>,
    ) -> Result<(), String>;
    fn begin_registration(&mut self) -> Result<(), String>;
    fn delete_prompt(&mut self, name: &[u8]) -> Result<(), String>;
    fn activate_profile(&mut self, name: &[u8]) -> Result<(), String>;
    fn present(&mut self, id: PanelId) -> Result<(), String>;
}
pub struct Profiles {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub heading: Option<Box<RetainedText>>,
    pub listing: Option<Box<RowGroup>>,
    pub scroll: Option<Box<Scroll>>,
    pub list_bounds: [f32; 4],
    pub heading_bounds: [f32; 4],
    pub names: Vec<Vec<u8>>,
    started: bool,
    failed: bool,
}
// ProfilePanel::receive_event handles12/29. Indicator event25 returns directly.
struct ProfileScrollEvent;
impl ScrollEvents for ProfileScrollEvent {
    fn changed(&mut self, _: u32, _: i32) -> Result<(), String> {
        Ok(())
    }
}
impl Profiles {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(16),
                values::FRONTEND_PROFILES_SPAN,
                None,
            )?,
            actions: Vec::new(),
            heading: None,
            listing: None,
            scroll: None,
            list_bounds: [0.; 4],
            heading_bounds: [0.; 4],
            names: vec![Vec::new(); values::FRONTEND_PROFILE_CAPACITY],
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
            return Err("Profiles layout cannot replay".into());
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
            self.actions[values::FRONTEND_PROFILE_LAST_ACTION].set_disabled(true);
            self.list_bounds = named(b, self.owner.id, r.listing)?;
            self.heading_bounds = named(b, self.owner.id, r.heading)?;
            self.owner.child(4);
            self.heading = Some(Box::new(RetainedText::new(self.heading_bounds)));
            label(
                self.heading.as_mut().unwrap(),
                f,
                values::FRONTEND_PROFILE_HEADING,
                values::FRONTEND_ACTION_FONT,
                values::PANEL_CENTER_STYLE,
            )?;
            let width = host.normalize_scroll_width()? as f32;
            let mut bounds = self.list_bounds;
            bounds[2] -= width;
            let id = self.owner.frontend_control(5, WidgetKind::FrontendRow(5))?;
            self.listing = Some(Box::new(RowGroup::new(id, 5, bounds)));
            let list = self.listing.as_mut().unwrap();
            list.initialize(f)?;
            list.set_capacity(f, values::FRONTEND_PROFILE_CAPACITY)?;
            let id = self
                .owner
                .frontend_control(6, WidgetKind::FrontendScroll(6))?;
            self.scroll = Some(Box::new(Scroll::new(id, 6, true)));
            let scroll = self.scroll.as_mut().unwrap();
            scroll.initialize(
                integer(self.list_bounds[2] - width)?,
                integer(self.list_bounds[1] + values::FRONTEND_PROFILE_SCROLL_Y)?,
                integer(self.list_bounds[3] - self.list_bounds[1])?,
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
            return Err("Profiles failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Profiles layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    fn selection_actions(&mut self) {
        let selected = self.listing.as_ref().unwrap().selected != Some(-1);
        for slot in values::FRONTEND_PROFILE_SELECTION_ACTIONS {
            self.actions[slot].set_disabled(!selected);
        }
    }
    fn select_negative(&mut self, host: &mut impl Host) -> Result<(), String> {
        let marker = host.marker_before_rows()?;
        if marker != -1 {
            self.listing.as_mut().unwrap().selected = Some(-1);
        }
        self.selection_actions();
        Ok(())
    }
    fn accept(&mut self, f: &mut Fonts, name: &[u8], current: bool) -> Result<(), String> {
        if name.len() > values::FRONTEND_PROFILE_NAME_LIMIT {
            return Ok(());
        }
        let list = self.listing.as_mut().unwrap();
        let row = usize::try_from(list.count.ok_or("Profile count absent")?)
            .map_err(|_| "Negative profile count")?;
        if row >= self.names.len() {
            return Err("Profile scan exceeds retained fixed name slots".into());
        }
        list.append_with_scroll(f, row, name, self.scroll.as_deref_mut())?;
        list.set_marker(row, row as i32);
        self.names[row] = name.to_vec();
        let visible = list.text.text.visible;
        if current {
            list.selected = Some(row as i32);
            let first = if row as u32 >= visible {
                row as i32 - visible as i32 + 1
            } else {
                0
            };
            list.current = Some(first);
            list.text.text.first = first as u32;
            self.scroll
                .as_mut()
                .unwrap()
                .apply(first, &mut ProfileScrollEvent)?;
            self.selection_actions();
        }
        Ok(())
    }
    pub fn show(&mut self, f: &mut Fonts, host: &mut impl Host) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            host.start_music()?;
            for slot in values::FRONTEND_PROFILE_SELECTION_ACTIONS {
                self.actions[slot].set_disabled(true);
            }
            self.select_negative(host)?;
            self.listing
                .as_mut()
                .unwrap()
                .set_capacity(f, values::FRONTEND_PROFILE_CAPACITY)?;
            self.listing.as_mut().unwrap().clear_selection()?;
            self.select_negative(host)?;
            for slot in values::FRONTEND_PROFILE_SELECTION_ACTIONS {
                self.actions[slot].set_disabled(true);
            }
            host.scan_profiles(&mut |name, current| self.accept(f, name, current))?;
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
    fn selected_name(&self) -> Result<&[u8], String> {
        let row = self
            .listing
            .as_ref()
            .unwrap()
            .selected
            .ok_or("Profile selection uninitialized")?;
        self.names
            .get(usize::try_from(row).map_err(|_| "Profile action before name table")?)
            .map(Vec::as_slice)
            .ok_or_else(|| "Profile action beyond name table".into())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        host: &mut impl Host,
        g: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match (code, action) {
                (12, 0) => host.begin_registration()?,
                (12, 1) => host.delete_prompt(self.selected_name()?)?,
                (12, 2 | 3) => {
                    if self.listing.as_ref().unwrap().selected != Some(-1) {
                        let name = self.selected_name()?.to_vec();
                        self.hide(g)?;
                        host.activate_profile(&name)?;
                        host.present(PanelId::Frontend(4))?;
                    }
                }
                (29, _) => self.selection_actions(),
                _ => (),
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
impl Secondary {
    pub fn profiles(&self) -> Option<&Profiles> {
        self.profiles.as_ref()
    }
    pub fn construct_profiles(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.admit(16)?;
        let result = (|| {
            self.profiles = Some(Profiles::begin(&mut self.builder)?);
            let p = self.profiles.as_mut().unwrap();
            p.layout(&mut self.builder, f, r, host)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_profiles(&mut self, f: &mut Fonts, host: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .profiles
            .as_mut()
            .ok_or("Profiles absent")?
            .show(f, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_profiles(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.profiles
            .as_mut()
            .ok_or("Profiles absent")?
            .hide(&mut self.group)
    }
    pub fn reset_profiles(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.profiles.as_mut().ok_or("Profiles absent")?.reset()
    }
    pub fn profiles_event(
        &mut self,
        code: u32,
        action: u32,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self.profiles.as_mut().ok_or("Profiles absent")?.event(
            code,
            action,
            host,
            &mut self.group,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::super::visual_construction::ImageRef;
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    #[derive(Default)]
    struct Effects {
        calls: Vec<String>,
        fail_scan: bool,
        fail_marker: bool,
    }
    impl Host for Effects {
        fn normalize_scroll_width(&mut self) -> Result<i32, String> {
            self.calls.push("width".into());
            Ok(7)
        }
        fn start_music(&mut self) -> Result<(), String> {
            self.calls.push("music".into());
            Ok(())
        }
        fn marker_before_rows(&mut self) -> Result<i32, String> {
            self.calls.push("marker".into());
            if self.fail_marker {
                Err("authored containing preimage absent".into())
            } else {
                Ok(-1)
            }
        }
        fn scan_profiles(
            &mut self,
            accept: &mut dyn FnMut(&[u8], bool) -> Result<(), String>,
        ) -> Result<(), String> {
            self.calls.push("scan".into());
            accept(b"Opal", false)?;
            if self.fail_scan {
                return Err("authored directory scan failure".into());
            }
            accept(b"Jade", true)
        }
        fn begin_registration(&mut self) -> Result<(), String> {
            self.calls.push("registration".into());
            Ok(())
        }
        fn delete_prompt(&mut self, name: &[u8]) -> Result<(), String> {
            self.calls
                .push(format!("delete {}", String::from_utf8_lossy(name)));
            Ok(())
        }
        fn activate_profile(&mut self, name: &[u8]) -> Result<(), String> {
            self.calls
                .push(format!("activate {}", String::from_utf8_lossy(name)));
            Ok(())
        }
        fn present(&mut self, id: PanelId) -> Result<(), String> {
            self.calls.push(format!("present {id:?}"));
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: super::super::tests::actions(),
            listing: "ROW FRAME",
            heading: "main",
            scroll: ScrollResources {
                metric: [7, 9],
                arrow_metric: [8, 10],
                previous: [ImageRef::Null; 4],
                next: [ImageRef::Invalid; 4],
            },
        }
    }
    fn setup() -> (Builder, Profiles, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(16, &["ROW FRAME"]);
        let mut p = Profiles::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, &resources(), &mut h).unwrap();
        let mut g = fixture::group(16);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn profiles_constructs_seven_children_and_retains_labels_row_and_scroll() {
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
        assert_eq!(g.links.head, Some(PanelId::Frontend(16)));
        let row = &**p.listing.as_ref().unwrap() as *const RowGroup;
        let heading = &**p.heading.as_ref().unwrap() as *const RetainedText;
        let bytes = p.heading.as_ref().unwrap().text.group.bytes.clone();
        assert_eq!(
            p.scroll.as_ref().unwrap().attached,
            Some(p.listing.as_ref().unwrap().id)
        );
        let text = &mut p.listing.as_mut().unwrap().text.text;
        text.bounds[3] = text.bounds[1] + 1.;
        p.show(&mut f, &mut h).unwrap();
        assert_eq!(h.calls, ["width", "music", "marker", "marker", "scan"]);
        assert_eq!(p.listing.as_ref().unwrap().selected, Some(1));
        assert_eq!(p.listing.as_ref().unwrap().count, Some(2));
        assert_eq!(p.names[1], b"Jade");
        assert_eq!(p.scroll.as_ref().unwrap().position, 1);
        assert!(p.scroll.as_ref().unwrap().center > 0.);
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(row, &**p.listing.as_ref().unwrap() as *const RowGroup);
        assert_eq!(
            heading,
            &**p.heading.as_ref().unwrap() as *const RetainedText
        );
        assert_eq!(bytes, p.heading.as_ref().unwrap().text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources(), &mut h).is_err());
    }
    #[test]
    fn profile_events_use_retained_selection_and_hide_before_activation() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        p.show(&mut f, &mut h).unwrap();
        h.calls.clear();
        p.event(12, 0, &mut h, &mut g).unwrap();
        p.event(12, 1, &mut h, &mut g).unwrap();
        p.event(12, 2, &mut h, &mut g).unwrap();
        assert_eq!(
            h.calls,
            [
                "registration",
                "delete Jade",
                "activate Jade",
                "present Frontend(4)"
            ]
        );
        assert_eq!(p.owner.panel.requested, 0);
        assert!(!p.actions[1].disabled());
    }
    #[test]
    fn profile_scan_and_before_marker_failures_keep_partial_effects_without_replay() {
        let (_, mut p, mut f, _, mut h) = setup();
        h.fail_scan = true;
        assert!(p.show(&mut f, &mut h).is_err());
        assert_eq!(p.listing.as_ref().unwrap().count, Some(1));
        assert_eq!(p.names[0], b"Opal");
        let calls = h.calls.clone();
        assert!(p.show(&mut f, &mut h).is_err());
        assert!(p.reset().is_err());
        assert_eq!(calls, h.calls);
        let (_, mut p, mut f, _, mut h) = setup();
        h.fail_marker = true;
        assert!(p.show(&mut f, &mut h).is_err());
        assert_eq!(p.owner.panel.requested, 1);
        assert_eq!(p.owner.panel.moving, 1);
        assert!(!h.calls.contains(&"scan".to_string()));
    }
    #[test]
    fn containing_profiles_frontier_retains_real_owner_and_refuses_skips() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(s.construct_profiles(&mut f, &resources(), &mut h).is_err());
        assert!(s.profiles().is_none());
        s.group = fixture::group(16);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(16))
            .unwrap();
        let mut record = [0; 35];
        record[..9].copy_from_slice(b"ROW FRAME");
        record[33] = 1;
        model.records35.push(record);
        s.construct_profiles(&mut f, &resources(), &mut h).unwrap();
        s.show_profiles(&mut f, &mut h).unwrap();
        s.hide_profiles().unwrap();
        s.reset_profiles().unwrap();
        assert!(s.construct_profiles(&mut f, &resources(), &mut h).is_err());
        assert!(s.require_complete().is_err());
    }
}
