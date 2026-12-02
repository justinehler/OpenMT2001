use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources() -> Resources<'static> {
    Resources {
        regions: ["MAIN"; values::TOKEN_PLAYER_REGIONS],
        captions: [7; 5],
        space: b"|".to_vec(),
        empty: Vec::new(),
        arrow_images: [[ImageRef::Null; 4]; 2],
        action_captions: [7; 2],
        initial_name: b"Vacant".to_vec(),
        height_sample: b"Z".to_vec(),
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        title: 7,
        empty_slot: b"Unused".to_vec(),
        height_sample: b"Z".to_vec(),
        difficulty_captions: [7; 3],
    }
}
fn builder() -> Builder {
    let mut b = fixture::builder(10, &["MAIN"]);
    let model = b.resources.models.get_mut(&PanelId::Frontend(10)).unwrap();
    model.parts[0].indices = vec![0, 1, 2];
    for f in &mut model.frames {
        f[0] = [0., -20., 3.];
        f[1] = [320., -20., 3.];
        f[2] = [0., -220., 3.];
    }
    b
}
fn ready() -> (TokenPlayer, PointerGroup) {
    let mut b = builder();
    let mut p = TokenPlayer::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(10);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
struct Peer {
    players: Vec<Player>,
    events: Vec<&'static str>,
    selected: i32,
    custom: bool,
    script_ok: bool,
    targets: Vec<PanelId>,
    autostart: bool,
}
impl Default for Peer {
    fn default() -> Self {
        Self {
            players: (0..values::TOKEN_PLAYER_SLOTS)
                .map(|_| Player {
                    character: 17,
                    kind: 19,
                    name: b"Elm".to_vec(),
                })
                .collect(),
            events: Vec::new(),
            selected: 0,
            custom: false,
            script_ok: true,
            targets: Vec::new(),
            autostart: false,
        }
    }
}
impl Host for Peer {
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
        Ok(())
    }
    fn profile_name(&mut self) -> Result<Vec<u8>, String> {
        Ok(b"Hazel".to_vec())
    }
    fn human_name(&mut self, _: usize) -> Result<Vec<u8>, String> {
        Ok(b"Aster".to_vec())
    }
    fn character_name(&mut self, _: i32) -> Result<Vec<u8>, String> {
        Ok(b"Birch".to_vec())
    }
    fn character_information(&mut self, c: i32) -> Result<(Caption, Caption), String> {
        assert!(c >= 0 && c < values::TOKEN_PLAYER_CHARACTER_DOMAIN);
        Ok((
            Caption::Bytes(b"Cedar".to_vec()),
            Caption::Bytes(b"Maple".to_vec()),
        ))
    }
    fn level(&mut self) -> Result<Option<Level>, String> {
        Ok(Some(Level {
            handle: 43,
            custom: self.custom,
            title: Caption::Bytes(b"Oak".to_vec()),
        }))
    }
    fn load_script(
        &mut self,
        l: &Level,
        required: bool,
        s: &mut TokenPlayer,
        f: &mut Fonts,
        r: &RuntimeResources,
    ) -> Result<bool, String> {
        assert_eq!(l.handle, 43);
        self.events.push(if required {
            "required script"
        } else {
            "optional script"
        });
        if self.script_ok {
            s.assign_player(f, self, r, 1, 1, 0)?;
        }
        Ok(self.script_ok)
    }
    fn selected_character(&mut self) -> Result<i32, String> {
        Ok(self.selected)
    }
    fn set_selected_character(&mut self, v: i32) -> Result<(), String> {
        self.selected = v;
        Ok(())
    }
    fn mode(&mut self) -> Result<u32, String> {
        Ok(0)
    }
    fn apply_difficulty(&mut self, _: usize) -> Result<(), String> {
        self.events.push("difficulty");
        Ok(())
    }
    fn difficulty(&mut self) -> Result<u32, String> {
        Ok(1)
    }
    fn media_search(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn find_media(&mut self) -> Result<(), String> {
        self.events.push("media");
        Ok(())
    }
    fn start_city(&mut self) -> Result<(), String> {
        self.events.push("start city");
        Ok(())
    }
    fn reset_players(&mut self) -> Result<(), String> {
        self.events.push("reset players");
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
    fn autostart(&mut self) -> Result<bool, String> {
        Ok(self.autostart)
    }
    fn pointer(&mut self) -> Result<[f32; 2], String> {
        Ok([37., 41.])
    }
}
#[test]
fn retains_fifteen_embedded_texts_six_inputs_and_source_birth() {
    let mut b = builder();
    let at = registration::entries(Group::Secondary)
        .into_iter()
        .find(|e| e.id == PanelId::Frontend(10))
        .unwrap()
        .object;
    b.cells.set_word(at + 0x22a4, 173).unwrap();
    let mut p = TokenPlayer::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(10);
    p.owner.register_in_group(&mut g).unwrap();
    assert_eq!(p.phase, 173);
    assert_eq!(p.owner.panel.children.len(), 10);
    assert_eq!(p.actions.len(), 4);
    assert_eq!(p.inputs.len(), values::TOKEN_PLAYER_SLOTS);
    assert_eq!(p.embedded.len(), values::TOKEN_PLAYER_TEXTS);
    assert_eq!(g.links.len(), 11);
    assert_eq!(g.links.head, Some(PanelId::Frontend(10)));
    assert!(p.inputs.iter().all(|i| i.buffer == resources().initial_name
        && i.node_disabled == 1
        && i.max_width == values::TOKEN_PLAYER_INPUT_WIDTH
        && i.max_length == values::TOKEN_PLAYER_INPUT_LIMIT));
    assert_eq!(p.bounds[10], [0.; 4]);
    assert_eq!(p.embedded[8].text.gap, values::TOKEN_PLAYER_INFORMATION_GAP);
}
#[test]
fn script_callbacks_and_duplicate_resolution_reuse_actual_input_owners() {
    let (mut p, mut g) = ready();
    let mut h = Peer::default();
    let mut f = fixture::fonts();
    let r = runtime();
    let input = &*p.inputs[0] as *const _;
    p.show(&mut f, &mut h, &mut g, &r).unwrap();
    assert_eq!(h.events, vec!["required script"]);
    assert_eq!(h.players[0].character, 0);
    assert_eq!(h.players[1].character, 1);
    assert_eq!(p.inputs[0].buffer, b"Hazel");
    assert_eq!(p.inputs[1].buffer, b"Birch");
    assert_eq!(p.modes[0], 0);
    assert_eq!(p.modes[1], 1);
    assert_eq!(p.modes[2], 2);
    assert_eq!(p.embedded[3].text.group.count, 1);
    p.event(&mut f, &mut h, &mut g, &r, 12, 1).unwrap();
    assert_eq!(h.selected, h.players[0].character);
    assert_ne!(h.players[0].character, h.players[1].character);
    p.event(&mut f, &mut h, &mut g, &r, 11, 0).unwrap();
    p.phase = u32::MAX;
    p.event(&mut f, &mut h, &mut g, &r, 1, 0).unwrap();
    assert_eq!(p.phase, 0);
    p.reset().unwrap();
    assert_eq!(input, &*p.inputs[0] as *const _);
    p.event(&mut f, &mut h, &mut g, &r, 12, 3).unwrap();
    assert_eq!(h.events.last(), Some(&"start city"));
    assert_eq!(p.owner.panel.requested, 0);
}
#[test]
fn custom_script_fallback_can_submit_during_same_show() {
    let (mut p, mut g) = ready();
    let mut h = Peer {
        custom: true,
        script_ok: false,
        ..Default::default()
    };
    p.show(&mut fixture::fonts(), &mut h, &mut g, &runtime())
        .unwrap();
    assert_eq!(h.events, vec!["optional script", "start city"]);
    assert_eq!(p.owner.panel.requested, 0);
    assert_eq!(h.players[0].kind, 0);
    assert_eq!(h.players[0].character, 0);
}
#[test]
fn construction_failure_retains_partial_actions_and_unborn_chat_input_refuses() {
    let mut b = builder();
    let mut p = TokenPlayer::begin(&mut b).unwrap();
    let mut r = resources();
    r.action_captions[1] = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert_eq!(p.actions.len(), 4);
    assert!(p.inputs.is_empty());
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources())
            .is_err()
    );
    let (mut p, mut g) = ready();
    assert!(
        p.event(
            &mut fixture::fonts(),
            &mut Peer::default(),
            &mut g,
            &runtime(),
            22,
            values::TOKEN_PLAYER_SLOTS as u32
        )
        .unwrap_err()
        .contains("seventh input")
    );
    assert_eq!(p.inputs.len(), values::TOKEN_PLAYER_SLOTS);
}
