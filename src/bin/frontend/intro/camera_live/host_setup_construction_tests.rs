use super::super::session_browser_construction as browser;
use super::super::tests as fixture;
use super::*;
fn scroll() -> ScrollResources {
    ScrollResources {
        metric: [8, 10],
        arrow_metric: [7, 9],
        previous: [ImageRef::Null; 4],
        next: [ImageRef::Invalid; 4],
    }
}
fn resources() -> Resources<'static> {
    Resources {
        regions: ["MAIN"; values::HOST_SETUP_REGIONS],
        captions: [7; 7],
        literals: [Vec::new(), b"Elm".to_vec(), b"Oak".to_vec()],
        action_captions: [7; 2],
        spin_images: [[ImageRef::Null; 4]; 2],
        toggle_regions: ["MAIN"; 3],
        toggle_images: [421, 423],
        label_regions: ["MAIN"; 3],
        label_captions: [7; 3],
        cup_regions: ["MAIN"; 3],
        scroll: scroll(),
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        preferences: (0..values::HOST_SETUP_PREFERENCES)
            .map(|i| Preference {
                key: if i == 0 { 13 } else { 211 + i as u32 },
                label: 7,
                minimum: 11,
                maximum: 83,
                initial: 37,
                step: 5,
            })
            .collect(),
        space: b"|".to_vec(),
        counter: b"Elm".to_vec(),
        height_sample: b"Z".to_vec(),
        titles: [[7; 2]; 2],
        detail_title: 7,
        default_map: b"authored.map".to_vec(),
        map_directory: b"authored".to_vec(),
    }
}
fn secondary() -> Secondary {
    let mut s = fixture::secondary();
    for index in 0..=2 {
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(index))
            .unwrap();
        model.parts[0].indices = vec![0, 1, 2];
        for frame in &mut model.frames {
            frame[0] = [0., -20., 3.];
            frame[1] = [320., -20., 3.];
            frame[2] = [0., -220., 3.];
        }
    }
    s.construct_resume(&mut fixture::fonts(), &fixture::actions())
        .unwrap();
    s.construct_session_browser(
        &mut fixture::fonts(),
        &browser::Resources {
            regions: ["MAIN"; values::SESSION_REGIONS],
            captions: [7; 8],
            action_captions: [7; 3],
            scroll: scroll(),
        },
    )
    .unwrap();
    s
}
fn ready() -> Secondary {
    let mut s = secondary();
    s.construct_host_setup(&mut fixture::fonts(), &resources())
        .unwrap();
    s
}
fn level() -> Level {
    Level {
        handle: 17,
        identifier: 29,
        title: Caption::Bytes(b"Aster".to_vec()),
        description: Caption::Bytes(b"Cedar".to_vec()),
        objective: 13,
    }
}
#[derive(Default)]
struct Host {
    events: Vec<&'static str>,
    difficulties: Vec<u32>,
    parameter: Option<f32>,
    fail_flush: bool,
}
impl super::Host for Host {
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("tone");
        Ok(())
    }
    fn flush_keyboard(&mut self) -> Result<(), String> {
        self.events.push("flush");
        if self.fail_flush {
            Err("authored flush refusal".into())
        } else {
            Ok(())
        }
    }
    fn release_other_key(
        &mut self,
        _id: super::super::super::super::ui_graph::WidgetId,
        _fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.events.push("other key");
        Ok(())
    }
    fn input_name(&mut self) -> Result<(Vec<u8>, bool), String> {
        self.events.push("name");
        Ok((b"Aster".to_vec(), false))
    }
    fn first_level(&mut self) -> Result<Option<Level>, String> {
        self.events.push("first level");
        Ok(Some(level()))
    }
    fn next_level(&mut self, _handle: u64) -> Result<Option<Level>, String> {
        self.events.push("next level");
        Ok(None)
    }
    fn select_level(&mut self, id: u32) -> Result<(), String> {
        assert_eq!(id, 29);
        self.events.push("select level");
        Ok(())
    }
    fn current_level(&mut self) -> Result<Option<Level>, String> {
        self.events.push("current level");
        Ok(Some(level()))
    }
    fn mode(&mut self) -> Result<u32, String> {
        self.events.push("mode");
        Ok(0)
    }
    fn apply_difficulty(&mut self, value: u32) -> Result<(), String> {
        self.events.push("difficulty");
        self.difficulties.push(value);
        Ok(())
    }
    fn first_map(&mut self, directory: &[u8]) -> Result<Option<MapFile>, String> {
        assert_eq!(directory, b"authored");
        self.events.push("first map");
        Ok(Some(MapFile {
            name: b"authored.map".to_vec(),
            title: Caption::Bytes(b"Birch".to_vec()),
        }))
    }
    fn next_map(&mut self) -> Result<Option<MapFile>, String> {
        self.events.push("next map");
        Ok(None)
    }
    fn finish_maps(&mut self) -> Result<(), String> {
        self.events.push("finish maps");
        Ok(())
    }
    fn adopt_map(&mut self, name: &[u8]) -> Result<(), String> {
        assert_eq!(name, b"authored.map");
        self.events.push("adopt map");
        Ok(())
    }
    fn default_map_missing(&mut self) -> Result<(), String> {
        self.events.push("missing default");
        Ok(())
    }
    fn money_text(&mut self, value: i32) -> Result<Vec<u8>, String> {
        self.events.push("money");
        Ok(value.to_string().into_bytes())
    }
    fn input_changed(&mut self, text: &[u8]) -> Result<(), String> {
        assert_eq!(text, b"Aster");
        self.events.push("input");
        Ok(())
    }
    fn set_parameter(&mut self, value: f32) -> Result<(), String> {
        self.events.push("parameter");
        self.parameter = Some(value);
        Ok(())
    }
    fn enable_network(&mut self) -> Result<(), String> {
        self.events.push("enable network");
        Ok(())
    }
    fn create_host(&mut self, name: &[u8]) -> Result<(), String> {
        assert_eq!(name, b"Aster");
        self.events.push("create host");
        Ok(())
    }
    fn connect_participant(&mut self) -> Result<(), String> {
        self.events.push("connect");
        Ok(())
    }
    fn enable_timer(&mut self) -> Result<(), String> {
        self.events.push("timer");
        Ok(())
    }
    fn present(&mut self, panel: PanelId) -> Result<(), String> {
        assert!(matches!(panel, PanelId::Frontend(1) | PanelId::Frontend(3)));
        self.events.push("present");
        Ok(())
    }
    fn update_lobby(&mut self) -> Result<(), String> {
        self.events.push("lobby");
        Ok(())
    }
    fn save_setup(&mut self, name: &[u8], first: u32, second: u32) -> Result<(), String> {
        assert_eq!(name, b"Aster");
        assert_eq!((first, second), (0, 0));
        self.events.push("save setup");
        Ok(())
    }
}
#[test]
fn host_setup_retains_nineteen_children_and_exact_third_registration() {
    let mut s = ready();
    let p = s.host_setup().unwrap();
    assert_eq!(p.owner.panel.children.len(), 19);
    assert_eq!(p.actions.len(), 6);
    assert_eq!(p.lists.len(), 3);
    assert_eq!(p.scrolls.len(), 3);
    assert_eq!(p.labels.len(), 3);
    assert_eq!(p.toggles.len(), 3);
    assert_eq!(p.embedded.len(), values::HOST_SETUP_TEXTS);
    for (index, peers) in values::HOST_SETUP_TOGGLE_PEERS.iter().enumerate() {
        assert_eq!(p.toggles[index].peers, peers.map(|i| Some(p.toggles[i].id)));
    }
    for (list, scroll) in p.lists.iter().zip(&p.scrolls) {
        assert_eq!(list.indicator, Some(scroll.id));
        assert_eq!(scroll.attached, Some(list.id));
    }
    assert_eq!(p.map_files[0][0], None);
    assert_eq!(
        p.input.as_ref().unwrap().max_length,
        values::HOST_SETUP_INPUT_LIMIT
    );
    assert_eq!(s.group.links.head, Some(PanelId::Frontend(2)));
    assert_eq!(s.group.links.len(), 3);
    assert!(s.require_complete().is_err());
    assert!(
        s.construct_host_setup(&mut fixture::fonts(), &resources())
            .is_err()
    );
}
#[test]
fn host_setup_show_populates_same_lists_and_routes_network_effects_in_order() {
    let mut s = ready();
    let mut fonts = fixture::fonts();
    let mut host = Host::default();
    let r = runtime();
    let list = &**s.host_setup().unwrap().lists.first().unwrap() as *const SelectableList;
    s.show_host_setup(&mut fonts, &mut host, &r).unwrap();
    let p = s.host_setup().unwrap();
    assert_eq!(p.selected_map, Some(0));
    assert_eq!(p.selected_value, Some(37));
    assert_eq!(p.map_count, Some(1));
    assert_eq!(p.map_files[0][255], None);
    assert_eq!(p.map_files[1][0], Some(0));
    assert!(!p.actions[0].disabled());
    assert_eq!(p.lists[0].row_value(0).unwrap(), 29);
    assert_eq!(host.events.iter().filter(|&&e| e == "adopt map").count(), 3);
    let count = host.events.len();
    s.show_host_setup(&mut fonts, &mut host, &r).unwrap();
    assert_eq!(host.events.len(), count);
    s.host_setup_event(&mut fonts, &mut host, &r, 12, 3, 0)
        .unwrap();
    assert_eq!(s.host_setup().unwrap().selected_value, Some(42));
    s.host_setup_toggle_event(&mut host, 1, 2, 0).unwrap();
    s.host_setup_toggle_event(&mut host, 1, 4, 0).unwrap();
    assert_eq!(
        s.host_setup()
            .unwrap()
            .toggles
            .iter()
            .map(|t| t.active)
            .collect::<Vec<_>>(),
        [0, 1, 0]
    );
    assert_eq!(host.difficulties.last(), Some(&1));
    s.host_setup_event(&mut fonts, &mut host, &r, 12, 0, 0)
        .unwrap();
    assert_eq!(
        &host.events[host.events.len() - 10..],
        [
            "input",
            "parameter",
            "mode",
            "enable network",
            "create host",
            "connect",
            "timer",
            "present",
            "lobby",
            "save setup"
        ]
    );
    assert_eq!(host.parameter, Some(42.));
    assert_eq!(
        list,
        &**s.host_setup().unwrap().lists.first().unwrap() as *const SelectableList
    );
    s.reset_host_setup().unwrap();
}
#[test]
fn host_setup_late_caption_failure_retains_real_controls_and_blocks_replay() {
    let mut s = secondary();
    let mut r = resources();
    r.captions[6] = u32::MAX;
    assert!(s.construct_host_setup(&mut fixture::fonts(), &r).is_err());
    let p = s.host_setup().unwrap();
    assert_eq!(p.owner.panel.children.len(), 17);
    assert_eq!(p.lists.len(), 2);
    assert_eq!(p.toggles.len(), 3);
    assert_eq!(p.labels.len(), 3);
    assert_eq!(s.group.links.len(), 2);
    assert!(s.failed());
    assert!(
        s.construct_host_setup(&mut fixture::fonts(), &resources())
            .is_err()
    );
}
#[test]
fn host_setup_hide_releases_keyboard_before_selection_cleanup_and_retains_failure() {
    let mut s = ready();
    let mut fonts = fixture::fonts();
    let mut host = Host::default();
    s.show_host_setup(&mut fonts, &mut host, &runtime())
        .unwrap();
    let input = s.host_setup.as_mut().unwrap().input.as_mut().unwrap();
    input.focus();
    s.group.key_target = Some(input.id);
    let selected = s.host_setup().unwrap().owner.panel.children[0];
    s.group.selected = Some(selected);
    host.fail_flush = true;
    assert!(s.hide_host_setup(&mut fonts, &mut host).is_err());
    assert!(s.failed());
    assert!(s.group.key_target.is_some());
    assert_eq!(s.group.selected, Some(selected));
    assert_eq!(s.host_setup().unwrap().owner.panel.requested, 0);
    assert_eq!(s.host_setup().unwrap().owner.panel.moving, 1);
    assert!(s.hide_host_setup(&mut fonts, &mut host).is_err());
}
