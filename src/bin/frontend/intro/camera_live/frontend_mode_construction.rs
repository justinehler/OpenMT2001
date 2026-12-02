//! Secondary mode menu (registration21). Its birth declaration is a common
//! shell; the actual layout retains five descriptor-created Visual actions.
use super::*;

pub trait Host {
    fn setup_mode(&mut self, mode: u32) -> Result<(), String>;
    fn select_level(&mut self, identifier: u32, difficulty: i32) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
}
pub struct ModeMenu {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    started: bool,
    failed: bool,
}
impl ModeMenu {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                builder,
                PanelId::Frontend(21),
                values::FRONTEND_MODE_MENU_SPAN,
                None,
            )?,
            actions: Vec::new(),
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        resources: &[ActionResource<'_>; 5],
    ) -> Result<(), String> {
        if self.started {
            return Err("Mode menu layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (key, spec) in resources.iter().enumerate() {
                let bounds = typed_panel::named(builder, self.owner.id, spec.region)?;
                self.owner.child(key as u32);
                self.actions.push(Box::new(Action::new(spec.rgb)));
                self.actions.last_mut().unwrap().initialize(
                    bounds,
                    fonts,
                    spec.identifier,
                    values::FRONTEND_MODE_MENU_FONT,
                )?;
            }
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Mode menu failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Mode menu layout failed".into());
        }
        self.owner.register_in_group(group)
    }
    pub fn show(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.show().map(|_| ())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group).map(|_| ())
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
        if code != values::FRONTEND_CLICK_EVENT
            || action >= values::FRONTEND_MODE_MENU_DESTINATIONS.len() as u32
        {
            return Ok(());
        }
        let result = (|| {
            self.hide(group)?;
            if action == values::FRONTEND_MODE_MENU_SPECIAL_ACTION {
                host.select_level(values::FRONTEND_MODE_MENU_LEVEL, 0)?;
            }
            if action < values::FRONTEND_MODE_MENU_RETURN_ACTION {
                host.setup_mode(action)?;
            }
            host.present(PanelId::Frontend(
                values::FRONTEND_MODE_MENU_DESTINATIONS[action as usize],
            ))
        })();
        self.failed = result.is_err();
        result
    }
}
impl Secondary {
    pub fn mode_menu(&self) -> Option<&ModeMenu> {
        self.mode_menu.as_ref()
    }
    pub fn construct_mode_menu(
        &mut self,
        fonts: &mut Fonts,
        r: &[ActionResource<'_>; 5],
    ) -> Result<(), String> {
        self.admit(21)?;
        let result = (|| {
            self.mode_menu = Some(ModeMenu::begin(&mut self.builder)?);
            let p = self.mode_menu.as_mut().unwrap();
            p.layout(&mut self.builder, fonts, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_mode_menu(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.mode_menu.as_mut().ok_or("Mode menu absent")?.show()
    }
    pub fn hide_mode_menu(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.mode_menu
            .as_mut()
            .ok_or("Mode menu absent")?
            .hide(&mut self.group)
    }
    pub fn reset_mode_menu(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.mode_menu.as_mut().ok_or("Mode menu absent")?.reset()
    }
    pub fn mode_menu_event(
        &mut self,
        code: u32,
        action: u32,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self.mode_menu.as_mut().ok_or("Mode menu absent")?.event(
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
        calls: Vec<String>,
        fail: bool,
    }
    impl Host for Effects {
        fn setup_mode(&mut self, m: u32) -> Result<(), String> {
            self.calls.push(format!("setup {m}"));
            if self.fail {
                Err("authored setup failure".into())
            } else {
                Ok(())
            }
        }
        fn select_level(&mut self, id: u32, d: i32) -> Result<(), String> {
            self.calls.push(format!("level {id} {d}"));
            Ok(())
        }
        fn present(&mut self, p: PanelId) -> Result<(), String> {
            self.calls.push(format!("present {p:?}"));
            Ok(())
        }
    }
    fn setup() -> (Builder, ModeMenu, Fonts, PointerGroup) {
        let mut b = fixture::builder(21, &[]);
        let mut p = ModeMenu::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        p.layout(&mut b, &mut f, &super::super::tests::actions())
            .unwrap();
        let mut g = fixture::group(21);
        p.register(&mut g).unwrap();
        (b, p, f, g)
    }
    #[test]
    fn mode_menu_retains_five_actions_labels_and_exact_slot() {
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
        assert_eq!(g.links.head, Some(PanelId::Frontend(21)));
        let address = &*p.actions[4] as *const Action;
        let bytes = p.actions[4].visual.caption.group.bytes.clone();
        p.show().unwrap();
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(address, &*p.actions[4] as *const Action);
        assert_eq!(bytes, p.actions[4].visual.caption.group.bytes);
        assert!(
            p.layout(&mut b, &mut f, &super::super::tests::actions())
                .is_err()
        );
    }
    #[test]
    fn mode_menu_routes_every_action_and_keeps_level_selection_before_setup() {
        for (action, destination) in values::FRONTEND_MODE_MENU_DESTINATIONS
            .into_iter()
            .enumerate()
        {
            let (_, mut p, _, mut g) = setup();
            p.show().unwrap();
            let mut h = Effects::default();
            p.event(12, action as u32, &mut h, &mut g).unwrap();
            assert_eq!(p.owner.panel.requested, 0);
            assert_eq!(
                h.calls.last(),
                Some(&format!("present Frontend({destination})"))
            );
            if action == 2 {
                assert!(h.calls[0].starts_with("level "));
                assert_eq!(h.calls[1], "setup 2");
            } else if action < 4 {
                assert_eq!(h.calls[0], format!("setup {action}"));
            } else {
                assert_eq!(h.calls.len(), 1);
            }
        }
    }
    #[test]
    fn mode_menu_failure_keeps_partial_child_or_closed_event() {
        let mut b = fixture::builder(21, &[]);
        let mut p = ModeMenu::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        f.fonts.remove(&4);
        assert!(
            p.layout(&mut b, &mut f, &super::super::tests::actions())
                .is_err()
        );
        assert_eq!(p.actions.len(), 1);
        assert!(p.register(&mut fixture::group(21)).is_err());
        assert!(
            p.layout(
                &mut b,
                &mut fixture::fonts(),
                &super::super::tests::actions()
            )
            .is_err()
        );
        let (_, mut p, _, mut g) = setup();
        p.show().unwrap();
        let mut h = Effects {
            fail: true,
            ..Default::default()
        };
        assert!(p.event(12, 0, &mut h, &mut g).is_err());
        assert_eq!(p.owner.panel.requested, 0);
        assert_eq!(h.calls, ["setup 0"]);
        assert!(p.event(12, 0, &mut h, &mut g).is_err());
        assert_eq!(h.calls, ["setup 0"]);
    }
    #[test]
    fn containing_mode_menu_cannot_skip_and_never_claims_complete() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let r = super::super::tests::actions();
        assert!(s.construct_mode_menu(&mut f, &r).is_err());
        assert!(s.mode_menu().is_none());
        s.group = fixture::group(21);
        s.construct_mode_menu(&mut f, &r).unwrap();
        s.show_mode_menu().unwrap();
        s.hide_mode_menu().unwrap();
        s.reset_mode_menu().unwrap();
        assert!(s.construct_mode_menu(&mut f, &r).is_err());
        assert!(s.require_complete().is_err());
    }
}
