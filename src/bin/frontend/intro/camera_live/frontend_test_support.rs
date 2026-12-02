//! Authored test-only topology. These links do not implement earlier layouts.
use super::super::{group_dispatch::Links, ui_graph::PointerGroup};
use super::*;
pub fn builder(ordinal: u8, names: &[&str]) -> Builder {
    let mut data = (*super::tests::data()).clone();
    let path = format!("invented/secondary-{ordinal}.tm");
    data.models.frontend[ordinal as usize] = path.as_bytes().to_vec();
    let mut model = super::tests::model(3);
    model.source.panel = PanelId::Frontend(ordinal);
    model.source.path = path;
    for name in names {
        let mut record = [0; 35];
        record[..name.len()].copy_from_slice(name.as_bytes());
        record[33] = 1;
        model.records35.push(record);
    }
    let mut builder = Builder::new(Cells::interface_birth(), Arc::new(data));
    builder
        .resources
        .insert_unbound_group_model(&builder.data.models, model, Group::Secondary)
        .unwrap();
    builder
        .resources
        .prepare_group_descriptor(Group::Secondary, ordinal)
        .unwrap();
    builder
}
pub fn group(count: u8) -> PointerGroup {
    PointerGroup {
        enabled: 0,
        blocks_input: 0,
        links: Links::synthetic_draw_order(&(0..count).map(PanelId::Frontend).collect::<Vec<_>>()),
        dwell: None,
        selected: None,
        hovered: None,
        key_target: None,
    }
}
pub fn fonts() -> super::super::case_zero_text::Fonts {
    let mut fonts = super::super::case_zero_text::fixtures::fonts();
    for id in 1..6 {
        fonts.fonts.insert(id, fonts.fonts[&0].clone());
    }
    fonts
}
