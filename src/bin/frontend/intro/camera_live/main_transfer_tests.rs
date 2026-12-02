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
fn main_show_idle_hide_and_closed_reset_event_do_not_replace_layout() {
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
    assert!(m.reset().unwrap_err().contains("41fae0"));
    assert!(m.event(11, 0, 0).unwrap_err().contains("activation"));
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
