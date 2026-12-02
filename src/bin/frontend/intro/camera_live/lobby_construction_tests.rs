use super::super::super::frontend_controls::ScrollResources;
use super::super::{
    host_setup_construction as setup, session_browser_construction as browser, tests as fixture,
};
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
        regions: ["MAIN"; values::LOBBY_REGIONS],
        captions: [7; 7],
        empty: Vec::new(),
        arrow_images: [[ImageRef::Null; 4]; 2],
        action_captions: [7; 2],
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        placeholder: b"Vacant".to_vec(),
        height_sample: b"Z".to_vec(),
        status_ids: [7; 3],
        tick_title: 7,
    }
}
fn secondary() -> Secondary {
    let mut s = fixture::secondary();
    for index in 0..=3 {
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
    s.construct_host_setup(
        &mut fixture::fonts(),
        &setup::Resources {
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
        },
    )
    .unwrap();
    s
}
fn ready() -> Secondary {
    let mut s = secondary();
    s.construct_lobby(&mut fixture::fonts(), &resources())
        .unwrap();
    s
}
struct Peer {
    players: Vec<Player>,
    events: Vec<&'static str>,
    commands: Vec<Command>,
    messages: Vec<Vec<u8>>,
    fail_flush: bool,
    autostart: bool,
}
impl Default for Peer {
    fn default() -> Self {
        Self {
            players: (0..values::LOBBY_SLOTS)
                .map(|_| Player {
                    character: 17,
                    kind: 19,
                    name: b"Birch".to_vec(),
                    peer: 31,
                    difficulty: 43,
                })
                .collect(),
            events: Vec::new(),
            commands: Vec::new(),
            messages: Vec::new(),
            fail_flush: false,
            autostart: false,
        }
    }
}
impl Host for Peer {
    fn networked(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn is_host(&mut self) -> Result<bool, String> {
        Ok(true)
    }
    fn local(&mut self) -> Result<usize, String> {
        Ok(0)
    }
    fn network_type(&mut self) -> Result<u32, String> {
        Ok(0)
    }
    fn autostart(&mut self) -> Result<bool, String> {
        Ok(self.autostart)
    }
    fn clear_messages(&mut self) -> Result<(), String> {
        self.events.push("clear messages");
        Ok(())
    }
    fn message(&mut self, t: &[u8], r: usize) -> Result<(), String> {
        assert_eq!(r, 0);
        self.messages.push(t.to_vec());
        Ok(())
    }
    fn player(&mut self, r: usize) -> Result<Player, String> {
        Ok(self.players[r].clone())
    }
    fn write_player(&mut self, r: usize, v: PlayerWrite) -> Result<(), String> {
        let p = &mut self.players[r];
        if let Some(v) = v.character {
            p.character = v;
        }
        if let Some(v) = v.kind {
            p.kind = v;
        }
        if let Some(v) = v.name {
            p.name = v;
        }
        if let Some(v) = v.peer {
            p.peer = v;
        }
        Ok(())
    }
    fn copy_player(&mut self, to: usize, from: usize) -> Result<(), String> {
        self.players[to] = self.players[from].clone();
        Ok(())
    }
    fn clear_player(&mut self, r: usize) -> Result<(), String> {
        self.players[r] = Player {
            character: 0,
            kind: values::LOBBY_NO_PLAYER,
            name: Vec::new(),
            peer: 0,
            difficulty: 0,
        };
        Ok(())
    }
    fn profile_name(&mut self) -> Result<Vec<u8>, String> {
        Ok(b"Aster".to_vec())
    }
    fn character_name(&mut self, _: i32) -> Result<Vec<u8>, String> {
        Ok(b"Cedar".to_vec())
    }
    fn computer_name(&mut self, _: usize) -> Result<Vec<u8>, String> {
        Ok(b"Maple".to_vec())
    }
    fn send(&mut self, c: Command) -> Result<(), String> {
        self.commands.push(c);
        Ok(())
    }
    fn roster_peer(&mut self, _: usize, _: i32) -> Result<(), String> {
        Ok(())
    }
    fn session(&mut self, l: u16, u: u16) -> Result<(), String> {
        assert!(l <= u);
        self.events.push("session");
        Ok(())
    }
    fn scenario_title(&mut self) -> Result<Caption, String> {
        Ok(Caption::Bytes(b"Birch".to_vec()))
    }
    fn scenario_goal(&mut self, _: &mut Fonts) -> Result<Caption, String> {
        Ok(Caption::Bytes(b"Elm".to_vec()))
    }
    fn start_city(&mut self) -> Result<(), String> {
        self.events.push("start city");
        Ok(())
    }
    fn modal_visible(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn release_modal(&mut self) -> Result<(), String> {
        self.events.push("release modal");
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
    fn release_other_key(&mut self, _: WidgetId, _: &mut Fonts) -> Result<(), String> {
        self.events.push("release other");
        Ok(())
    }
    fn reset_players(&mut self) -> Result<(), String> {
        self.events.push("reset players");
        Ok(())
    }
    fn destroy_network(&mut self) -> Result<(), String> {
        self.events.push("destroy");
        Ok(())
    }
    fn disable_timer(&mut self) -> Result<(), String> {
        self.events.push("disable timer");
        Ok(())
    }
    fn hide_network_menu(&mut self) -> Result<(), String> {
        self.events.push("hide network");
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        assert_eq!(p, PanelId::Frontend(21));
        self.events.push("present");
        Ok(())
    }
    fn terminate_network(&mut self) -> Result<(), String> {
        self.events.push("terminate");
        Ok(())
    }
    fn search_media(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn find_media(&mut self) -> Result<(), String> {
        self.events.push("media");
        Ok(())
    }
    fn launch_clock(&mut self) -> Result<u32, String> {
        Ok(137)
    }
    fn set_launch_clock(&mut self, v: u32) -> Result<(), String> {
        assert_eq!(v, 137);
        self.events.push("clock");
        Ok(())
    }
    fn set_launch_ready(&mut self) -> Result<(), String> {
        self.events.push("launch ready");
        Ok(())
    }
    fn launch_seed_options(&mut self) -> Result<(i32, u32), String> {
        Ok((139, 149))
    }
    fn full_session_mask(&mut self) -> Result<(), String> {
        self.events.push("mask");
        Ok(())
    }
}
#[test]
fn retains_construction_prefix_and_birth_words() {
    let mut s = secondary();
    let at = registration::entries(Group::Secondary)
        .into_iter()
        .find(|e| e.id == PanelId::Frontend(3))
        .unwrap()
        .object;
    s.builder.cells.set_word(at + 0x2260, 173).unwrap();
    s.builder.cells.set_word(at + 0x2224, 179).unwrap();
    s.construct_lobby(&mut fixture::fonts(), &resources())
        .unwrap();
    let l = s.lobby().unwrap();
    assert_eq!(s.group.links.len(), 4);
    assert_eq!(s.group.links.head, Some(PanelId::Frontend(3)));
    assert_eq!(l.owner.panel.children.len(), 33);
    assert_eq!(l.actions.len(), 26);
    assert_eq!(l.inputs.len(), 7);
    assert_eq!(l.embedded.len(), values::LOBBY_TEXTS);
    assert_eq!(l.states[0], Some(179));
    assert_eq!(l.ticks, 173);
    assert!(l.embedded[..7].iter().all(|t| t.text.group.count == 1));
    assert!(l.embedded[10..].iter().all(|t| t.text.group.count == 0));
    assert_eq!(l.bounds[73], [0.; 4]);
    assert!(
        s.construct_lobby(&mut fixture::fonts(), &resources())
            .is_err()
    );
}
#[test]
fn show_update_event_and_hide_use_same_owners() {
    let mut s = ready();
    let mut f = fixture::fonts();
    let mut p = Peer::default();
    let r = runtime();
    let ptr = &*s.lobby().unwrap().inputs[6] as *const _;
    s.show_lobby(&mut f, &mut p, &r).unwrap();
    assert_eq!(p.events, vec!["clear messages", "flush"]);
    assert!(
        p.players
            .iter()
            .all(|p| p.difficulty == 43 && p.kind == values::LOBBY_NO_PLAYER)
    );
    assert_eq!(s.group.key_target, Some(s.lobby().unwrap().inputs[6].id));
    assert!(s.lobby().unwrap().actions[25].disabled());
    s.show_lobby(&mut f, &mut p, &r).unwrap();
    assert_eq!(p.events.len(), 2);
    s.lobby_update(
        &mut f,
        &mut p,
        &r,
        0,
        31,
        b"Aster".to_vec(),
        0,
        values::LOBBY_HUMAN,
        1,
    )
    .unwrap();
    s.lobby_update(
        &mut f,
        &mut p,
        &r,
        1,
        37,
        b"Birch".to_vec(),
        1,
        values::LOBBY_COMPUTER,
        1,
    )
    .unwrap();
    assert!(!s.lobby().unwrap().actions[25].disabled());
    assert_eq!(s.lobby().unwrap().inputs[0].node_disabled, 0);
    assert_eq!(s.lobby().unwrap().inputs[1].node_disabled, 1);
    s.lobby_event(&mut f, &mut p, &r, 12, 0).unwrap();
    assert!(matches!(
        p.commands.last(),
        Some(Command::Cycle { row: 0, step: -1 })
    ));
    s.lobby.as_mut().unwrap().inputs[6]
        .set_text(&mut f, b"Hazel", b"Z")
        .unwrap();
    s.lobby_event(&mut f, &mut p, &r, 22, 6).unwrap();
    assert_eq!(p.messages, vec![b"Hazel".to_vec()]);
    assert!(s.lobby().unwrap().inputs[6].buffer.is_empty());
    s.lobby_event(&mut f, &mut p, &r, 11, 0).unwrap();
    s.lobby.as_mut().unwrap().ticks = u32::MAX;
    s.lobby_event(&mut f, &mut p, &r, 1, 0).unwrap();
    assert_eq!(s.lobby().unwrap().ticks, 0);
    s.reset_lobby().unwrap();
    assert_eq!(ptr, &*s.lobby().unwrap().inputs[6] as *const _);
    s.hide_lobby(&mut f, &mut p, &r).unwrap();
    assert_eq!(s.group.key_target, None);
    assert_eq!(s.lobby().unwrap().owner.panel.requested, 0);
    assert_eq!(s.group.selected, None);
}
#[test]
fn failed_hide_retains_keyboard_and_selection() {
    let mut s = ready();
    let mut f = fixture::fonts();
    let mut p = Peer::default();
    let r = runtime();
    s.show_lobby(&mut f, &mut p, &r).unwrap();
    let key = s.group.key_target;
    s.group.selected = Some(super::super::super::super::group_dispatch::panel(
        PanelId::Frontend(3),
    ));
    p.autostart = true;
    p.fail_flush = true;
    assert!(s.hide_lobby(&mut f, &mut p, &r).is_err());
    assert!(s.failed());
    assert_eq!(s.group.key_target, key);
    assert_eq!(
        s.group.selected,
        Some(super::super::super::super::group_dispatch::panel(
            PanelId::Frontend(3)
        ))
    );
    assert!(s.lobby_event(&mut f, &mut p, &r, 1, 0).is_err());
}
#[test]
fn failed_last_action_retains_prefix_without_registration() {
    let mut s = secondary();
    let mut r = resources();
    r.action_captions[1] = u32::MAX;
    assert!(s.construct_lobby(&mut fixture::fonts(), &r).is_err());
    let l = s.lobby().unwrap();
    assert_eq!(l.actions.len(), 26);
    assert!(l.inputs.is_empty());
    assert_eq!(s.group.links.len(), 3);
    assert!(s.failed());
    assert!(
        s.construct_lobby(&mut fixture::fonts(), &resources())
            .is_err()
    );
}
#[test]
fn launch_routes_snapshot_before_hide_and_city() {
    let mut s = ready();
    let mut f = fixture::fonts();
    let mut p = Peer::default();
    let r = runtime();
    s.show_lobby(&mut f, &mut p, &r).unwrap();
    s.lobby_update(
        &mut f,
        &mut p,
        &r,
        0,
        31,
        b"Aster".to_vec(),
        0,
        values::LOBBY_HUMAN,
        1,
    )
    .unwrap();
    s.lobby_update(
        &mut f,
        &mut p,
        &r,
        1,
        37,
        b"Birch".to_vec(),
        1,
        values::LOBBY_COMPUTER,
        1,
    )
    .unwrap();
    p.autostart = true;
    s.lobby_event(&mut f, &mut p, &r, 12, 25).unwrap();
    assert!(matches!(
        p.commands.last(),
        Some(Command::Launch {
            clock: 137,
            seed: 139,
            options: 149
        })
    ));
    assert_eq!(p.events.last(), Some(&"start city"));
    assert_eq!(s.group.key_target, None);
    assert_eq!(s.lobby().unwrap().owner.panel.requested, 0);
}
