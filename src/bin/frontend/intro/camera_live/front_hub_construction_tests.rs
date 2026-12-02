use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources(labels: bool) -> Resources<'static> {
    Resources {
        actions: std::array::from_fn(|i| ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [i as u8, 13, 17],
        }),
        fingerprints: labels.then(|| std::array::from_fn(|_| Caption::Bytes(b"Aster".to_vec()))),
    }
}
fn ready(labels: bool) -> (FrontHub, PointerGroup) {
    let mut b = fixture::builder(4, &["MAIN"]);
    let mut p = FrontHub::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources(labels))
        .unwrap();
    let mut g = fixture::group(4);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
#[derive(Default)]
struct Peer {
    events: Vec<&'static str>,
    targets: Vec<PanelId>,
    fail_music: bool,
}
impl Host for Peer {
    fn clear_attract_idle(&mut self) -> Result<(), String> {
        self.events.push("idle");
        Ok(())
    }
    fn reset_music(&mut self) -> Result<(), String> {
        self.events.push("reset music");
        if self.fail_music {
            Err("authored music refusal".into())
        } else {
            Ok(())
        }
    }
    fn register_music(&mut self, _: &[u8], i: usize) -> Result<(), String> {
        assert!(i < 7);
        self.events.push("register");
        Ok(())
    }
    fn start_music(&mut self, n: &[u8]) -> Result<(), String> {
        assert_eq!(n, b"Elm");
        self.events.push("start music");
        Ok(())
    }
    fn intro_pending(&mut self) -> Result<bool, String> {
        Ok(true)
    }
    fn alternate_height(&mut self) -> Result<bool, String> {
        Ok(true)
    }
    fn configure_orbit(&mut self, p: [f32; 6], m: u32) -> Result<(), String> {
        assert_eq!(p[1], values::FRONT_HUB_ORBIT_HIGH);
        assert_eq!(m, 1);
        self.events.push("orbit");
        Ok(())
    }
    fn clear_intro_pending(&mut self) -> Result<(), String> {
        self.events.push("clear intro");
        Ok(())
    }
    fn camera_kind(&mut self, k: i32) -> Result<(), String> {
        assert_eq!(k, values::FRONT_HUB_CAMERA_KIND);
        self.events.push("camera");
        Ok(())
    }
    fn profile_caption(&mut self, _: &mut Fonts) -> Result<Caption, String> {
        self.events.push("profile");
        Ok(Caption::Bytes(b"Birch".to_vec()))
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
    fn attract_sequence(&mut self) -> Result<(), String> {
        self.events.push("attract");
        Ok(())
    }
    fn confirm_exit(&mut self) -> Result<(), String> {
        self.events.push("confirm");
        Ok(())
    }
    fn release_prompt(&mut self) -> Result<(), String> {
        self.events.push("release");
        Ok(())
    }
    fn hide_prompt(&mut self) -> Result<(), String> {
        self.events.push("hide prompt");
        Ok(())
    }
    fn request_quit(&mut self) -> Result<(), String> {
        self.events.push("request quit");
        Ok(())
    }
    fn quit_frontend(&mut self) -> Result<(), String> {
        self.events.push("quit");
        Ok(())
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        music: std::array::from_fn(|_| b"Oak".to_vec()),
        intro: b"Elm".to_vec(),
    }
}
#[test]
fn retains_optional_labels_action_order_aliases_and_exact_registration() {
    let (p, g) = ready(true);
    assert_eq!(p.fingerprints.len(), 3);
    assert_eq!(p.owner.panel.children.len(), 10);
    assert_eq!(g.links.head, Some(PanelId::Frontend(4)));
    assert_eq!(g.links.len(), 5);
    assert_eq!(p.ready, Some(1));
    for (key, slot) in values::FRONT_HUB_SLOTS.into_iter().enumerate() {
        assert_eq!(p.slots[slot], Some(key));
        assert_eq!(p.actions[key].visual.caption.group.count, 1);
    }
    assert!(p.fingerprints.iter().all(|t| t.text.group.count > 0));
    let (p, _) = ready(false);
    assert!(p.fingerprints.is_empty());
    assert_eq!(p.owner.panel.children.len(), 7);
}
#[test]
fn lifecycle_updates_retained_caption_and_routes_idle_and_reply() {
    let (mut p, mut g) = ready(true);
    let mut h = Peer::default();
    let mut f = fixture::fonts();
    let r = runtime();
    let caption = &p.actions[0].visual.caption as *const _;
    p.show(&mut f, &mut h, &r).unwrap();
    assert_eq!(h.events.first(), Some(&"idle"));
    assert_eq!(h.events.last(), Some(&"profile"));
    assert_eq!(
        h.events.iter().filter(|&&e| e == "register").count(),
        r.music.len()
    );
    p.show(&mut f, &mut h, &r).unwrap();
    assert_eq!(h.events.iter().filter(|&&e| e == "profile").count(), 1);
    p.reset().unwrap();
    assert_eq!(caption, &p.actions[0].visual.caption as *const _);
    p.event(&mut h, &mut g, 12, 0).unwrap();
    assert_eq!(
        h.targets,
        vec![PanelId::Frontend(values::FRONT_HUB_TARGETS[0])]
    );
    p.show(&mut f, &mut h, &r).unwrap();
    p.idle_ticks = values::FRONT_HUB_IDLE_LIMIT - 1;
    p.event(&mut h, &mut g, 1, 0).unwrap();
    assert_eq!(h.events.last(), Some(&"attract"));
    p.event(&mut h, &mut g, 12, 6).unwrap();
    p.reply(&mut h, &mut g, 0).unwrap();
    assert_eq!(
        &h.events[h.events.len() - 4..],
        &["release", "hide prompt", "request quit", "quit"]
    );
}
#[test]
fn rejected_layout_and_show_keep_reached_prefix() {
    let mut b = fixture::builder(4, &["MAIN"]);
    let mut p = FrontHub::begin(&mut b).unwrap();
    let mut r = resources(true);
    r.actions[6].identifier = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert_eq!(p.fingerprints.len(), 3);
    assert_eq!(p.actions.len(), 7);
    assert!(!p.owner.layout_complete());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources(true))
            .is_err()
    );
    let (mut p, _) = ready(false);
    let mut h = Peer {
        fail_music: true,
        ..Default::default()
    };
    assert!(p.show(&mut fixture::fonts(), &mut h, &runtime()).is_err());
    assert_eq!(p.owner.panel.requested, 1);
    assert_eq!(p.owner.panel.moving, 1);
    assert_eq!(h.events, vec!["idle", "reset music"]);
}
