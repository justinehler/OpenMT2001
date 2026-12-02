use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources() -> Resources<'static> {
    Resources {
        actions: std::array::from_fn(|i| ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [i as u8, 13, 17],
        }),
        title_region: "MAIN",
        title_caption: 7,
    }
}
fn ready() -> (SettingsHub, PointerGroup) {
    let mut b = fixture::builder(5, &["MAIN"]);
    let mut p = SettingsHub::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(5);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
#[derive(Default)]
struct Peer {
    restricted: bool,
    events: Vec<&'static str>,
    targets: Vec<PanelId>,
    fail_defaults: bool,
}
impl Host for Peer {
    fn restricted(&mut self) -> Result<bool, String> {
        Ok(self.restricted)
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
    fn credits_sequence(&mut self) -> Result<(), String> {
        self.events.push("sequence");
        Ok(())
    }
    fn set_credits(&mut self) -> Result<(), String> {
        self.events.push("credits");
        Ok(())
    }
    fn prepare_defaults(&mut self) -> Result<(), String> {
        self.events.push("defaults");
        if self.fail_defaults {
            Err("authored defaults refusal".into())
        } else {
            Ok(())
        }
    }
    fn apply_settings(&mut self) -> Result<(), String> {
        self.events.push("apply");
        Ok(())
    }
}
#[test]
fn retains_action_then_heading_order_and_registration() {
    let (mut p, g) = ready();
    assert_eq!(p.owner.panel.children.len(), 8);
    assert_eq!(p.actions.len(), 7);
    assert_eq!(g.links.len(), 6);
    assert_eq!(g.links.head, Some(PanelId::Frontend(5)));
    assert_eq!(p.heading_key, values::SETTINGS_HUB_TITLE_KEY);
    assert_eq!(p.heading.as_ref().unwrap().text.group.count, 1);
    assert!(p.actions.iter().all(|a| a.visual.caption.group.count == 1));
    assert!(p.owner.register_in_group(&mut fixture::group(4)).is_err());
    let title = &**p.heading.as_ref().unwrap() as *const _;
    p.reset().unwrap();
    assert_eq!(title, &**p.heading.as_ref().unwrap() as *const _);
}
#[test]
fn restriction_lifecycle_routes_and_defaults_preserve_identity() {
    let (mut p, mut g) = ready();
    let mut h = Peer {
        restricted: true,
        ..Default::default()
    };
    p.show(&mut h).unwrap();
    assert_eq!(p.owner.panel.block34d, 1);
    for index in values::SETTINGS_HUB_RESTRICTED {
        assert!(p.actions[index].disabled());
    }
    p.event(&mut h, &mut g, 12, 5).unwrap();
    assert_eq!(
        h.targets,
        vec![PanelId::Frontend(values::SETTINGS_HUB_BACK[1])]
    );
    assert_eq!(p.owner.panel.block34d, 0);
    h.restricted = false;
    p.show(&mut h).unwrap();
    for index in values::SETTINGS_HUB_RESTRICTED {
        assert!(!p.actions[index].disabled());
    }
    p.event(&mut h, &mut g, 12, 6).unwrap();
    assert_eq!(h.events, vec!["defaults", "apply"]);
    p.event(&mut h, &mut g, 12, 4).unwrap();
    assert_eq!(&h.events[2..], &["sequence", "credits"]);
    p.show(&mut h).unwrap();
    p.event(&mut h, &mut g, 12, 0).unwrap();
    assert_eq!(
        h.targets.last(),
        Some(&PanelId::Frontend(values::SETTINGS_HUB_TARGETS[0]))
    );
}
#[test]
fn failures_keep_heading_and_stop_later_defaults_effect() {
    let mut b = fixture::builder(5, &["MAIN"]);
    let mut p = SettingsHub::begin(&mut b).unwrap();
    let mut r = resources();
    r.title_caption = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert_eq!(p.actions.len(), 7);
    assert!(p.heading.is_some());
    assert!(!p.owner.layout_complete());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources())
            .is_err()
    );
    let (mut p, mut g) = ready();
    let mut h = Peer {
        fail_defaults: true,
        ..Default::default()
    };
    assert!(p.event(&mut h, &mut g, 12, 6).is_err());
    assert_eq!(h.events, vec!["defaults"]);
}
