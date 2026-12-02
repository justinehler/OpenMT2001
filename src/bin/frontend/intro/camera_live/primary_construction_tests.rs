use super::super::super::case_zero_text::fixtures as test_support;
use super::super::tests as primitive;
use super::*;

pub(super) fn catalog() -> (Arc<ConstructionData>, Vec<CpuModel>) {
    let mut data = (*primitive::data()).clone();
    let mut models = Vec::new();
    for entry in registration::PRIMARY {
        if let registration::Descriptor::Model(ordinal) = entry.descriptor {
            let path = format!("invented/panel-{ordinal}.tm");
            data.models.primary[ordinal as usize] = path.as_bytes().to_vec();
            let mut model = primitive::model(2);
            model.source.panel = entry.id;
            model.source.path = path;
            if entry.id == PanelId::OtherPrimary(1) {
                crate::market_share_panel::Layout::resolve(|name| {
                    let mut record = [0; 35];
                    record[..name.len()].copy_from_slice(name.as_bytes());
                    record[33] = 1;
                    model.records35.push(record);
                    Ok([7., 11., 87., 55.])
                })
                .unwrap();
            }
            if entry.id == PanelId::OtherPrimary(2) {
                crate::event_list::construction_labels(|name| {
                    let mut record = [0; 35];
                    record[..name.len()].copy_from_slice(name.as_bytes());
                    record[33] = 1;
                    model.records35.push(record);
                    Ok([3., 8., 93., 47.])
                })
                .unwrap();
            }
            if entry.id == PanelId::OtherPrimary(3) {
                crate::chat_panel::Layout::resolve(|name| {
                    let mut record = [0; 35];
                    record[..name.len()].copy_from_slice(name.as_bytes());
                    record[33] = 1;
                    model.records35.push(record);
                    Ok([1., 4., 91., 44.])
                })
                .unwrap();
            }
            if entry.id == PanelId::OtherPrimary(7) {
                for name in [
                    "CARD_TITLE_AREA",
                    "CARD_MAIN_INFO",
                    "CARD_KEEP_BUTTON",
                    "CARD_OK_BUTTON",
                    "CARD_DISCARD_BUTTON",
                ] {
                    let mut record = [0; 35];
                    record[..name.len()].copy_from_slice(name.as_bytes());
                    record[33] = 1;
                    model.records35.push(record);
                }
            }
            if entry.id == PanelId::OtherPrimary(9) {
                for name in [
                    "PROMPT_MAIN_BACKING",
                    "PROMPT_TITLE_AREA",
                    "PROMPT_PORTRAIT",
                ] {
                    let mut record = [0; 35];
                    record[..name.len()].copy_from_slice(name.as_bytes());
                    record[33] = 1;
                    model.records35.push(record);
                }
            }
            models.push(model);
        }
    }
    (Arc::new(data), models)
}
pub(super) fn input() -> ReportInputs {
    let mut input = ReportInputs {
        buildings: std::array::from_fn(|_| ui_graph::Building {
            active: 0,
            owner_color: None,
        }),
        properties: std::array::from_fn(|_| ui_graph::Property {
            active: 0,
            excluded: 0,
            title: i32::MAX,
        }),
        titles: vec![6, 9, 12],
    };
    input.properties[2] = ui_graph::Property {
        active: 1,
        excluded: 0,
        title: 1,
    };
    input.properties[7] = ui_graph::Property {
        active: 1,
        excluded: 0,
        title: 2,
    };
    input.buildings[3] = ui_graph::Building {
        active: 1,
        owner_color: Some(0x11223344),
    };
    input.buildings[4] = ui_graph::Building {
        active: 1,
        owner_color: None,
    };
    input
}
pub(super) fn primary() -> Primary {
    let (data, models) = catalog();
    Primary::new(data, models).unwrap()
}
#[test]
fn descriptors_precede_layout_and_registration_with_owned_text_children() {
    let mut p = primary();
    let mut fonts = test_support::fonts();
    p.construct_world(&input(), [0xabcdef; 600], &mut fonts)
        .unwrap();
    assert_eq!(p.phase(), Phase::AwaitingVoting);
    let expected = std::iter::once(Event::Group)
        .chain((0..16).map(Event::Descriptor))
        .chain([
            Event::WorldConstructor,
            Event::Bind,
            Event::DescriptorReset,
            Event::Label(0),
            Event::Label(1),
            Event::LayoutReturned,
            Event::Bound,
            Event::Registered,
            Event::Count,
        ])
        .collect::<Vec<_>>();
    assert_eq!(p.events(), expected);
    let world = p.world().unwrap();
    assert!(world.descriptor.reference.is_none());
    assert_eq!(world.panel.independent, 1);
    assert_eq!(
        (
            world.panel.requested,
            world.panel.moving,
            world.panel.frame_count
        ),
        (0, 0, 1)
    );
    assert_eq!(
        world.panel.children,
        world.labels.iter().map(|l| l.id).collect::<Vec<_>>()
    );
    assert_eq!(
        world
            .labels
            .iter()
            .map(|l| l.row.category)
            .collect::<Vec<_>>(),
        [2, 7]
    );
    for label in &world.labels {
        assert_eq!(label.text.font, 0);
        assert_eq!(label.text.group.count, 1);
        assert_eq!(label.text.group.row(0).unwrap(), [1]);
        assert!(label.x.iter().all(Option::is_none));
    }
    assert_eq!(p.group().unwrap().links.head, Some(PanelId::D));
    assert_eq!(p.group().unwrap().links.tail, Some(PanelId::D));
    assert_eq!(p.group().unwrap().links.len(), 1);
    assert_eq!(p.builder.cells.word(D + 0x37c).unwrap(), 0); // no fake modern pointer
    assert_eq!(
        p.builder.panels[&D].descriptor,
        Some(DescriptorIdentity::EmbeddedD)
    );
    assert!(p.require_complete().is_err());
    let events = p.events().to_vec();
    assert!(p.construct_world(&input(), [0; 600], &mut fonts).is_err());
    assert_eq!(p.events(), events);
}
#[test]
fn visibility_reuses_children_and_orders_show_before_message_and_hide_cleanup() {
    let mut p = primary();
    let mut fonts = test_support::fonts();
    let input = input();
    p.construct_world(&input, [0xabcdef; 600], &mut fonts)
        .unwrap();
    let owners: Vec<_> = p
        .world()
        .unwrap()
        .labels
        .iter()
        .map(|l| &**l as *const Label)
        .collect();
    p.phase11_world(0).unwrap();
    assert_eq!(p.world().unwrap().messages, 0);
    p.show_world(&input, &mut fonts, 0).unwrap();
    assert_eq!(
        &p.events()[p.events().len() - 2..],
        [Event::Show, Event::Message]
    );
    assert_eq!(p.world().unwrap().colors[3], 0x11223344);
    assert_eq!(p.world().unwrap().colors[4], values::WORLD_UNOWNED_COLOR);
    assert_eq!(p.world().unwrap().colors[5], 0xabcdef);
    p.show_world(&input, &mut fonts, 0).unwrap();
    assert_eq!(p.world().unwrap().messages, 1);
    p.group.as_mut().unwrap().selected = Some(p.world().unwrap().labels[0].id);
    p.hide_world(&input).unwrap();
    assert_eq!(p.world().unwrap().colors[3], values::WORLD_CLEAR_COLOR);
    assert_eq!(p.world().unwrap().colors[5], 0xabcdef);
    assert_eq!(p.group().unwrap().selected, None);
    p.show_world(&input, &mut fonts, 0).unwrap();
    assert_eq!(p.world().unwrap().messages, 2);
    assert_eq!(
        owners,
        p.world()
            .unwrap()
            .labels
            .iter()
            .map(|l| &**l as *const Label)
            .collect::<Vec<_>>()
    );
}
#[test]
fn incomplete_or_duplicate_catalog_is_rejected() {
    let (data, mut models) = catalog();
    models.pop();
    assert!(
        Primary::new(data, models)
            .err()
            .unwrap()
            .contains("complete")
    );
    let (data, mut models) = catalog();
    let mut duplicate = primitive::model(2);
    duplicate.source.path = models[0].source.path.clone();
    duplicate.source.panel = models[0].source.panel;
    models.push(duplicate);
    assert!(Primary::new(data, models).err().unwrap().contains("unique"));
}
#[test]
fn failed_text_layout_retains_child_and_never_registers_or_replays() {
    let mut p = primary();
    let mut input = input();
    input.titles[1] = u32::MAX - 1;
    let mut fonts = test_support::fonts();
    assert!(p.construct_world(&input, [0; 600], &mut fonts).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.world().unwrap().labels.len(), 1);
    assert!(p.group().is_none());
    assert!(!p.events().contains(&Event::Registered));
    assert!(p.construct_world(&input, [0; 600], &mut fonts).is_err());
    assert!(p.show_world(&input, &mut fonts, 0).is_err());
}
#[test]
fn refresh_cannot_invent_new_label_owners() {
    let mut p = primary();
    let mut input = input();
    let mut fonts = test_support::fonts();
    p.construct_world(&input, [0; 600], &mut fonts).unwrap();
    input.properties[8] = ui_graph::Property {
        active: 1,
        excluded: 0,
        title: 0,
    };
    assert!(
        p.show_world(&input, &mut fonts, 0)
            .unwrap_err()
            .contains("owners")
    );
    assert_eq!(p.world().unwrap().panel.requested, 0);
}

#[test]
fn refresh_retains_row_identity_and_capacity_while_reset_preserves_message_counter() {
    let mut p = primary();
    let mut fonts = test_support::fonts();
    let mut input = input();
    p.construct_world(&input, [0x123456; 600], &mut fonts)
        .unwrap();
    input.properties[2].title = 0;
    input.properties[7].active = 0;
    p.show_world(&input, &mut fonts, 1).unwrap();
    assert_eq!(p.world().unwrap().row_count, 1);
    assert_eq!(p.world().unwrap().labels.len(), 2);
    assert_eq!(p.world().unwrap().labels[0].row.title, 1);
    assert_eq!(p.world().unwrap().messages, 0);
    p.phase11_world(0).unwrap();
    p.reset_world().unwrap();
    assert_eq!(p.world().unwrap().messages, 1);
    assert_eq!(
        (p.world().unwrap().mode, p.world().unwrap().show_rows),
        (0, 1)
    );
    assert_eq!(p.world().unwrap().colors[3], 0x11223344);
}
#[test]
fn failed_refresh_keeps_reached_effects_and_refuses_callback_replay() {
    let mut p = primary();
    let mut fonts = test_support::fonts();
    let mut input = input();
    p.construct_world(&input, [0; 600], &mut fonts).unwrap();
    input.titles[1] = u32::MAX - 1;
    assert!(p.show_world(&input, &mut fonts, 0).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.world().unwrap().panel.requested, 1);
    assert_eq!(p.world().unwrap().messages, 0);
    assert_eq!(p.world().unwrap().colors[3], 0x11223344);
    assert!(p.show_world(&input, &mut fonts, 0).is_err());
}

pub(super) fn panel_fonts() -> Fonts {
    let mut fonts = test_support::fonts();
    for id in 1..4 {
        fonts.fonts.insert(id, fonts.fonts[&0].clone());
    }
    fonts
}
fn voting_primary() -> (Primary, Fonts) {
    let mut p = primary();
    let mut fonts = panel_fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    p.construct_voting(
        &mut fonts,
        [super::super::super::visual_construction::ImageRef::Null; 4],
    )
    .unwrap();
    (p, fonts)
}
#[test]
fn voting_constructs_in_order_and_retains_distinct_children_at_second_slot() {
    use typed_panel::ConstructionEvent as E;
    let (mut p, mut fonts) = voting_primary();
    assert_eq!(p.phase(), Phase::AwaitingEventList);
    let v = p.voting().unwrap();
    assert_eq!(
        v.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::OtherPrimary(1))
    );
    assert_eq!(
        v.owner.events,
        std::iter::once(E::Bound)
            .chain((0..15).map(E::Child))
            .chain([E::LayoutReturned, E::Registered])
            .collect::<Vec<_>>()
    );
    assert!(!v.button.as_ref().unwrap().scalars.contains_key(&0x2f4));
    assert_eq!(v.labels.len(), 14);
    assert_eq!(v.owner.hit_mode, values::VOTING_HIT_MODE);
    assert_eq!(v.owner.panel.children.len(), 15);
    assert_eq!(
        v.labels[0].text.group.row(0).unwrap(),
        fonts.map(b"0%").unwrap()
    );
    assert_eq!(
        v.labels[1].text.group.row(0).unwrap(),
        fonts.map(b"0").unwrap()
    );
    assert_eq!(v.labels[12].text.group.count, 0);
    assert_eq!(v.labels[13].text.group.row(0).unwrap(), [1]);
    assert_eq!(
        p.group().unwrap().links.head,
        Some(PanelId::OtherPrimary(1))
    );
    assert_eq!(
        p.group()
            .unwrap()
            .links
            .next(PanelId::OtherPrimary(1))
            .unwrap(),
        Some(PanelId::D)
    );
    assert_eq!(p.group().unwrap().links.tail, Some(PanelId::D));
    assert!(
        p.construct_voting(
            &mut fonts,
            [super::super::super::visual_construction::ImageRef::Null; 4]
        )
        .is_err()
    );
    // Earlier owners stay live beyond their own construction frontier.
    p.show_world(&input(), &mut fonts, 0).unwrap();
    p.reset_world().unwrap();
    p.hide_world(&input()).unwrap();
    assert!(p.require_complete().is_err());
}
#[test]
fn voting_show_hide_reset_and_event_reuse_same_owners() {
    let (mut p, mut fonts) = voting_primary();
    let owners = p
        .voting()
        .unwrap()
        .labels
        .iter()
        .map(|l| &**l as *const _)
        .collect::<Vec<_>>();
    p.show_voting(&mut fonts, 0).unwrap();
    let v = p.voting.as_mut().unwrap();
    assert_eq!(v.remaining, values::VOTING_DURATION);
    assert_eq!(v.owner.panel.requested, 1);
    assert_eq!(v.owner.panel.moving, 1);
    v.remaining = 9;
    v.reset().unwrap();
    assert_eq!(v.remaining, 9);
    p.show_voting(&mut fonts, 0).unwrap();
    assert_eq!(p.voting().unwrap().remaining, 9);
    let id = p.voting().unwrap().owner.panel.children[0];
    p.group.as_mut().unwrap().selected = Some(id);
    p.voting
        .as_mut()
        .unwrap()
        .event(12, 0, p.group.as_mut().unwrap())
        .unwrap();
    assert_eq!(p.group().unwrap().selected, None);
    assert_eq!(p.voting().unwrap().owner.panel.requested, 0);
    p.show_voting(&mut fonts, values::VOTING_NOTICE_MODE)
        .unwrap();
    p.voting.as_mut().unwrap().remaining = 1;
    p.voting
        .as_mut()
        .unwrap()
        .event(1, 0, p.group.as_mut().unwrap())
        .unwrap();
    assert_eq!(p.voting().unwrap().owner.panel.requested, 0);
    assert_eq!(
        owners,
        p.voting()
            .unwrap()
            .labels
            .iter()
            .map(|l| &**l as *const _)
            .collect::<Vec<_>>()
    );
}
#[test]
fn voting_failure_retains_reached_visual_without_registration_or_replay() {
    let mut p = primary();
    let mut fonts = test_support::fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    assert!(
        p.construct_voting(
            &mut fonts,
            [super::super::super::visual_construction::ImageRef::Null; 4]
        )
        .is_err()
    );
    assert_eq!(p.phase(), Phase::Failed);
    assert!(p.voting().unwrap().button.is_some());
    assert_eq!(p.group().unwrap().links.len(), 1);
    assert!(p.show_voting(&mut fonts, 0).is_err());
}

#[test]
fn event_list_retains_label_order_draw_order_and_third_registration() {
    use typed_panel::ConstructionEvent as E;
    let (mut p, mut fonts) = voting_primary();
    p.construct_event_list(&mut fonts).unwrap();
    assert_eq!(p.phase(), Phase::AwaitingChat);
    let list = p.event_list().unwrap();
    assert_eq!(
        list.owner.events,
        std::iter::once(E::Bound)
            .chain((0..11).map(E::Child))
            .chain([E::LayoutReturned, E::Registered])
            .collect::<Vec<_>>()
    );
    assert_eq!(list.labels.len(), 11);
    assert_eq!(list.owner.panel.children.len(), list.labels.len());
    assert_eq!(list.labels[0].text.bounds, list.layout[0].paint);
    assert_eq!(
        list.labels[1].text.bounds[0],
        list.layout[1].paint[0] + values::EVENT_TEXT_INSET
    );
    for label in &list.labels {
        assert_eq!(label.text.font, values::EVENT_FONT);
        assert_eq!(label.text.group.row(0).unwrap(), [1]);
    }
    let draw = list
        .draw_labels()
        .map(|l| l as *const _)
        .collect::<Vec<_>>();
    assert_eq!(draw[0], &*list.labels[10] as *const _);
    assert_eq!(draw[1], &*list.labels[1] as *const _);
    assert_eq!(draw[2], &*list.labels[0] as *const _);
    let links = &p.group().unwrap().links;
    assert_eq!(links.len(), 3);
    assert_eq!(links.head, Some(PanelId::OtherPrimary(2)));
    assert_eq!(
        links.next(PanelId::OtherPrimary(2)).unwrap(),
        Some(PanelId::OtherPrimary(1))
    );
    assert!(p.construct_event_list(&mut fonts).is_err());
}
#[test]
fn event_list_visibility_and_reset_keep_text_and_animate_real_descriptor() {
    let (mut p, mut fonts) = voting_primary();
    p.construct_event_list(&mut fonts).unwrap();
    let owners = p
        .event_list()
        .unwrap()
        .labels
        .iter()
        .map(|l| &**l as *const _)
        .collect::<Vec<_>>();
    p.show_event_list().unwrap();
    let list = p.event_list.as_mut().unwrap();
    assert_eq!(list.owner.panel.position, values::EVENT_POSITION);
    assert_eq!(list.owner.panel.moving, 1);
    list.reset().unwrap();
    list.event(11, 0).unwrap();
    assert_eq!(list.owner.panel.requested, 1);
    p.hide_event_list().unwrap();
    let list = p.event_list.as_mut().unwrap();
    assert_eq!(list.owner.panel.velocity[1], -values::EVENT_POSITION[1]);
    assert_eq!(list.owner.panel.requested, 0);
    p.show_event_list().unwrap();
    assert_eq!(
        owners,
        p.event_list()
            .unwrap()
            .labels
            .iter()
            .map(|l| &**l as *const _)
            .collect::<Vec<_>>()
    );
}
#[test]
fn event_list_rejects_skipping_voting_and_retains_partial_failed_label() {
    let mut p = primary();
    let mut fonts = panel_fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    assert!(p.construct_event_list(&mut fonts).is_err());
    assert_eq!(p.phase(), Phase::AwaitingVoting);
    p.construct_voting(
        &mut fonts,
        [super::super::super::visual_construction::ImageRef::Null; 4],
    )
    .unwrap();
    fonts.fonts.remove(&values::EVENT_FONT);
    assert!(p.construct_event_list(&mut fonts).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.event_list().unwrap().labels.len(), 1);
    assert_eq!(p.group().unwrap().links.len(), 2);
    assert!(p.show_event_list().is_err());
}

#[derive(Default)]
struct ChatHost {
    events: Vec<String>,
    fail_focus: bool,
}
impl chat_construction::Host for ChatHost {
    fn disable_controls(&mut self) -> Result<(), String> {
        self.events.push("disable".into());
        Ok(())
    }
    fn enable_control(&mut self, key: u32, children: bool) -> Result<(), String> {
        self.events.push(format!("enable:{key}:{children}"));
        Ok(())
    }
    fn enable_all_controls(&mut self) -> Result<(), String> {
        self.events.push("enable-all".into());
        Ok(())
    }
    fn suppress_hotkeys(&mut self, value: bool) -> Result<(), String> {
        self.events.push(format!("suppress:{value}"));
        Ok(())
    }
    fn focus_input(&mut self, _id: WidgetId) -> Result<(), String> {
        self.events.push("focus".into());
        if self.fail_focus {
            Err("invented focus failure".into())
        } else {
            Ok(())
        }
    }
    fn flush_keyboard(&mut self) -> Result<(), String> {
        self.events.push("flush".into());
        Ok(())
    }
    fn clear_keyboard_target(&mut self) -> Result<(), String> {
        self.events.push("clear-key".into());
        Ok(())
    }
}
fn chat_primary() -> (Primary, Fonts) {
    let (mut p, mut fonts) = voting_primary();
    p.construct_event_list(&mut fonts).unwrap();
    p.construct_chat(
        &mut fonts,
        [[super::super::super::visual_construction::ImageRef::Null; 3]; 2],
    )
    .unwrap();
    (p, fonts)
}
#[test]
fn chat_retains_embedded_labels_distinct_visuals_and_input_in_fourth_slot() {
    use typed_panel::ConstructionEvent as E;
    let (mut p, mut fonts) = chat_primary();
    assert_eq!(p.phase(), Phase::AwaitingBuildManager);
    let chat = p.chat().unwrap();
    let keys = chat.actions.iter().map(|a| a.key).collect::<Vec<_>>();
    assert_eq!(keys, values::CHAT_ACTION_KEYS);
    assert_eq!(
        chat.owner.events,
        std::iter::once(E::Bound)
            .chain(keys.into_iter().chain([0]).map(E::Child))
            .chain([E::LayoutReturned, E::Registered])
            .collect::<Vec<_>>()
    );
    assert_eq!(chat.owner.panel.children.len(), 8);
    assert_ne!(chat.owner.panel.children[0], chat.owner.panel.children[7]);
    assert_eq!(
        chat.input.as_ref().unwrap().id.kind,
        WidgetKind::PrimaryInput(0)
    );
    for label in &chat.labels {
        assert_eq!(label.text.font, values::CHAT_FONT);
        assert_eq!(label.text.visible, 1);
        assert_eq!(label.text.group.row(0).unwrap(), [1]);
    }
    assert_eq!(chat.input.as_ref().unwrap().caret_visible, None);
    assert_eq!(
        chat.input.as_ref().unwrap().max_width,
        values::CHAT_INPUT_WIDTH
    );
    assert_eq!(p.current_chat(), Some(PanelId::OtherPrimary(3)));
    assert_eq!(p.group().unwrap().links.len(), 4);
    assert_eq!(p.group().unwrap().links.head, p.current_chat());
    assert_eq!(
        p.group()
            .unwrap()
            .links
            .next(PanelId::OtherPrimary(3))
            .unwrap(),
        Some(PanelId::OtherPrimary(2))
    );
    assert!(
        p.construct_chat(
            &mut fonts,
            [[super::super::super::visual_construction::ImageRef::Null; 3]; 2]
        )
        .is_err()
    );
    assert!(p.require_complete().is_err());
}
#[test]
fn chat_show_hide_reset_and_recipient_events_keep_owners_and_focus_order() {
    let (mut p, mut fonts) = chat_primary();
    let mut host = ChatHost::default();
    let images = [super::super::super::visual_construction::ImageRef::Null; 3];
    let players = [
        chat_construction::Player {
            local: false,
            images,
        },
        chat_construction::Player {
            local: true,
            images,
        },
        chat_construction::Player {
            local: false,
            images,
        },
    ];
    let input_owner = &**p.chat().unwrap().input.as_ref().unwrap() as *const _;
    let owners = p
        .chat()
        .unwrap()
        .actions
        .iter()
        .map(|a| &**a as *const _)
        .collect::<Vec<_>>();
    p.show_chat(&mut host, &players, &mut fonts).unwrap();
    assert_eq!(host.events.first().unwrap(), "disable");
    assert_eq!(host.events.last().unwrap(), "focus");
    assert_eq!(
        p.group().unwrap().key_target,
        Some(p.chat().unwrap().input.as_ref().unwrap().id)
    );
    assert!(p.chat().unwrap().actions[2..].iter().all(|a| !a.visible));
    let events = host.events.clone();
    p.show_chat(&mut host, &players, &mut fonts).unwrap();
    assert_eq!(host.events, events);
    let chat = p.chat.as_mut().unwrap();
    chat.action(
        0,
        p.group.as_mut().unwrap(),
        &mut host,
        &mut fonts,
        &players,
    )
    .unwrap();
    assert_eq!(&chat.recipient_slots[..2], &[Some(2), Some(0)]);
    chat.action(
        3,
        p.group.as_mut().unwrap(),
        &mut host,
        &mut fonts,
        &players,
    )
    .unwrap();
    assert_eq!(chat.recipient_slots[0], Some(0));
    chat.input
        .as_mut()
        .unwrap()
        .set_text(&mut fonts, b"Draft", b"sample")
        .unwrap();
    p.hide_chat(&mut host, &mut fonts).unwrap();
    assert_eq!(
        &host.events[host.events.len() - 4..],
        ["enable-all", "suppress:true", "flush", "clear-key"]
    );
    assert_eq!(p.chat().unwrap().input.as_ref().unwrap().buffer, b"Draft");
    assert_eq!(p.group().unwrap().key_target, None);
    p.show_chat(&mut host, &players, &mut fonts).unwrap();
    p.chat
        .as_mut()
        .unwrap()
        .reset(&mut fonts, b"sample")
        .unwrap();
    assert!(p.chat().unwrap().input.as_ref().unwrap().buffer.is_empty());
    assert_eq!(
        input_owner,
        &**p.chat().unwrap().input.as_ref().unwrap() as *const _
    );
    assert_eq!(
        owners,
        p.chat()
            .unwrap()
            .actions
            .iter()
            .map(|a| &**a as *const _)
            .collect::<Vec<_>>()
    );
}
#[test]
fn chat_failed_focus_preserves_reached_effects_and_closes_containing_phase() {
    let (mut p, mut fonts) = chat_primary();
    let mut host = ChatHost {
        fail_focus: true,
        ..Default::default()
    };
    assert!(p.show_chat(&mut host, &[], &mut fonts).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.chat().unwrap().owner.panel.requested, 1);
    assert!(p.chat().unwrap().input.as_ref().unwrap().focused);
    assert_eq!(p.group().unwrap().key_target, None);
    let events = host.events.clone();
    assert!(p.show_chat(&mut host, &[], &mut fonts).is_err());
    assert_eq!(host.events, events);
}
#[test]
fn chat_failed_layout_retains_embedded_labels_and_never_registers_current_chat() {
    let (mut p, mut fonts) = voting_primary();
    assert!(
        p.construct_chat(
            &mut fonts,
            [[super::super::super::visual_construction::ImageRef::Null; 3]; 2]
        )
        .is_err()
    );
    p.construct_event_list(&mut fonts).unwrap();
    fonts.fonts.remove(&values::CHAT_FONT);
    assert!(
        p.construct_chat(
            &mut fonts,
            [[super::super::super::visual_construction::ImageRef::Null; 3]; 2]
        )
        .is_err()
    );
    assert_eq!(p.phase(), Phase::Failed);
    assert!(p.chat().unwrap().actions.is_empty());
    assert!(p.chat().unwrap().input.is_none());
    assert_eq!(p.current_chat(), None);
    assert_eq!(p.group().unwrap().links.len(), 3);
}

#[test]
fn chat_failed_hide_keeps_selection_until_specialized_release_returns() {
    let (mut p, mut fonts) = chat_primary();
    let mut host = ChatHost::default();
    p.show_chat(&mut host, &[], &mut fonts).unwrap();
    let id = p.chat().unwrap().input.as_ref().unwrap().id;
    p.group.as_mut().unwrap().selected = Some(id);
    fonts.fonts.remove(&values::CHAT_FONT);
    assert!(p.hide_chat(&mut host, &mut fonts).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.group().unwrap().selected, Some(id));
    assert_eq!(p.group().unwrap().key_target, Some(id));
    assert_eq!(p.chat().unwrap().owner.panel.requested, 0);
    assert_eq!(p.chat().unwrap().owner.panel.moving, 1);
    assert!(p.chat().unwrap().input.as_ref().unwrap().focused);
    assert_eq!(host.events.last().unwrap(), "flush");
}
