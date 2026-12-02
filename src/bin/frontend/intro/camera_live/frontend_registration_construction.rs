//! Profile-name entry at Secondary registration slot15. The input and every
//! caption are actual retained controls; external profile effects are synchronous.

use super::{frontend_controls::*, typed_panel::*, *};
use openmt2001::gameplay_values::panels as values;

pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 2],
    pub backing: &'a str,
    pub title: &'a str,
    pub input: &'a str,
}
pub trait Host {
    fn focus_input(&mut self, id: WidgetId) -> Result<(), String>;
    fn release_panel(&mut self, id: PanelId) -> Result<(), String>;
    fn clear_keyboard_target(&mut self) -> Result<(), String>;
    fn start_music(&mut self) -> Result<(), String>;
    fn contains_profile(&mut self, name: &[u8]) -> Result<bool, String>;
    fn create_profile(&mut self, name: &[u8]) -> Result<(), String>;
    fn refresh_profiles(&mut self) -> Result<(), String>;
    fn present(&mut self, id: PanelId) -> Result<(), String>;
    /// Open the source duplicate-name prompt, set its captions/callback, raise
    /// the same modal, and disable timeout before returning.
    fn duplicate_name(&mut self) -> Result<(), String>;
}
pub struct Registration {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub title: Option<Box<RetainedText>>,
    pub input: Option<Box<InputControl>>,
    pub backing: [f32; 4],
    pub title_bounds: [f32; 4],
    pub from_profile: bool,
    started: bool,
    failed: bool,
}
impl Registration {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                builder,
                PanelId::Frontend(15),
                values::FRONTEND_REGISTRATION_SPAN,
                None,
            )?,
            actions: Vec::new(),
            title: None,
            input: None,
            backing: [0.; 4],
            title_bounds: [0.; 4],
            from_profile: false,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        resources: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Registration layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (key, spec) in resources.actions.iter().enumerate() {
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
            self.backing = named(builder, self.owner.id, resources.backing)?;
            self.title_bounds = named(builder, self.owner.id, resources.title)?;
            self.owner.child(2);
            self.title = Some(Box::new(RetainedText::new(self.title_bounds)));
            label(
                self.title.as_mut().unwrap(),
                fonts,
                values::FRONTEND_REGISTRATION_TITLE,
                values::FRONTEND_ACTION_FONT,
                values::PANEL_CENTER_STYLE,
            )?;
            let bounds = named(builder, self.owner.id, resources.input)?;
            self.input = Some(Box::new(InputControl::new(
                self.owner.input_child(3),
                bounds,
            )));
            let input = self.input.as_mut().unwrap();
            input.text.text.extent440900(bounds)?;
            input.max_width = values::FRONTEND_REGISTRATION_WIDTH;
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
            self.from_profile = false;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Registration failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Registration layout failed".into());
        }
        self.owner.register_in_group(group)
    }
    fn focus(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        let input = self.input.as_mut().ok_or("Registration input absent")?;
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
                group.links.promote(self.owner.id)?;
                self.owner.panel.promote34b = 1;
                self.input.as_mut().unwrap().set_text(fonts, b"", sample)?;
                self.focus(host, group)?;
                self.actions[0].set_disabled(true);
                host.start_music()?;
                if self.from_profile {
                    self.actions[1].set_disabled(false);
                } else {
                    self.actions[1].set_disabled(true);
                }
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
                host.clear_keyboard_target()?;
                group.key_target = None;
                self.owner.finish_hide(group);
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    /// Construction is not replayed by the containing reset slot.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    fn submit(
        &mut self,
        host: &mut impl Host,
        group: &mut PointerGroup,
        startup_session: u8,
    ) -> Result<(), String> {
        let name = self.input.as_ref().unwrap().buffer.clone();
        if name.is_empty() {
            return self.focus(host, group);
        }
        self.hide(host, group)?;
        if host.contains_profile(&name)? {
            host.duplicate_name()?;
        } else {
            host.create_profile(&name)?;
            if self.from_profile {
                self.from_profile = false;
                host.refresh_profiles()?;
            } else if startup_session == 0 {
                host.present(PanelId::Frontend(4))?;
            }
        }
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        startup_session: u8,
        host: &mut impl Host,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            match (code, action) {
                (1, _) => {
                    self.actions[0].set_disabled(self.input.as_ref().unwrap().buffer.is_empty())
                }
                (12, 0) | (22, 3) => self.submit(host, group, startup_session)?,
                (12, 1) => {
                    self.hide(host, group)?;
                    host.present(PanelId::Frontend(16))?;
                }
                _ => (),
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    use crate::intro::camera_live::ui_graph::WidgetKind;
    #[derive(Default)]
    struct Effects {
        calls: Vec<&'static str>,
        duplicate: bool,
        fail_music: bool,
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
        fn clear_keyboard_target(&mut self) -> Result<(), String> {
            self.calls.push("key clear");
            Ok(())
        }
        fn start_music(&mut self) -> Result<(), String> {
            self.calls.push("music");
            if self.fail_music {
                Err("authored music failure".into())
            } else {
                Ok(())
            }
        }
        fn contains_profile(&mut self, name: &[u8]) -> Result<bool, String> {
            assert_eq!(name, b"Amber");
            self.calls.push("contains");
            Ok(self.duplicate)
        }
        fn create_profile(&mut self, name: &[u8]) -> Result<(), String> {
            assert_eq!(name, b"Amber");
            self.calls.push("create");
            Ok(())
        }
        fn refresh_profiles(&mut self) -> Result<(), String> {
            self.calls.push("profiles");
            Ok(())
        }
        fn present(&mut self, id: PanelId) -> Result<(), String> {
            assert!([PanelId::Frontend(4), PanelId::Frontend(16)].contains(&id));
            self.calls.push("present");
            Ok(())
        }
        fn duplicate_name(&mut self) -> Result<(), String> {
            self.calls.push("duplicate");
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            actions: [
                ActionResource {
                    region: "accept amber",
                    identifier: 8,
                    rgb: [17, 83, 46],
                },
                ActionResource {
                    region: "return amber",
                    identifier: 9,
                    rgb: [93, 12, 51],
                },
            ],
            backing: "entry backdrop",
            title: "entry heading",
            input: "entry field",
        }
    }
    fn setup() -> (Builder, Registration, Fonts) {
        let mut builder = fixture::builder(
            15,
            &[
                "accept amber",
                "return amber",
                "entry backdrop",
                "entry heading",
                "entry field",
            ],
        );
        let mut panel = Registration::begin(&mut builder).unwrap();
        let mut fonts = fixture::fonts();
        panel
            .layout(&mut builder, &mut fonts, &resources())
            .unwrap();
        (builder, panel, fonts)
    }
    #[test]
    fn containing_owner_retains_registration_and_closes_failed_frontier() {
        let mut secondary = super::super::tests::secondary();
        let mut fonts = fixture::fonts();
        assert!(
            secondary
                .construct_registration(&mut fonts, &resources())
                .is_err()
        );
        assert!(secondary.registration().is_none());
        secondary.group = fixture::group(15);
        secondary
            .construct_registration(&mut fonts, &resources())
            .unwrap();
        assert_eq!(secondary.group.links.head, Some(PanelId::Frontend(15)));
        assert!(
            secondary
                .construct_registration(&mut fonts, &resources())
                .is_err()
        );
        assert!(secondary.require_complete().is_err());
        let mut effects = Effects::default();
        secondary
            .show_registration(&mut fonts, b"Ax", &mut effects)
            .unwrap();
        secondary.hide_registration(&mut effects).unwrap();
        secondary.reset_registration().unwrap();
    }
    #[test]
    fn registration_retains_order_labels_input_and_exact_slot() {
        let (mut builder, mut panel, mut fonts) = setup();
        assert!(panel.register(&mut fixture::group(14)).is_err());
        assert_eq!(
            panel.owner.events,
            [
                ConstructionEvent::Bound,
                ConstructionEvent::Child(0),
                ConstructionEvent::Child(1),
                ConstructionEvent::Child(2),
                ConstructionEvent::Child(3),
                ConstructionEvent::LayoutReturned
            ]
        );
        assert_eq!(
            panel.owner.panel.children[3].kind,
            WidgetKind::FrontendInput(3)
        );
        assert!(!panel.title.as_ref().unwrap().text.group.bytes.is_empty());
        assert!(panel.input.as_ref().unwrap().file_name);
        let mut group = fixture::group(15);
        panel.register(&mut group).unwrap();
        assert_eq!(group.links.head, Some(PanelId::Frontend(15)));
        let title = &**panel.title.as_ref().unwrap() as *const RetainedText;
        let input = &**panel.input.as_ref().unwrap() as *const InputControl;
        let mut effects = Effects::default();
        panel.from_profile = true;
        panel
            .show(&mut fonts, b"Ax", &mut effects, &mut group)
            .unwrap();
        assert_eq!(effects.calls, ["focus", "music"]);
        panel
            .show(&mut fonts, b"Ax", &mut effects, &mut group)
            .unwrap();
        assert_eq!(effects.calls, ["focus", "music"]);
        panel
            .input
            .as_mut()
            .unwrap()
            .set_text(&mut fonts, b"Amber", b"Ax")
            .unwrap();
        panel.event(1, 67, 0, &mut effects, &mut group).unwrap();
        assert_eq!(panel.actions[0].visual.scalars[&0x333], 0);
        panel.event(22, 3, 0, &mut effects, &mut group).unwrap();
        assert_eq!(
            effects.calls,
            [
                "focus",
                "music",
                "release",
                "key clear",
                "contains",
                "create",
                "profiles"
            ]
        );
        assert_eq!(group.key_target, None);
        assert!(!panel.from_profile);
        panel.reset().unwrap();
        assert_eq!(
            title,
            &**panel.title.as_ref().unwrap() as *const RetainedText
        );
        assert_eq!(
            input,
            &**panel.input.as_ref().unwrap() as *const InputControl
        );
        assert!(
            panel
                .layout(&mut builder, &mut fonts, &resources())
                .is_err()
        );
    }
    #[test]
    fn registration_duplicate_and_empty_submission_follow_retained_input() {
        let (_, mut panel, mut fonts) = setup();
        let mut group = fixture::group(15);
        panel.register(&mut group).unwrap();
        let mut effects = Effects {
            duplicate: true,
            ..Default::default()
        };
        panel
            .show(&mut fonts, b"Ax", &mut effects, &mut group)
            .unwrap();
        panel.event(22, 3, 0, &mut effects, &mut group).unwrap();
        assert_eq!(effects.calls, ["focus", "music", "focus"]);
        panel.input.as_mut().unwrap().buffer = b"Amber".to_vec();
        panel.event(12, 0, 0, &mut effects, &mut group).unwrap();
        assert_eq!(
            effects.calls,
            [
                "focus",
                "music",
                "focus",
                "release",
                "key clear",
                "contains",
                "duplicate"
            ]
        );
    }
    #[test]
    fn registration_failed_layout_or_show_retains_effects_and_closes_replay() {
        let mut builder = fixture::builder(15, &["accept amber"]);
        let mut panel = Registration::begin(&mut builder).unwrap();
        let mut fonts = fixture::fonts();
        fonts.fonts.remove(&1);
        assert!(
            panel
                .layout(&mut builder, &mut fonts, &resources())
                .is_err()
        );
        assert_eq!(panel.actions.len(), 1);
        assert!(panel.title.is_none());
        assert!(panel.register(&mut fixture::group(15)).is_err());
        assert!(
            panel
                .layout(&mut builder, &mut fixture::fonts(), &resources())
                .is_err()
        );
        let (_, mut panel, mut fonts) = setup();
        let mut group = fixture::group(15);
        panel.register(&mut group).unwrap();
        let mut effects = Effects {
            fail_music: true,
            ..Default::default()
        };
        assert!(
            panel
                .show(&mut fonts, b"Ax", &mut effects, &mut group)
                .is_err()
        );
        assert_eq!(effects.calls, ["focus", "music"]);
        assert_eq!(panel.owner.panel.requested, 1);
        assert_eq!(panel.owner.panel.moving, 1);
        assert!(panel.reset().is_err());
        assert!(
            panel
                .show(&mut fonts, b"Ax", &mut effects, &mut group)
                .is_err()
        );
        assert_eq!(effects.calls, ["focus", "music"]);
    }
}

impl Secondary {
    pub fn registration(&self) -> Option<&Registration> {
        self.registration.as_ref()
    }
    pub fn construct_registration(
        &mut self,
        fonts: &mut Fonts,
        resources: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(15)?;
        let result = (|| {
            self.registration = Some(Registration::begin(&mut self.builder)?);
            let panel = self.registration.as_mut().unwrap();
            panel.layout(&mut self.builder, fonts, resources)?;
            Self::register(&mut self.group, &mut panel.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_registration(
        &mut self,
        fonts: &mut Fonts,
        sample: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .registration
            .as_mut()
            .ok_or("Registration absent")?
            .show(fonts, sample, host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_registration(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .registration
            .as_mut()
            .ok_or("Registration absent")?
            .hide(host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_registration(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.registration
            .as_mut()
            .ok_or("Registration absent")?
            .reset()
    }
    pub fn registration_event(
        &mut self,
        code: u32,
        action: u32,
        startup_session: u8,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .registration
            .as_mut()
            .ok_or("Registration absent")?
            .event(code, action, startup_session, host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
