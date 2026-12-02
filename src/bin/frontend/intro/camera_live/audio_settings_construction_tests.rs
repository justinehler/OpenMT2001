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
        regions: ["MAIN"; 13],
        captions: [7; 8],
        caption_color: 0x7391abc3,
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
        initial_music: 37,
    }
}
#[derive(Default)]
struct Peer {
    music: u32,
    effects: u32,
    events: Vec<&'static str>,
    factors: Vec<u32>,
    targets: Vec<PanelId>,
    fail_music: bool,
}
impl Host for Peer {
    fn music_volume(&mut self) -> Result<u32, String> {
        Ok(self.music)
    }
    fn effects_volume(&mut self) -> Result<u32, String> {
        Ok(self.effects)
    }
    fn set_music_volume(&mut self, v: u32) -> Result<(), String> {
        self.events.push("music store");
        self.music = v;
        Ok(())
    }
    fn set_effects_volume(&mut self, v: u32) -> Result<(), String> {
        self.events.push("effects store");
        self.effects = v;
        Ok(())
    }
    fn restore_music_level(&mut self, _: u32) -> Result<(), String> {
        self.events.push("music restore");
        if self.fail_music {
            Err("authored volume refusal".into())
        } else {
            Ok(())
        }
    }
    fn restore_audio_factor(&mut self, v: f32) -> Result<(), String> {
        self.events.push("effects restore");
        self.factors.push(v.to_bits());
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
}
fn ready() -> (AudioSettings, PointerGroup, Peer) {
    let mut b = fixture::builder(6, &["MAIN"]);
    let mut p = AudioSettings::begin(&mut b).unwrap();
    let mut h = Peer::default();
    p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
        .unwrap();
    let mut g = fixture::group(6);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g, h)
}
#[test]
fn constructs_ordered_texts_sliders_arrows_and_callback_before_registration() {
    let (p, g, h) = ready();
    assert_eq!(p.owner.panel.children.len(), 11);
    assert_eq!(p.labels.len(), 8);
    assert_eq!(p.label_keys, values::AUDIO_LABEL_KEYS);
    assert_eq!(p.sliders.len(), 2);
    assert!(p.sliders.iter().all(|s| !s.vertical
        && s.previous.is_some()
        && s.next.is_some()
        && s.extent == values::AUDIO_SLIDER_EXTENT));
    assert_eq!(h.events, vec!["music store", "music restore"]);
    assert_eq!(p.sliders[0].position, 37);
    assert_eq!(g.links.len(), 7);
    assert_eq!(g.links.head, Some(PanelId::Frontend(6)));
    assert_eq!(p.background_visible, Some(1));
    for text in &p.labels[..2] {
        assert_eq!(text.text.background_color, resources().caption_color);
        assert_eq!(text.text.background, 1);
        assert!(
            text.text.colors[..text.text.group.count as usize]
                .iter()
                .all(|&v| v == values::SESSION_CAPTION_COLOR)
        );
    }
}
#[test]
fn show_and_apply_use_live_sliders_and_float_bits_then_hide_and_reset() {
    let (mut p, mut g, mut h) = ready();
    let slider = &*p.sliders[0] as *const _;
    h.music = 41;
    h.effects = 43;
    h.events.clear();
    p.show(&mut h).unwrap();
    assert_eq!(
        h.events,
        vec![
            "effects store",
            "effects restore",
            "music store",
            "music restore"
        ]
    );
    assert_eq!(h.factors, vec![43]);
    assert_eq!(p.owner.panel.block34d, 1);
    p.show(&mut h).unwrap();
    assert_eq!(h.events.len(), 4);
    p.apply_slider(&mut h, 1, 47).unwrap();
    assert_eq!(h.effects, 47);
    assert_eq!(p.sliders[1].position, 47);
    assert_eq!(h.factors.last(), Some(&47));
    p.reset().unwrap();
    assert_eq!(slider, &*p.sliders[0] as *const _);
    p.event(&mut h, &mut g, 12, 0, 0).unwrap();
    assert_eq!(p.owner.panel.block34d, 0);
    assert_eq!(h.targets, vec![PanelId::Frontend(values::AUDIO_BACK_PANEL)]);
    assert_eq!(g.selected, None);
}
#[test]
fn constructor_callback_failure_preserves_first_slider_and_stops_later_children() {
    let mut b = fixture::builder(6, &["MAIN"]);
    let mut p = AudioSettings::begin(&mut b).unwrap();
    let mut h = Peer {
        fail_music: true,
        ..Default::default()
    };
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
            .is_err()
    );
    assert_eq!(p.labels.len(), 3);
    assert_eq!(p.sliders.len(), 1);
    assert_eq!(p.sliders[0].position, resources().initial_music);
    assert!(!p.owner.layout_complete());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &mut h, &resources())
            .is_err()
    );
}
