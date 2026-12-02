use super::super::super::super::visual_construction::ImageRef;
use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources() -> Resources<'static> {
    Resources {
        action: ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [11, 13, 17],
        },
        regions: ["MAIN"; 24],
        captions: [7; 14],
        caption_color: 0x7391abc3,
        radio_images: [271, 279],
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
    }
}
#[derive(Default)]
struct Peer {
    clip: i32,
    detail: i32,
    gamma: u32,
    events: Vec<&'static str>,
    targets: Vec<PanelId>,
    fail_gamma: bool,
}
impl Host for Peer {
    fn clip_mode(&mut self) -> Result<i32, String> {
        Ok(self.clip)
    }
    fn set_clip_mode(&mut self, v: i32) -> Result<(), String> {
        self.events.push("clip");
        self.clip = v;
        Ok(())
    }
    fn detail_mode(&mut self) -> Result<i32, String> {
        Ok(self.detail)
    }
    fn set_detail_mode(&mut self, v: i32) -> Result<(), String> {
        self.events.push("detail");
        self.detail = v;
        Ok(())
    }
    fn gamma(&mut self) -> Result<u32, String> {
        Ok(self.gamma)
    }
    fn set_gamma(&mut self, v: u32) -> Result<(), String> {
        self.events.push("gamma");
        self.gamma = v;
        if self.fail_gamma {
            Err("authored gamma refusal".into())
        } else {
            Ok(())
        }
    }
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("sound");
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
}
fn ready() -> (GraphicsSettings, PointerGroup, Peer) {
    let mut b = fixture::builder(8, &["MAIN"]);
    let mut p = GraphicsSettings::begin(&mut b).unwrap();
    let mut h = Peer::default();
    p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
        .unwrap();
    let mut g = fixture::group(8);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g, h)
}
#[test]
fn construction_retains_labels_radios_peer_groups_and_initial_callback() {
    let (p, g, h) = ready();
    assert_eq!(p.owner.panel.children.len(), 21);
    assert_eq!(p.labels.len(), 14);
    assert_eq!(p.label_keys, values::GRAPHICS_LABEL_KEYS);
    assert_eq!(p.radios.len(), 5);
    assert_eq!(g.links.len(), 9);
    assert_eq!(g.links.head, Some(PanelId::Frontend(8)));
    assert_eq!(h.events, vec!["gamma"]);
    assert_eq!(
        p.slider.as_ref().unwrap().position,
        values::GRAPHICS_SLIDER_INITIAL
    );
    for &slot in &values::GRAPHICS_FIRST_RADIOS {
        assert!(p.radios[slot].peers.iter().all(Option::is_some));
    }
    for &slot in &values::GRAPHICS_SECOND_RADIOS {
        assert_eq!(p.radios[slot].peers[1], None);
    }
    assert_eq!(p.radios[0].active, 1);
    assert_eq!(p.radios[1].active, 1);
    assert!(p.labels.iter().all(|t| t.text.group.count == 1));
}
#[test]
fn show_clamps_detail_and_child_events_clear_same_peers_before_store() {
    let (mut p, mut g, mut h) = ready();
    h.clip = 2;
    h.detail = 17;
    h.gamma = 37;
    h.events.clear();
    let radio = &*p.radios[0] as *const _;
    p.show(&mut h).unwrap();
    assert_eq!(h.detail, 1);
    assert_eq!(h.events, vec!["detail", "gamma"]);
    assert_eq!(p.radios[4].active, 1);
    assert_eq!(p.radios[0].active, 0);
    assert_eq!(p.radios[3].active, 1);
    p.radio_phase(&mut h, 0, 2, 0).unwrap();
    p.radio_phase(&mut h, 0, 4, 173).unwrap();
    assert_eq!(h.clip, 0);
    assert_eq!(p.radios[0].active, 1);
    assert_eq!(p.radios[4].active, 0);
    assert_eq!(&h.events[h.events.len() - 2..], &["sound", "clip"]);
    p.apply_slider(&mut h, 41).unwrap();
    assert_eq!(h.gamma, 41);
    p.reset().unwrap();
    assert_eq!(radio, &*p.radios[0] as *const _);
    p.event(&mut h, &mut g, 12, 0, 0).unwrap();
    assert_eq!(p.owner.panel.block34d, 0);
    assert_eq!(
        h.targets,
        vec![PanelId::Frontend(values::GRAPHICS_BACK_PANEL)]
    );
}
#[test]
fn failed_gamma_keeps_reached_slider_without_endpoint_labels() {
    let mut b = fixture::builder(8, &["MAIN"]);
    let mut p = GraphicsSettings::begin(&mut b).unwrap();
    let mut h = Peer {
        fail_gamma: true,
        ..Default::default()
    };
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
            .is_err()
    );
    assert_eq!(p.labels.len(), 12);
    assert_eq!(p.radios.len(), 5);
    assert!(p.slider.is_some());
    assert!(!p.owner.layout_complete());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
            .is_err()
    );
    let (mut p, _, mut h) = ready();
    h.clip = -3;
    assert!(p.show(&mut h).is_err());
    assert_eq!(p.owner.panel.moving, 1);
    assert_eq!(p.owner.panel.block34d, 1);
}
