//! Save-name entry at Secondary20. The source click and input-submit paths
//! intentionally perform save/disable/overwrite work in different orders.
use super::{frontend_text::*, typed_panel::*, *};

pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 2],
    pub backing: &'a str,
    pub title: &'a str,
    pub input: &'a str,
    pub information: &'a str,
}
pub trait Host {
    fn focus_input(&mut self, id: WidgetId) -> Result<(), String>;
    fn release_panel(&mut self, id: PanelId) -> Result<(), String>;
    fn unblock_save_list(&mut self) -> Result<(), String>;
    fn clear_keyboard_target(&mut self) -> Result<(), String>;
    /// Apply the supplied filename resource, with the source bounded domain.
    fn filename(&mut self, text: &[u8]) -> Result<Vec<u8>, String>;
    fn save(&mut self, filename: &[u8]) -> Result<(), String>;
    fn refresh_saves(&mut self) -> Result<(), String>;
    fn present_saves(&mut self) -> Result<(), String>;
    fn select_existing(&mut self, filename: &[u8]) -> Result<bool, String>;
    fn overwrite_prompt(&mut self, filename: &[u8]) -> Result<(), String>;
}
pub struct SaveName {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub title: Option<Box<RetainedText>>,
    pub information: Option<Box<RetainedText>>,
    pub input: Option<Box<InputControl>>,
    pub backing: [f32; 4],
    pub title_bounds: [f32; 4],
    pub input_bounds: [f32; 4],
    pub flag: u8,
    started: bool,
    failed: bool,
}
impl SaveName {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                builder,
                PanelId::Frontend(20),
                values::FRONTEND_SAVE_NAME_SPAN,
                None,
            )?,
            actions: Vec::new(),
            title: None,
            information: None,
            input: None,
            backing: [0.; 4],
            title_bounds: [0.; 4],
            input_bounds: [0.; 4],
            flag: 0,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Save name layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (key, spec) in r.actions.iter().enumerate() {
                let bounds = named(builder, self.owner.id, spec.region)?;
                self.owner.child(key as u32);
                self.actions.push(Box::new(Action::new(spec.rgb)));
                self.actions.last_mut().unwrap().initialize(
                    bounds,
                    fonts,
                    spec.identifier,
                    values::FRONTEND_ACTION_FONT,
                )?;
            }
            self.backing = named(builder, self.owner.id, r.backing)?;
            self.title_bounds = named(builder, self.owner.id, r.title)?;
            self.owner.child(2);
            self.title = Some(Box::new(RetainedText::new(self.title_bounds)));
            label(
                self.title.as_mut().unwrap(),
                fonts,
                values::FRONTEND_SAVE_NAME_TITLE,
                values::FRONTEND_ACTION_FONT,
                values::PANEL_CENTER_STYLE,
            )?;
            self.input_bounds = named(builder, self.owner.id, r.input)?;
            self.input = Some(Box::new(InputControl::new(
                self.owner.input_child(3),
                self.input_bounds,
            )));
            let input = self.input.as_mut().unwrap();
            input.text.text.extent440900(self.input_bounds)?;
            input.max_width = values::FRONTEND_SAVE_NAME_WIDTH;
            input.max_length = values::FRONTEND_NAME_LENGTH;
            input.enabled = 1;
            input
                .text
                .text
                .set_font(fonts, values::FRONTEND_ACTION_FONT)?;
            input.text.text.style440650(
                values::FRONTEND_INPUT_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            input.file_name = true;
            let bounds = named(builder, self.owner.id, r.information)?;
            self.owner.child(4);
            self.information = Some(Box::new(RetainedText::new(bounds)));
            label(
                self.information.as_mut().unwrap(),
                fonts,
                values::FRONTEND_SAVE_NAME_INFORMATION,
                values::FRONTEND_INFORMATION_FONT,
                values::PANEL_CENTER_STYLE,
            )?;
            self.flag = 0;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Save name failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Save name layout failed".into());
        }
        self.owner.register_in_group(group)
    }
    fn focus(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        let input = self.input.as_mut().ok_or("Save name input absent")?;
        input.focus();
        host.focus_input(input.id)?;
        group.key_target = Some(input.id);
        Ok(())
    }
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        sample: &[u8],
        host: &mut impl Host,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_show()? {
                self.input.as_mut().unwrap().set_text(fonts, b"", sample)?;
                self.actions[0].set_disabled(true);
                self.focus(host, group)?;
                self.owner.finish_show();
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_hide()? {
                host.release_panel(self.owner.id)?;
                host.unblock_save_list()?;
                host.clear_keyboard_target()?;
                group.key_target = None;
                self.owner.finish_hide(group);
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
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
        host: &mut impl Host,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match (code, action) {
                (1, _) => {
                    self.actions[0].set_disabled(self.input.as_ref().unwrap().buffer.is_empty())
                }
                (12, 0) => {
                    let text = self.input.as_ref().unwrap().buffer.clone();
                    if !text.is_empty() {
                        let filename = host.filename(&text)?;
                        host.save(&filename)?;
                        self.hide(host, group)?;
                        host.refresh_saves()?;
                    }
                }
                (12, 1) => {
                    self.hide(host, group)?;
                    host.present_saves()?;
                }
                (22, 3) => {
                    let text = self.input.as_ref().unwrap().buffer.clone();
                    if text.is_empty() {
                        self.focus(host, group)?;
                    } else {
                        let filename = host.filename(&text)?;
                        self.hide(host, group)?;
                        if host.select_existing(&filename)? {
                            host.overwrite_prompt(&filename)?;
                        } else {
                            host.save(&filename)?;
                            host.refresh_saves()?;
                        }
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
    pub fn save_name(&self) -> Option<&SaveName> {
        self.save_name.as_ref()
    }
    pub fn construct_save_name(
        &mut self,
        fonts: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(20)?;
        let result = (|| {
            self.save_name = Some(SaveName::begin(&mut self.builder)?);
            let panel = self.save_name.as_mut().unwrap();
            panel.layout(&mut self.builder, fonts, r)?;
            Self::register(&mut self.group, &mut panel.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_save_name(
        &mut self,
        fonts: &mut Fonts,
        sample: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self.save_name.as_mut().ok_or("Save name absent")?.show(
            fonts,
            sample,
            host,
            &mut self.group,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_save_name(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .save_name
            .as_mut()
            .ok_or("Save name absent")?
            .hide(host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_save_name(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.save_name.as_mut().ok_or("Save name absent")?.reset()
    }
    pub fn save_name_event(
        &mut self,
        code: u32,
        action: u32,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self.save_name.as_mut().ok_or("Save name absent")?.event(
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
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    #[derive(Default)]
    struct Effects {
        calls: Vec<&'static str>,
        existing: bool,
        fail_save: bool,
    }
    impl Host for Effects {
        fn focus_input(&mut self, _: WidgetId) -> Result<(), String> {
            self.calls.push("focus");
            Ok(())
        }
        fn release_panel(&mut self, _: PanelId) -> Result<(), String> {
            self.calls.push("release");
            Ok(())
        }
        fn unblock_save_list(&mut self) -> Result<(), String> {
            self.calls.push("unblock");
            Ok(())
        }
        fn clear_keyboard_target(&mut self) -> Result<(), String> {
            self.calls.push("key clear");
            Ok(())
        }
        fn filename(&mut self, text: &[u8]) -> Result<Vec<u8>, String> {
            assert_eq!(text, b"Pearl");
            self.calls.push("filename");
            Ok(b"Pearl.archive".to_vec())
        }
        fn save(&mut self, name: &[u8]) -> Result<(), String> {
            assert_eq!(name, b"Pearl.archive");
            self.calls.push("save");
            if self.fail_save {
                Err("authored write failure".into())
            } else {
                Ok(())
            }
        }
        fn refresh_saves(&mut self) -> Result<(), String> {
            self.calls.push("refresh");
            Ok(())
        }
        fn present_saves(&mut self) -> Result<(), String> {
            self.calls.push("present");
            Ok(())
        }
        fn select_existing(&mut self, name: &[u8]) -> Result<bool, String> {
            assert_eq!(name, b"Pearl.archive");
            self.calls.push("exists");
            Ok(self.existing)
        }
        fn overwrite_prompt(&mut self, name: &[u8]) -> Result<(), String> {
            assert_eq!(name, b"Pearl.archive");
            self.calls.push("overwrite");
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: super::super::tests::actions(),
            backing: "main",
            title: "main",
            input: "main",
            information: "main",
        }
    }
    fn setup() -> (Builder, SaveName, Fonts, PointerGroup) {
        let mut b = fixture::builder(20, &[]);
        let mut p = SaveName::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        p.layout(&mut b, &mut f, &resources()).unwrap();
        let mut g = fixture::group(20);
        p.register(&mut g).unwrap();
        (b, p, f, g)
    }
    #[test]
    fn save_name_retains_constructor_order_labels_and_slot() {
        let (mut b, mut p, mut f, mut g) = setup();
        assert_eq!(
            p.owner.events,
            std::iter::once(ConstructionEvent::Bound)
                .chain((0..5).map(ConstructionEvent::Child))
                .chain([
                    ConstructionEvent::LayoutReturned,
                    ConstructionEvent::Registered
                ])
                .collect::<Vec<_>>()
        );
        assert_eq!(g.links.head, Some(PanelId::Frontend(20)));
        assert_eq!(g.links.len(), 21);
        assert!(p.input.as_ref().unwrap().file_name);
        assert!(p.information.as_ref().unwrap().text.group.count > 0);
        let input = &**p.input.as_ref().unwrap() as *const InputControl;
        let title = p.title.as_ref().unwrap().text.group.bytes.clone();
        let information = p.information.as_ref().unwrap().text.group.bytes.clone();
        let mut h = Effects::default();
        p.show(&mut f, b"Ax", &mut h, &mut g).unwrap();
        p.show(&mut f, b"Ax", &mut h, &mut g).unwrap();
        assert_eq!(h.calls, ["focus"]);
        p.hide(&mut h, &mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(h.calls, ["focus", "release", "unblock", "key clear"]);
        assert_eq!(g.key_target, None);
        assert_eq!(input, &**p.input.as_ref().unwrap() as *const InputControl);
        assert_eq!(title, p.title.as_ref().unwrap().text.group.bytes);
        assert_eq!(
            information,
            p.information.as_ref().unwrap().text.group.bytes
        );
        assert!(p.layout(&mut b, &mut f, &resources()).is_err());
    }
    #[test]
    fn click_saves_before_hide_while_input_submission_checks_overwrite_after_hide() {
        let (_, mut p, mut f, mut g) = setup();
        let mut h = Effects::default();
        p.show(&mut f, b"Ax", &mut h, &mut g).unwrap();
        p.input.as_mut().unwrap().buffer = b"Pearl".to_vec();
        p.event(12, 0, &mut h, &mut g).unwrap();
        assert_eq!(
            h.calls,
            [
                "focus",
                "filename",
                "save",
                "release",
                "unblock",
                "key clear",
                "refresh"
            ]
        );
        let (_, mut p, mut f, mut g) = setup();
        let mut h = Effects {
            existing: true,
            ..Default::default()
        };
        p.show(&mut f, b"Ax", &mut h, &mut g).unwrap();
        p.event(22, 3, &mut h, &mut g).unwrap();
        p.input.as_mut().unwrap().buffer = b"Pearl".to_vec();
        p.event(22, 3, &mut h, &mut g).unwrap();
        assert_eq!(
            h.calls,
            [
                "focus",
                "focus",
                "filename",
                "release",
                "unblock",
                "key clear",
                "exists",
                "overwrite"
            ]
        );
    }
    #[test]
    fn save_name_failure_retains_input_and_closes_replay() {
        let (_, mut p, mut f, mut g) = setup();
        let mut h = Effects {
            fail_save: true,
            ..Default::default()
        };
        p.show(&mut f, b"Ax", &mut h, &mut g).unwrap();
        p.input.as_mut().unwrap().buffer = b"Pearl".to_vec();
        assert!(p.event(12, 0, &mut h, &mut g).is_err());
        assert_eq!(p.owner.panel.requested, 1);
        assert_eq!(p.input.as_ref().unwrap().buffer, b"Pearl");
        let calls = h.calls.clone();
        assert!(p.reset().is_err());
        assert!(p.event(12, 0, &mut h, &mut g).is_err());
        assert_eq!(h.calls, calls);
        let mut b = fixture::builder(20, &[]);
        let mut p = SaveName::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        f.fonts.remove(&3);
        assert!(p.layout(&mut b, &mut f, &resources()).is_err());
        assert!(p.input.is_some());
        assert!(p.information.is_some());
        assert!(p.register(&mut fixture::group(20)).is_err());
        assert!(
            p.layout(&mut b, &mut fixture::fonts(), &resources())
                .is_err()
        );
    }
    #[test]
    fn containing_save_name_requires_twentieth_frontier() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        assert!(s.construct_save_name(&mut f, &resources()).is_err());
        assert!(s.save_name().is_none());
        s.group = fixture::group(20);
        s.construct_save_name(&mut f, &resources()).unwrap();
        s.show_save_name(&mut f, b"Ax", &mut Effects::default())
            .unwrap();
        s.hide_save_name(&mut Effects::default()).unwrap();
        s.reset_save_name().unwrap();
        assert!(s.construct_save_name(&mut f, &resources()).is_err());
        assert!(s.require_complete().is_err());
    }
}
