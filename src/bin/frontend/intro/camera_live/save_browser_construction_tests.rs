use super::super::super::super::visual_construction::ImageRef;
use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources() -> Resources<'static> {
    Resources {
        actions: std::array::from_fn(|i| ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [i as u8, 13, 17],
        }),
        regions: ["MAIN"; 16],
        captions: [7; 13],
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
    }
}
fn builder() -> Builder {
    let mut b = fixture::builder(11, &["MAIN"]);
    let model = b.resources.models.get_mut(&PanelId::Frontend(11)).unwrap();
    model.parts[0].indices = vec![0, 1, 2];
    for f in &mut model.frames {
        f[0] = [0., -20., 3.];
        f[1] = [320., -20., 3.];
        f[2] = [0., -220., 3.];
    }
    b
}
fn ready() -> (SaveBrowser, PointerGroup) {
    let mut b = builder();
    let mut p = SaveBrowser::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(11);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
#[derive(Default)]
struct Peer {
    events: Vec<&'static str>,
    saved: Vec<u8>,
    deleted: bool,
    restore: bool,
    targets: Vec<PanelId>,
    missing: bool,
}
impl Host for Peer {
    fn first_file(&mut self) -> Result<Search, String> {
        self.events.push("first");
        if self.deleted || self.missing {
            Ok(Search {
                handle: None,
                record: None,
            })
        } else {
            Ok(Search {
                handle: Some(17),
                record: Some(File {
                    name: b"Hazel.city".to_vec(),
                    written: 179,
                }),
            })
        }
    }
    fn next_file(&mut self, h: u64) -> Result<Option<File>, String> {
        assert_eq!(h, 17);
        self.events.push("next");
        Ok(None)
    }
    fn close_files(&mut self, h: Option<u64>) -> Result<(), String> {
        assert!(h.is_none() || h == Some(17));
        self.events.push("close");
        Ok(())
    }
    fn split_saved_filename(&mut self, n: &[u8]) -> Result<(), String> {
        assert_eq!(n, b"Hazel.city");
        self.events.push("split");
        self.saved = b"Hazel".to_vec();
        Ok(())
    }
    fn saved_filename(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.saved.clone())
    }
    fn prepare_timestamp(&mut self, f: &File) -> Result<(), String> {
        assert_eq!(f.written, 179);
        self.events.push("prepare time");
        Ok(())
    }
    fn timestamp(&mut self, _: &File) -> Result<Caption, String> {
        self.events.push("timestamp");
        Ok(Caption::Bytes(b"Elm".to_vec()))
    }
    fn read_metadata(&mut self, n: &[u8]) -> Result<bool, String> {
        assert_eq!(n, b"Hazel.city");
        self.events.push("metadata");
        Ok(true)
    }
    fn metadata(&mut self) -> Result<Metadata, String> {
        Ok(Metadata {
            level: 73,
            year: 137,
            cash: 139.,
        })
    }
    fn cash_caption(&mut self, c: f32) -> Result<Caption, String> {
        assert_eq!(c, 139.);
        Ok(Caption::Bytes(b"Cedar".to_vec()))
    }
    fn first_level(&mut self) -> Result<Option<Level>, String> {
        Ok(Some(Level {
            handle: 43,
            identifier: 73,
            title: Caption::Bytes(b"Aster".to_vec()),
            description: Caption::Bytes(b"Birch".to_vec()),
        }))
    }
    fn next_level(&mut self, h: u64) -> Result<Option<Level>, String> {
        assert_eq!(h, 43);
        Ok(None)
    }
    fn restore_city(&mut self, n: &[u8]) -> Result<bool, String> {
        assert_eq!(n, b"Hazel.city");
        self.events.push("restore");
        Ok(self.restore)
    }
    fn delete_file(&mut self, n: &[u8]) -> Result<(), String> {
        assert_eq!(n, b"Hazel.city");
        self.events.push("delete");
        self.deleted = true;
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
    fn confirm_delete(&mut self, n: &[u8]) -> Result<(), String> {
        assert_eq!(n, b"Hazel");
        self.events.push("confirm");
        Ok(())
    }
    fn release_prompt(&mut self) -> Result<(), String> {
        self.events.push("release");
        Ok(())
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        space: b"|".to_vec(),
    }
}
#[test]
fn constructs_actions_thirteen_texts_two_rect3_lists_and_indicators() {
    let (p, g) = ready();
    assert_eq!(p.owner.panel.children.len(), 20);
    assert_eq!(p.actions.len(), 3);
    assert_eq!(p.labels.len(), 13);
    assert_eq!(p.lists.len(), 2);
    assert_eq!(p.scrolls.len(), 2);
    assert_eq!(p.lists[0].source_key, values::SAVE_BROWSER_LIST_KEYS[0]);
    assert_eq!(p.lists[1].source_key, values::SAVE_BROWSER_LIST_KEYS[1]);
    assert_eq!(p.lists[0].selectable, 1);
    assert_eq!(p.lists[1].selectable, 0);
    assert_eq!(p.selected, Some(-1));
    assert_eq!(g.links.head, Some(PanelId::Frontend(11)));
    assert_eq!(g.links.len(), 12);
    assert_eq!(p.label_bounds[5], [0.; 4]);
    assert_eq!(p.value_bounds[5], [0.; 4]);
    assert!(p.labels.iter().all(|t| t.text.group.count == 1));
}
#[test]
fn show_enumerates_timestamp_column_and_selection_fills_same_values() {
    let (mut p, mut g) = ready();
    let mut h = Peer::default();
    let mut f = fixture::fonts();
    let r = runtime();
    let value = &**p.labels.get(2).unwrap() as *const _;
    p.show(&mut f, &mut h, &r).unwrap();
    assert_eq!(&h.events[..3], &["first", "next", "close"]);
    assert!(
        h.events
            .windows(3)
            .any(|e| e == ["prepare time", "split", "timestamp"])
    );
    assert!(p.actions[0].disabled());
    assert_eq!(p.lists[0].row_value(0).unwrap(), 0);
    assert_eq!(p.lists[0].secondary.text.group.count, 1);
    assert_eq!(
        p.lists[0].secondary.text.colors[0],
        values::FRONTEND_LINE_COLOR
    );
    assert_eq!(p.lists[0].secondary.text.blink_colors[0], 0);
    p.select_row(&mut f, &mut h, &r, 0).unwrap();
    assert_eq!(p.selected, Some(0));
    assert!(!p.actions[0].disabled());
    assert!(!p.actions[2].disabled());
    assert!(p.lists[1].primary.text.group.count > 0);
    assert_eq!(
        p.labels[values::SAVE_BROWSER_VALUE_INDICES[4]]
            .text
            .group
            .count,
        0
    );
    p.reset().unwrap();
    assert_eq!(value, &**p.labels.get(2).unwrap() as *const _);
    p.event(&mut f, &mut h, &mut g, &r, 12, 0, 0).unwrap();
    assert_eq!(p.owner.panel.requested, 1);
    h.restore = true;
    p.event(&mut f, &mut h, &mut g, &r, 12, 0, 0).unwrap();
    assert_eq!(p.owner.panel.requested, 0);
}
#[test]
fn delete_reply_releases_then_deletes_closes_rebuilds_and_disables() {
    let (mut p, mut g) = ready();
    let mut h = Peer::default();
    let mut f = fixture::fonts();
    let r = runtime();
    p.show(&mut f, &mut h, &r).unwrap();
    p.select_row(&mut f, &mut h, &r, 0).unwrap();
    p.event(&mut f, &mut h, &mut g, &r, 12, 2, 0).unwrap();
    assert_eq!(h.events.last(), Some(&"confirm"));
    let at = h.events.len();
    p.delete_reply(&mut f, &mut h, &r, 0).unwrap();
    assert_eq!(
        &h.events[at..at + 4],
        &["release", "first", "delete", "close"]
    );
    assert_eq!(p.selected, Some(-1));
    assert!(p.actions[0].disabled());
    assert!(p.actions[2].disabled());
    assert_eq!(p.lists[0].primary.text.group.count, 0);
}
#[test]
fn failure_keeps_child_prefix_and_failed_search_never_invents_filename() {
    let mut b = builder();
    let mut p = SaveBrowser::begin(&mut b).unwrap();
    let mut r = resources();
    r.captions[12] = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert_eq!(p.labels.len(), 13);
    assert!(p.lists.is_empty());
    assert_eq!(p.selected, None);
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources())
            .is_err()
    );
    let (mut p, _) = ready();
    let mut h = Peer {
        missing: true,
        ..Default::default()
    };
    assert!(
        p.refresh_details(&mut fixture::fonts(), &mut h, &runtime(), 0)
            .unwrap_err()
            .contains("unwritten")
    );
    assert_eq!(h.events, vec!["first", "close"]);
}

#[derive(Default)]
struct ConstructionPeer {
    events: Vec<&'static str>,
}
impl super::super::audio_settings_construction::Host for ConstructionPeer {
    fn music_volume(&mut self) -> Result<u32, String> {
        Ok(37)
    }
    fn effects_volume(&mut self) -> Result<u32, String> {
        Ok(43)
    }
    fn set_music_volume(&mut self, _: u32) -> Result<(), String> {
        self.events.push("music");
        Ok(())
    }
    fn set_effects_volume(&mut self, _: u32) -> Result<(), String> {
        self.events.push("effects");
        Ok(())
    }
    fn restore_music_level(&mut self, _: u32) -> Result<(), String> {
        self.events.push("restore music");
        Ok(())
    }
    fn restore_audio_factor(&mut self, _: f32) -> Result<(), String> {
        self.events.push("restore effects");
        Ok(())
    }
    fn present(&mut self, _: PanelId) -> Result<(), String> {
        self.events.push("audio present");
        Ok(())
    }
}
impl super::super::graphics_settings_construction::Host for ConstructionPeer {
    fn clip_mode(&mut self) -> Result<i32, String> {
        Ok(0)
    }
    fn set_clip_mode(&mut self, _: i32) -> Result<(), String> {
        self.events.push("clip");
        Ok(())
    }
    fn detail_mode(&mut self) -> Result<i32, String> {
        Ok(0)
    }
    fn set_detail_mode(&mut self, _: i32) -> Result<(), String> {
        self.events.push("detail");
        Ok(())
    }
    fn gamma(&mut self) -> Result<u32, String> {
        Ok(47)
    }
    fn set_gamma(&mut self, _: u32) -> Result<(), String> {
        self.events.push("gamma");
        Ok(())
    }
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("sound");
        Ok(())
    }
    fn present(&mut self, _: PanelId) -> Result<(), String> {
        self.events.push("graphics present");
        Ok(())
    }
}
#[test]
fn all_twelve_actual_secondary_constructors_register_one_contiguous_prefix() {
    use super::super::{
        audio_settings_construction as audio, front_hub_construction as hub,
        gameplay_settings_construction as gameplay, graphics_settings_construction as graphics,
        host_setup_construction as setup, lobby_construction as lobby,
        scenario_selector_construction as scenario, session_browser_construction as browser,
        settings_hub_construction as settings, tests as base, token_player_construction as token,
    };
    let mut s = base::secondary();
    let mut f = base::fonts();
    let mut h = ConstructionPeer::default();
    for model in s.builder.resources.models.values_mut() {
        model.parts[0].indices = vec![0, 1, 2];
        for frame in &mut model.frames {
            frame[0] = [0., -20., 3.];
            frame[1] = [320., -20., 3.];
            frame[2] = [0., -220., 3.];
        }
    }
    fn scroll() -> ScrollResources {
        ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        }
    }
    fn action() -> ActionResource<'static> {
        ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [11, 13, 17],
        }
    }
    assert!(s.construct_save_browser(&mut f, &resources()).is_err());
    assert_eq!(s.group.links.len(), 0);
    s.construct_resume(&mut f, &base::actions()).unwrap();
    s.construct_session_browser(
        &mut f,
        &browser::Resources {
            regions: ["MAIN"; values::SESSION_REGIONS],
            captions: [7; 8],
            action_captions: [7; 3],
            scroll: scroll(),
        },
    )
    .unwrap();
    s.construct_host_setup(
        &mut f,
        &setup::Resources {
            regions: ["MAIN"; values::HOST_SETUP_REGIONS],
            captions: [7; 7],
            literals: [Vec::new(), b"Elm".to_vec(), b"Oak".to_vec()],
            action_captions: [7; 2],
            spin_images: [[ImageRef::Null; 4]; 2],
            toggle_regions: ["MAIN"; 3],
            toggle_images: [271, 279],
            label_regions: ["MAIN"; 3],
            label_captions: [7; 3],
            cup_regions: ["MAIN"; 3],
            scroll: scroll(),
        },
    )
    .unwrap();
    s.construct_lobby(
        &mut f,
        &lobby::Resources {
            regions: ["MAIN"; values::LOBBY_REGIONS],
            captions: [7; 7],
            empty: Vec::new(),
            arrow_images: [[ImageRef::Null; 4]; 2],
            action_captions: [7; 2],
        },
    )
    .unwrap();
    s.construct_front_hub(
        &mut f,
        &hub::Resources {
            actions: std::array::from_fn(|_| action()),
            fingerprints: None,
        },
    )
    .unwrap();
    s.construct_settings_hub(
        &mut f,
        &settings::Resources {
            actions: std::array::from_fn(|_| action()),
            title_region: "MAIN",
            title_caption: 7,
        },
    )
    .unwrap();
    s.construct_audio_settings(
        &mut f,
        &mut h,
        &audio::Resources {
            action: action(),
            regions: ["MAIN"; 13],
            captions: [7; 8],
            caption_color: 0x7391abc3,
            scroll: scroll(),
            initial_music: 37,
        },
    )
    .unwrap();
    s.construct_gameplay_settings(
        &mut f,
        &gameplay::Resources {
            action: action(),
            regions: ["MAIN"; 23],
            captions: [7; 14],
            state_captions: [7; 2],
            caption_color: 0x7391abc3,
            checkbox_images: [271, 279],
            scroll: scroll(),
        },
    )
    .unwrap();
    s.construct_graphics_settings(
        &mut f,
        &mut h,
        &graphics::Resources {
            action: action(),
            regions: ["MAIN"; 24],
            captions: [7; 14],
            caption_color: 0x7391abc3,
            radio_images: [271, 279],
            scroll: scroll(),
        },
    )
    .unwrap();
    s.construct_scenario_selector(
        &mut f,
        &scenario::Resources {
            actions: std::array::from_fn(|_| action()),
            regions: ["MAIN"; 19],
            captions: [7; 8],
            caption_color: 0x7391abc3,
            radio_images: [271, 279],
            scroll: scroll(),
        },
    )
    .unwrap();
    s.construct_token_player(
        &mut f,
        &token::Resources {
            regions: ["MAIN"; values::TOKEN_PLAYER_REGIONS],
            captions: [7; 5],
            space: b"|".to_vec(),
            empty: Vec::new(),
            arrow_images: [[ImageRef::Null; 4]; 2],
            action_captions: [7; 2],
            initial_name: b"Vacant".to_vec(),
            height_sample: b"Z".to_vec(),
        },
    )
    .unwrap();
    s.construct_save_browser(&mut f, &resources()).unwrap();
    assert_eq!(s.group.links.len(), 12);
    assert_eq!(s.group.links.head, Some(PanelId::Frontend(11)));
    assert_eq!(s.group.links.tail, Some(PanelId::Frontend(0)));
    for index in 0..12 {
        assert_eq!(
            s.group.links.next(PanelId::Frontend(index)).unwrap(),
            index.checked_sub(1).map(PanelId::Frontend)
        );
    }
    assert!(s.resume().is_some());
    assert!(s.session_browser().is_some());
    assert!(s.host_setup().is_some());
    assert!(s.lobby().is_some());
    assert!(s.front_hub().is_some());
    assert!(s.settings_hub().is_some());
    assert!(s.audio_settings().is_some());
    assert!(s.gameplay_settings().is_some());
    assert!(s.graphics_settings().is_some());
    assert!(s.scenario_selector().is_some());
    assert!(s.token_player().is_some());
    assert!(s.save_browser().is_some());
    assert!(!s.failed());
    assert!(s.require_complete().is_err());
    assert_eq!(h.events, vec!["music", "restore music", "gamma"]);
    assert!(s.construct_save_browser(&mut f, &resources()).is_err());
}
