use super::super::tests::{catalog, input, panel_fonts};
use super::*;
fn owners() -> (Primary, Option<CompletedMainLayout>, Fonts) {
    let (data, models) = catalog();
    let model = |id, path: &str| {
        let mut m = super::super::super::tests::model(2);
        m.source.panel = id;
        m.source.path = path.into();
        m
    };
    let mut primitives =
        Primitives::navigator(data.clone(), model(PanelId::F, "invented/panel-0.tm")).unwrap();
    let mut fonts = panel_fonts();
    let layout = CompletedMainLayout::invented_transfer_layout(
        &mut primitives,
        model(PanelId::A, "invented/panel-4.tm"),
        &mut fonts,
    );
    let mut p = Primary::new(data, models).unwrap();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    p.adopt_navigator(&mut Some(primitives)).unwrap();
    (p, Some(layout), fonts)
}
fn preceding() -> (Primary, Option<CompletedMainLayout>, Fonts) {
    let (mut p, slot, fonts) = owners();
    // Invented group topology exercises the slot, not the missing layouts.
    for entry in &registration::PRIMARY[1..12] {
        p.group.as_mut().unwrap().links.register(entry.id).unwrap();
    }
    (p, slot, fonts)
}
#[test]
fn main_moves_actual_product_labels_model_and_children_into_thirteenth_slot() {
    let (mut p, mut slot, mut fonts) = preceding();
    let layout = slot.as_ref().unwrap();
    let root = layout.root();
    let nodes = layout
        .nodes()
        .map(|n| (n.id, n as *const _))
        .collect::<Vec<_>>();
    let child_ids = layout.node(root).unwrap().children.clone();
    let trace = layout.journal().len();
    let model = p
        .retained
        .as_ref()
        .unwrap()
        .resources
        .model(PanelId::A)
        .unwrap()
        .frames
        .as_ptr();
    p.register_main(&mut slot).unwrap();
    assert!(slot.is_none());
    let m = p.main().unwrap();
    assert_eq!(m.layout.root(), root);
    assert_eq!(
        m.layout
            .nodes()
            .map(|n| (n.id, n as *const _))
            .collect::<Vec<_>>(),
        nodes
    );
    assert_eq!(
        m.children.iter().map(|&(_, node)| node).collect::<Vec<_>>(),
        child_ids
    );
    assert_eq!(
        m.owner.panel.children,
        m.children
            .iter()
            .map(|&(widget, _)| widget)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        m.layout.journal().len(),
        trace,
        "no layout replay or label reconstruction"
    );
    for (&id, bytes) in child_ids
        .iter()
        .zip([b"Amber".as_slice(), b"Birch".as_slice()])
    {
        let super::super::super::super::main_construction::Subtype::Text(text) =
            &m.layout.node(id).unwrap().subtype
        else {
            panic!("invented Text owner");
        };
        assert_eq!(text.group.row(0).unwrap(), fonts.map(bytes).unwrap());
    }
    assert_eq!(m.layout.phase(), MainPhase::Registered);
    assert_eq!(
        p.retained.as_ref().unwrap().main_phase(),
        MainPhase::Registered
    );
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .resources
            .model(PanelId::A)
            .unwrap()
            .frames
            .as_ptr(),
        model
    );
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .cells()
            .byte(0x58e3c0 + 0x184)
            .unwrap(),
        1
    );
    assert_eq!(p.group().unwrap().links.len(), 13);
    assert_eq!(p.group().unwrap().links.head, Some(PanelId::A));
    assert_eq!(
        p.group().unwrap().links.next(PanelId::A).unwrap(),
        Some(PanelId::Clock)
    );
    assert!(p.register_main(&mut slot).is_err());
    assert!(p.require_complete().is_err());
}
#[test]
fn main_show_idle_hide_do_not_replace_layout() {
    let (mut p, mut slot, _fonts) = preceding();
    p.register_main(&mut slot).unwrap();
    let nodes = p
        .main()
        .unwrap()
        .layout
        .nodes()
        .map(|n| n as *const _)
        .collect::<Vec<_>>();
    p.show_main(true).unwrap();
    assert_eq!(p.main().unwrap().owner.panel.requested, 1);
    let child = p.main().unwrap().owner.panel.children[0];
    p.group.as_mut().unwrap().selected = Some(child);
    p.hide_main().unwrap();
    assert_eq!(p.group().unwrap().selected, None);
    p.show_main(false).unwrap();
    assert_eq!(p.main().unwrap().owner.panel.requested, 0);
    let m = p.main.as_mut().unwrap();
    assert_eq!(
        nodes,
        m.layout.nodes().map(|n| n as *const _).collect::<Vec<_>>()
    );
    assert!(m.layout.require_input_or_render().is_err());
}
#[test]
fn main_rejects_skipped_clock_foreign_product_and_suffix_replay_without_moves() {
    let (mut p, mut slot, _fonts) = owners();
    assert!(p.register_main(&mut slot).is_err());
    assert!(slot.is_some());
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .cells()
            .byte(0x58e3c0 + 0x184)
            .unwrap(),
        0
    );
    for entry in &registration::PRIMARY[1..12] {
        p.group.as_mut().unwrap().links.register(entry.id).unwrap();
    }
    let (_, mut foreign, _) = owners();
    assert!(p.register_main(&mut foreign).is_err());
    assert!(foreign.is_some());
    assert_eq!(p.group().unwrap().links.len(), 12);
    p.register_main(&mut slot).unwrap();
    assert!(
        p.main
            .as_mut()
            .unwrap()
            .layout
            .finish_containing_binding(p.retained.as_mut().unwrap())
            .is_err()
    );
}

use crate::intro::camera_live::{main_construction::Subtype, process_images::Images};
#[derive(Debug, PartialEq)]
enum Call {
    Controller(Controller, ControllerAction),
    Group(u32),
}
#[derive(Default)]
struct RuntimeHost {
    calls: Vec<Call>,
    nodes: Vec<*const crate::intro::camera_live::main_construction::Node>,
    fail: Option<usize>,
    mutate_bases: bool,
    mutate_enter: bool,
}
impl Host for RuntimeHost {
    fn controller(
        &mut self,
        main: &mut Main,
        c: Controller,
        a: ControllerAction,
    ) -> Result<(), String> {
        let nodes = main
            .layout
            .nodes()
            .map(|n| n as *const _)
            .collect::<Vec<_>>();
        if self.nodes.is_empty() {
            self.nodes = nodes;
        } else {
            assert_eq!(self.nodes, nodes);
        }
        self.calls.push(Call::Controller(c, a));
        if self.mutate_bases {
            match a {
                ControllerAction::Mode(_) => main.state.mode_key += 1,
                ControllerAction::Info(_) => main.state.info_key += 1,
                _ => (),
            }
        }
        if self.mutate_enter && a == ControllerAction::Enter {
            main.owner.panel.frame = 0;
            main.state.transition_pending = 1;
            main.state.expanded = 0;
        }
        if self.fail == Some(self.calls.len()) {
            Err("invented controller fault".into())
        } else {
            Ok(())
        }
    }
    fn show_group(&mut self, _main: &mut Main, group: u32) -> Result<(), String> {
        self.calls.push(Call::Group(group));
        Ok(())
    }
}
fn runtime() -> (Primary, Fonts, Images) {
    let (data, mut models) = catalog();
    let make = |id, ordinal| {
        let mut m = super::super::super::tests::model(12);
        m.source.panel = id;
        m.source.path = format!("invented/panel-{ordinal}.tm");
        m
    };
    let mut primitives = Primitives::navigator(data.clone(), make(PanelId::F, 0)).unwrap();
    let mut fonts = panel_fonts();
    let mut layout = CompletedMainLayout::invented_transfer_layout(
        &mut primitives,
        make(PanelId::A, 4),
        &mut fonts,
    );
    layout.add_invented_toolbar_controls();
    // Match catalog definitions while retaining actual, larger frame buffers.
    for model in &mut models {
        if model.source.panel == PanelId::A {
            *model = make(PanelId::A, 4);
        }
        if model.source.panel == PanelId::F {
            *model = make(PanelId::F, 0);
        }
    }
    let mut p = Primary::new(data, models).unwrap();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    p.adopt_navigator(&mut Some(primitives)).unwrap();
    for entry in &registration::PRIMARY[1..12] {
        p.group.as_mut().unwrap().links.register(entry.id).unwrap();
    }
    p.register_main(&mut Some(layout)).unwrap();
    (p, fonts, Images::invented(400))
}
#[test]
fn main_reset_runs_open_preparation_and_controller_resets_in_order_on_same_nodes() {
    let (mut p, mut fonts, images) = runtime();
    let m = p.main.as_mut().unwrap();
    m.state.mode = 2;
    let mut host = RuntimeHost::default();
    m.reset(p.retained.as_mut().unwrap(), &images, &mut fonts, &mut host)
        .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Business, ControllerAction::Leave),
            Call::Controller(Controller::Zero, ControllerAction::Enter),
            Call::Controller(Controller::Zero, ControllerAction::Activate),
            Call::Controller(Controller::Property, ControllerAction::Refresh),
            Call::Controller(Controller::Business, ControllerAction::Refresh),
            Call::Controller(Controller::Five, ControllerAction::Reset),
            Call::Controller(Controller::Zero, ControllerAction::Reset),
        ]
    );
    assert_eq!(
        (
            m.state.mode,
            m.state.expanded,
            m.state.transition_pending,
            m.state.selection_cache
        ),
        (0, 1, 1, u32::MAX)
    );
    assert_eq!(m.owner.panel.target, values::MAIN_OPEN_FRAMES as i32);
    assert_eq!(m.owner.panel.seeking, 1);
    for i in 0..values::MAIN_MODE_COUNT {
        let n = m
            .layout
            .node(m.layout.alias(0x48c + i as u32 * 4).unwrap())
            .unwrap();
        let Subtype::Visual(v) = &n.subtype else {
            panic!()
        };
        assert_eq!((n.shown, v.selected336, v.down335), (0, 0, 0));
    }
    let overlay = m.layout.node(m.layout.alias(0x488).unwrap()).unwrap();
    let Subtype::Visual(v) = &overlay.subtype else {
        panic!()
    };
    assert_eq!(v.current, Some(images.id(values::MAIN_OPEN_IMAGE).unwrap()));
    assert_eq!((overlay.animation34, overlay.completion38), (2, 0));
    assert!(m.layout.require_input_or_render().is_err());
}
#[test]
fn main_events_complete_transitions_then_dispatch_toggle_modes_infos_and_actions() {
    let (mut p, mut fonts, images) = runtime();
    let m = p.main.as_mut().unwrap();
    let retained = p.retained.as_mut().unwrap();
    let mut host = RuntimeHost::default();
    m.state.mode = 1;
    m.state.transition_pending = 1;
    m.owner.panel.frame = values::MAIN_OPEN_FRAME;
    m.event(11, 0, 0, retained, &images, &mut fonts, &mut host)
        .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Enter),
            Call::Controller(Controller::Property, ControllerAction::Activate),
            Call::Controller(Controller::Property, ControllerAction::Activate)
        ]
    );
    host.calls.clear();
    m.event(
        12,
        m.state.toggle_key,
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(m.state.expanded, 0);
    assert_eq!(m.owner.panel.target, values::MAIN_CLOSED_FRAMES as i32);
    assert_eq!(
        host.calls,
        [Call::Controller(
            Controller::Property,
            ControllerAction::Leave
        )]
    );
    m.owner.panel.frame = 0;
    m.event(11, 0, 0, retained, &images, &mut fonts, &mut host)
        .unwrap();
    assert_eq!(m.state.transition_pending, 0);
    host.calls.clear();
    m.prepare_expanded(retained, &images, &mut fonts, &mut host)
        .unwrap();
    m.state.transition_pending = 0;
    let id = m.layout.alias(0x48c + 2 * 4).unwrap();
    let Subtype::Visual(v) = &mut m.layout.retained_node_mut(id).unwrap().subtype else {
        panic!()
    };
    v.selected336 = 1;
    m.event(
        12,
        m.state.mode_key + 2,
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Mode(2)),
            Call::Group(values::MAIN_MODE_GROUP_BASE + 2)
        ]
    );
    host.calls.clear();
    m.event(
        12,
        m.state.info_key + 3,
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Info(3)),
            Call::Group(values::MAIN_INFO_GROUP_BASE + 3)
        ]
    );
    host.calls.clear();
    m.event(
        12,
        m.state.property_keys[1],
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Rights),
            Call::Group(values::MAIN_PROPERTY_ACTION_GROUPS[1].unwrap())
        ]
    );
    host.calls.clear();
    m.state.mode = 2;
    m.event(
        28,
        m.state.business_keys[3],
        27,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    m.event(28, 999, 27, retained, &images, &mut fonts, &mut host)
        .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Business, ControllerAction::Conversion(Some(27))),
            Call::Controller(Controller::Business, ControllerAction::Conversion(None))
        ]
    );
}
#[test]
fn main_failed_controller_keeps_reached_open_state_and_closes_all_lifecycle_replay() {
    let (mut p, mut fonts, images) = runtime();
    let m = p.main.as_mut().unwrap();
    let retained = p.retained.as_mut().unwrap();
    let mut host = RuntimeHost {
        fail: Some(1),
        ..Default::default()
    };
    assert!(m.reset(retained, &images, &mut fonts, &mut host).is_err());
    assert_eq!((m.state.expanded, m.state.transition_pending), (1, 1));
    assert_eq!(host.calls.len(), 1);
    assert!(m.reset(retained, &images, &mut fonts, &mut host).is_err());
    assert!(
        m.event(11, 0, 0, retained, &images, &mut fonts, &mut host)
            .is_err()
    );
    assert!(
        m.set_mode(1, retained, &images, &mut fonts, &mut host)
            .is_err()
    );
    assert!(m.show(p.group.as_mut().unwrap(), true).is_err());
    assert!(m.hide(p.group.as_mut().unwrap()).is_err());
    assert_eq!(host.calls.len(), 1);
}

#[test]
fn main_event_rereads_live_parent_state_after_controller_callbacks() {
    let (mut p, mut fonts, images) = runtime();
    let m = p.main.as_mut().unwrap();
    let retained = p.retained.as_mut().unwrap();
    let mut host = RuntimeHost {
        mutate_bases: true,
        ..Default::default()
    };
    m.state.mode = 1;
    m.event(
        12,
        m.state.mode_key + 2,
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Mode(2)),
            Call::Group(values::MAIN_MODE_GROUP_BASE + 1)
        ]
    );
    host.calls.clear();
    m.event(
        12,
        m.state.info_key + 3,
        0,
        retained,
        &images,
        &mut fonts,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            Call::Controller(Controller::Property, ControllerAction::Info(3)),
            Call::Group(values::MAIN_INFO_GROUP_BASE + 2)
        ]
    );
    host.calls.clear();
    host.mutate_enter = true;
    m.owner.panel.frame = values::MAIN_OPEN_FRAME;
    m.state.transition_pending = 1;
    m.event(0, 0, 0, retained, &images, &mut fonts, &mut host)
        .unwrap();
    assert_eq!(
        host.calls,
        [Call::Controller(
            Controller::Property,
            ControllerAction::Enter
        )]
    );
    assert_eq!(
        (
            m.owner.panel.frame,
            m.state.expanded,
            m.state.transition_pending
        ),
        (0, 0, 0)
    );
}
#[test]
fn main_containing_failure_closes_primary_before_replaying_callbacks() {
    let (mut p, mut fonts, images) = runtime();
    let mut host = RuntimeHost {
        fail: Some(1),
        ..Default::default()
    };
    assert!(p.reset_main(&images, &mut fonts, &mut host).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert!(
        p.main_event(11, 0, 0, &images, &mut fonts, &mut host)
            .is_err()
    );
    assert!(p.show_main(true).is_err());
    assert_eq!(host.calls.len(), 1);
}

#[test]
fn main_preparation_preserves_no_write_extents_and_caption_layout_state() {
    let (mut p, mut fonts, images) = runtime();
    let m = p.main.as_mut().unwrap();
    m.owner.panel.main_region = None;
    m.state.closed_bounds = Some([7., 13., 113., 71.]);
    m.state.open_bounds = Some([11., 19., 127., 83.]);
    let extents = (m.state.closed_bounds, m.state.open_bounds);
    m.owner.caption.dirty = 23;
    m.owner.caption.visible = 41;
    m.reset(
        p.retained.as_mut().unwrap(),
        &images,
        &mut fonts,
        &mut RuntimeHost::default(),
    )
    .unwrap();
    assert_eq!((m.state.closed_bounds, m.state.open_bounds), extents);
    assert_eq!((m.owner.caption.dirty, m.owner.caption.visible), (23, 41));
}
