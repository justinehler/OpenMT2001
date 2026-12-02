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
        regions: ["MAIN"; 23],
        captions: [7; 14],
        state_captions: [7; 2],
        caption_color: 0x7391abc3,
        checkbox_images: [271, 279],
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
    }
}
fn ready() -> (GameplaySettings, PointerGroup) {
    let mut b = fixture::builder(7, &["MAIN"]);
    let mut p = GameplaySettings::begin(&mut b, &resources()).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(7);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
#[derive(Default)]
struct Peer {
    options: [u8; 3],
    sensitivity: u32,
    events: Vec<&'static str>,
    cursor: Vec<bool>,
    targets: Vec<PanelId>,
    fail_sound: bool,
}
impl Host for Peer {
    fn sensitivity(&mut self) -> Result<u32, String> {
        Ok(self.sensitivity)
    }
    fn set_sensitivity(&mut self, v: u32) -> Result<(), String> {
        self.events.push("sensitivity");
        self.sensitivity = v;
        Ok(())
    }
    fn option(&mut self, i: usize) -> Result<u8, String> {
        Ok(self.options[i])
    }
    fn set_option(&mut self, i: usize, v: u8) -> Result<(), String> {
        self.events.push("option");
        self.options[i] = v;
        Ok(())
    }
    fn apply_cursor(&mut self, v: bool) -> Result<(), String> {
        self.events.push("cursor");
        self.cursor.push(v);
        Ok(())
    }
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("sound");
        if self.fail_sound {
            Err("authored click refusal".into())
        } else {
            Ok(())
        }
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
}
#[test]
fn retains_interleaved_labels_distinct_checkboxes_and_slider() {
    let (p, g) = ready();
    assert_eq!(p.owner.panel.children.len(), 19);
    assert_eq!(p.labels.len(), 14);
    assert_eq!(p.label_keys, values::GAMEPLAY_LABEL_KEYS);
    assert_eq!(p.toggles.len(), values::GAMEPLAY_ROWS);
    assert!(
        p.toggles
            .iter()
            .all(|t| t.on == 1 && t.images == Some(resources().checkbox_images))
    );
    assert!(p.slider.as_ref().unwrap().previous.is_some());
    assert_eq!(g.links.len(), 8);
    assert_eq!(g.links.head, Some(PanelId::Frontend(7)));
    for index in values::GAMEPLAY_HEADING_INDICES {
        let t = &p.labels[index].text;
        assert_eq!(t.background, 1);
        assert_eq!(t.background_color, resources().caption_color);
        assert!(
            t.colors[..t.group.count as usize]
                .iter()
                .all(|&v| v == values::SESSION_CAPTION_COLOR)
        );
    }
}
#[test]
fn show_checkbox_latch_cursor_slider_and_hide_retain_owners() {
    let (mut p, mut g) = ready();
    let mut f = fixture::fonts();
    let mut h = Peer {
        options: [0, 1, 3],
        sensitivity: 37,
        ..Default::default()
    };
    let toggle = &*p.toggles[0] as *const _;
    p.show(&mut f, &mut h).unwrap();
    assert_eq!(p.owner.panel.block34d, 1);
    assert_eq!(p.slider.as_ref().unwrap().position, 37);
    assert_eq!(p.toggles[2].on, 3);
    p.checkbox_phase(&mut f, &mut h, &mut g, 2, 4, 149).unwrap();
    assert_eq!(p.toggles[2].on, 0);
    assert_eq!(p.toggles[2].pulse, 1);
    assert_eq!(h.cursor, vec![false]);
    let n = h.events.len();
    p.checkbox_phase(&mut f, &mut h, &mut g, 2, 5, 151).unwrap();
    assert_eq!(h.events.len(), n);
    assert_eq!(p.toggles[2].previous_pulse, 1);
    p.checkbox_phase(&mut f, &mut h, &mut g, 2, 3, 0).unwrap();
    p.checkbox_phase(&mut f, &mut h, &mut g, 2, 4, 157).unwrap();
    assert_eq!(h.cursor, vec![false, true]);
    p.apply_slider(&mut h, 41).unwrap();
    assert_eq!(h.sensitivity, 41);
    p.reset().unwrap();
    assert_eq!(toggle, &*p.toggles[0] as *const _);
    p.event(&mut f, &mut h, &mut g, 12, 0, 0).unwrap();
    assert_eq!(
        h.targets,
        vec![PanelId::Frontend(values::GAMEPLAY_BACK_PANEL)]
    );
    assert_eq!(p.owner.panel.block34d, 0);
}
#[test]
fn failed_label_and_sound_keep_prefix_and_previous_state() {
    let mut b = fixture::builder(7, &["MAIN"]);
    let mut p = GameplaySettings::begin(&mut b, &resources()).unwrap();
    let mut r = resources();
    r.captions[6] = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert_eq!(p.labels.len(), 7);
    assert_eq!(p.toggles.len(), 2);
    assert!(p.slider.is_none());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources())
            .is_err()
    );
    let (mut p, mut g) = ready();
    let mut h = Peer {
        fail_sound: true,
        ..Default::default()
    };
    assert!(
        p.checkbox_phase(&mut fixture::fonts(), &mut h, &mut g, 0, 4, 163)
            .is_err()
    );
    assert_eq!(p.toggles[0].on, 1);
    assert_eq!(p.toggles[0].pulse, 0);
    assert!(h.cursor.is_empty());
}
