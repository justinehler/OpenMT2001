use super::super::super::{ui_graph::WidgetKind, visual_construction::ImageRef};
use super::super::{
    frontend_controls::{Scroll, ScrollResources},
    frontend_test_support as fixture,
    frontend_toggle::{self, Toggle},
};
use super::*;
fn id(key: u32) -> WidgetId {
    WidgetId {
        panel: PanelId::Frontend(2),
        kind: WidgetKind::FrontendChild(key),
    }
}
#[test]
fn selectable_constructor_retains_three_texts_and_distinct_row_byte_arrays() {
    let mut list = Box::new(SelectableList::new(id(41), 47, [3., 8., 183., 128.]));
    let primary = &list.primary.text as *const Text;
    list.initialize().unwrap();
    assert_eq!(primary, &list.primary.text as *const Text);
    assert_ne!(primary, &list.secondary.text as *const Text);
    assert_ne!(primary, &list.scratch.text as *const Text);
    assert_eq!(list.capacity, 0);
    assert_eq!(list.chosen, Some(-1));
    assert_eq!(list.value, Some(0));
    assert_eq!(list.cursor, Some(0));
    assert_eq!(list.selectable, 0);
    assert_eq!(list.hover_enabled, 0);
    let mut fonts = fixture::fonts();
    list.append_primary_literal(&mut fonts, b"Aster").unwrap();
    list.ensure().unwrap();
    assert_eq!(list.capacity, 2);
    assert_eq!(list.entries.len(), 2);
    let visual = &**list.entries[0].visual.as_ref().unwrap() as *const Visual;
    list.enabled[0] = 1;
    list.selected[0] = 1;
    list.associate(0, 53).unwrap();
    list.markers[0] = 17;
    list.clear().unwrap();
    assert_eq!(list.enabled, [0; 2]);
    assert_eq!(list.selected, [1, 0]);
    assert_eq!(list.identifiers, [-1; 2]);
    assert_eq!(list.markers, [0; 2]);
    assert_eq!(list.entries[0].choice, -1);
    assert_eq!(list.first_selected().unwrap(), 0);
    list.clear_selection().unwrap();
    assert_eq!(list.first_selected().unwrap(), list.capacity);
    assert_eq!(
        visual,
        &**list.entries[0].visual.as_ref().unwrap() as *const Visual
    );
    assert_eq!(primary, &list.primary.text as *const Text);
    assert!(list.initialize().is_err());
}
#[test]
fn selectable_clear_requires_the_actual_attached_indicator_and_failure_retains_prefix() {
    let resources = ScrollResources {
        metric: [8, 10],
        arrow_metric: [7, 9],
        previous: [ImageRef::Null; 4],
        next: [ImageRef::Invalid; 4],
    };
    let mut scroll = Scroll::new(id(59), 61, true);
    scroll.initialize(12, 23, 137, &resources).unwrap();
    scroll.extent = 19.;
    let mut list = SelectableList::new(id(67), 71, [3., 8., 183., 128.]);
    list.initialize().unwrap();
    list.attach(scroll.id).unwrap();
    list.clear_with_scroll(Some(&mut scroll)).unwrap();
    assert_eq!(scroll.extent, 0.);
    assert!(list.clear().is_err());
    assert_eq!(list.primary.text.group.count, 0);
    assert!(list.clear_with_scroll(Some(&mut scroll)).is_err());
    let mut bad = SelectableList::new(id(73), 79, [0., 0., 20., f32::NAN]);
    assert!(bad.initialize().is_err());
    assert!(bad.primary.text.bounds[3].is_nan());
    assert_eq!(bad.cursor, None);
    assert!(bad.initialize().is_err());
}
#[derive(Default)]
struct Host {
    events: Vec<&'static str>,
    peers: Vec<WidgetId>,
    messages: Vec<(u32, u32, u32)>,
    fail_peer: bool,
}
impl frontend_toggle::Events for Host {
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("tone");
        Ok(())
    }
    fn clear_peer(&mut self, id: WidgetId) -> Result<(), String> {
        self.events.push("peer");
        self.peers.push(id);
        if self.fail_peer {
            Err("authored peer refusal".into())
        } else {
            Ok(())
        }
    }
    fn message(&mut self, code: u32, key: u32, detail: u32) -> Result<(), String> {
        self.events.push("message");
        self.messages.push((code, key, detail));
        Ok(())
    }
}
#[test]
fn image_trigger_keeps_image_ordinals_and_orders_sound_peer_and_owner_effects() {
    let mut t = Toggle::new(id(83), 89);
    let mut h = Host::default();
    assert!(t.event(&mut h, 2, 0).is_err());
    t.initialize([3., 8., 39., 42.]).unwrap();
    assert!(t.image().is_err());
    t.set_images([421, 423]).unwrap();
    assert_eq!(t.image().unwrap(), 421);
    t.peers = [Some(id(97)), Some(id(101))];
    t.event(&mut h, 2, 0).unwrap();
    t.event(&mut h, 4, 107).unwrap();
    assert_eq!(h.events, ["message", "tone", "peer", "peer", "message"]);
    assert_eq!(h.peers, [id(97), id(101)]);
    assert_eq!(
        h.messages,
        [
            (values::FRONTEND_TRIGGER_ENTER, 89, 0),
            (values::FRONTEND_TRIGGER_CHANGED, 89, 107)
        ]
    );
    assert_eq!(t.image().unwrap(), 423);
    t.active = 2;
    assert_eq!(t.image().unwrap(), 423);
    t.event(&mut h, 5, 109).unwrap();
    assert_eq!(t.previous_changed, 1);
    assert_eq!(t.changed, 0);
    assert_eq!(h.messages.len(), 2);
    t.event(&mut h, 6, 0).unwrap();
    t.event(&mut h, 3, 0).unwrap();
    assert_eq!(
        h.messages.last(),
        Some(&(values::FRONTEND_TRIGGER_LEAVE, 89, 0))
    );
    assert!(t.initialize([0.; 4]).is_err());
}
#[test]
fn image_trigger_peer_failure_retains_activation_and_forbids_callback_replay() {
    let mut t = Toggle::new(id(113), 127);
    t.initialize([3., 8., 39., 42.]).unwrap();
    t.peers = [Some(id(131)), Some(id(137))];
    let mut h = Host {
        fail_peer: true,
        ..Default::default()
    };
    t.event(&mut h, 2, 0).unwrap();
    assert!(t.event(&mut h, 4, 0).is_err());
    assert_eq!(t.active, 1);
    assert_eq!(t.changed, 0);
    assert_eq!(t.latch, 0);
    assert_eq!(h.peers, [id(131)]);
    let count = h.events.len();
    assert!(t.event(&mut h, 4, 0).is_err());
    assert_eq!(h.events.len(), count);
}

#[test]
fn selectable_rows_update_retained_x_state_markers_and_live_scroll_arrows() {
    use super::super::super::property_child::Caption;
    let mut fonts = fixture::fonts();
    let mut list = Box::new(SelectableList::new(id(149), 151, [3., 8., 183., 128.]));
    list.initialize().unwrap();
    let resources = ScrollResources {
        metric: [8, 10],
        arrow_metric: [7, 9],
        previous: [ImageRef::Null; 4],
        next: [ImageRef::Invalid; 4],
    };
    let mut scroll = Scroll::new(id(157), 163, true);
    scroll.initialize(12, 23, 137, &resources).unwrap();
    list.attach(scroll.id).unwrap();
    scroll.attach(list.id).unwrap();
    list.add_row(
        &mut fonts,
        1,
        &Caption::Bytes(b"Aster".to_vec()),
        b"|",
        Some(&mut scroll),
    )
    .unwrap();
    assert_eq!(list.value, Some(values::FRONTEND_LIST_ROW_MODE));
    assert_eq!(list.states[0], values::FRONTEND_LIST_ROW_MODE);
    assert_eq!(list.enabled[0], 1);
    assert_eq!(list.primary.x[0], Some(5));
    assert!(list.primary.text.x.is_empty());
    assert_eq!(scroll.extent, 0.);
    assert_eq!(scroll.disabled, 1);
    assert_eq!(scroll.previous.as_ref().unwrap().scalars[&0x333], 1);
    list.associate(0, 167).unwrap();
    let event = list.select_row(0).unwrap().unwrap();
    assert_eq!((event.key, event.row), (151, 0));
    assert_eq!(list.row_value(0).unwrap(), 167);
    list.add_row(&mut fonts, 0, &Caption::Id(7), b"|", Some(&mut scroll))
        .unwrap();
    assert_eq!(list.secondary.text.group.count, 1);
    assert!(list.select_row(1).unwrap().is_none());
    for _ in 0..17 {
        list.add_row(&mut fonts, 1, &Caption::Id(7), b"|", Some(&mut scroll))
            .unwrap();
    }
    assert!(scroll.extent > 0.);
    assert_eq!(scroll.disabled, 0);
    assert_eq!(scroll.next.as_ref().unwrap().scalars[&0x333], 0);
}
#[test]
fn selectable_row_alignment_failure_keeps_earlier_text_and_array_writes() {
    use super::super::super::property_child::Caption;
    let mut list = SelectableList::new(id(173), 179, [3., 8., 183., 128.]);
    list.initialize().unwrap();
    list.primary.text.style = 11;
    let mut fonts = fixture::fonts();
    assert!(
        list.add_row(
            &mut fonts,
            1,
            &Caption::Bytes(b"Birch".to_vec()),
            b"|",
            None
        )
        .is_err()
    );
    assert_eq!(list.primary.text.group.count, 1);
    assert_eq!(list.states[0], values::FRONTEND_LIST_ROW_MODE);
    assert_eq!(list.enabled[0], 0);
    assert!(
        list.add_row(&mut fonts, 1, &Caption::Id(7), b"|", None)
            .is_err()
    );
}

#[test]
fn appended_column_line_pads_overflow_and_styles_only_its_last_row() {
    use super::super::super::property_child::Caption;
    let mut fonts = fixture::fonts();
    let mut list = SelectableList::new(id(211), 223, [3., 8., 33., 108.]);
    list.initialize().unwrap();
    list.add_row(&mut fonts, 1, &Caption::Bytes(b"Oak".to_vec()), b"|", None)
        .unwrap();
    let owner = &list.secondary.text as *const Text;
    list.add_line(&mut fonts, &Caption::Bytes(b"Birch".to_vec()), b"|")
        .unwrap();
    assert_eq!(list.scratch.text.group.count, 1);
    assert_eq!(list.secondary.text.group.count, 2);
    assert_eq!(
        list.primary.text.group.count,
        list.secondary.text.group.count
    );
    let last = list.secondary.text.group.count as usize - 1;
    assert_eq!(
        list.secondary.text.colors[last],
        values::FRONTEND_LINE_COLOR
    );
    assert_eq!(list.secondary.text.colors[0], 0);
    assert_eq!(list.secondary.text.blink_colors[last], 0);
    assert_eq!(list.secondary.text.blink[last], 0);
    assert_eq!(list.secondary.text.dirty, 0);
    assert_eq!(owner, &list.secondary.text as *const Text);
}
