use super::{CaptionAdmission, CaptionHover};
use openmt2001::{board::Block, tutorial_two_interaction::State};

fn block(id: usize, x: f32) -> Block {
    Block {
        id,
        name: format!("Block {id}"),
        text_id: id as u32,
        kind: 0,
        center: [x, 0.],
        size: [80.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    }
}

#[test]
fn tutorial_caption_hover_restriction_disabled_and_modal_retention() {
    let bounds = [0., 0., 120., 100.];
    let blocks = [block(7, -100.), block(8, 100.)];
    let mut hover = CaptionHover::default();
    let mut admission = CaptionAdmission::default();
    let first = Some([100, 100]);
    let second = Some([140, 100]);
    assert_eq!(
        hover.update(bounds, &blocks, first, admission),
        Some((0, [50, 50]))
    );
    admission.picking.enable_block_picking(Some(8));
    assert_eq!(hover.update(bounds, &blocks, first, admission), None);
    let retained = hover.update(bounds, &blocks, second, admission);
    assert_eq!(retained, Some((1, [70, 50])));
    admission.modal = true;
    assert_eq!(
        hover.update(bounds, &blocks, first, admission),
        Some((1, [50, 50]))
    );
    admission.modal = false;
    admission.disabled = true;
    assert_eq!(
        hover.update(bounds, &blocks, first, admission),
        Some((1, [50, 50]))
    );
    admission.disabled = false;
    assert_eq!(hover.update(bounds, &blocks, first, admission), None);
    admission.picking.enable_block_picking(None);
    assert_eq!(hover.update(bounds, &blocks, second, admission), None);
    admission.picking = State::default();
    assert_eq!(
        hover.update(bounds, &blocks, first, admission),
        Some((0, [50, 50]))
    );
    assert_eq!(hover.update(bounds, &blocks, None, admission), None);
    let mut hidden = blocks;
    hidden[0].flags = 1;
    assert_eq!(hover.update(bounds, &hidden, first, admission), None);
}

/// Called with the live status from the shipped Tutorial 2 Navigator prompt.
pub(crate) fn assert_tutorial_two(
    status: &crate::live_host::Status,
    bounds: [f32; 4],
    blocks: &[Block],
) {
    let admission = CaptionAdmission::from_status(Some(status), false);
    assert!(!admission.disabled);
    let point = |block: &Block| {
        let origin = super::origin(bounds);
        [
            ((origin[0] + block.center[0] * 0.1) * 2.) as i32,
            ((origin[1] - block.center[1] * 0.1) * 2.) as i32,
        ]
    };
    let mut hover = CaptionHover::default();
    let permitted = blocks.iter().position(|b| b.id == 8).unwrap();
    let allowed = hover.update(bounds, blocks, Some(point(&blocks[permitted])), admission);
    assert_eq!(allowed.map(|(i, _)| i), Some(permitted));
    for forbidden in blocks.iter().filter(|b| b.flags & 1 == 0 && b.id != 8) {
        assert_eq!(
            hover.update(bounds, blocks, Some(point(forbidden)), admission),
            None
        );
    }
    let retained = hover.update(bounds, blocks, Some(point(&blocks[permitted])), admission);
    let other = blocks
        .iter()
        .find(|b| b.flags & 1 == 0 && b.id != 8)
        .unwrap();
    let modal = CaptionAdmission::from_status(Some(status), true);
    assert_eq!(
        hover.update(bounds, blocks, Some(point(other)), modal),
        retained.map(|(category, _)| (category, point(other).map(|v| v / 2)))
    );
    let mut disabled_status = status.clone();
    disabled_status
        .tutorial_enabled_controls
        .retain(|&id| id != 103);
    let disabled = CaptionAdmission::from_status(Some(&disabled_status), false);
    assert!(disabled.disabled);
    assert_eq!(
        hover.update(bounds, blocks, Some(point(other)), disabled),
        retained.map(|(category, _)| (category, point(other).map(|v| v / 2)))
    );
}

#[test]
fn construction_window_retains_inside_map_but_retests_after_leaving() {
    let bounds = [0., 0., 120., 100.];
    let blocks = [block(7, -100.), block(8, 100.)];
    let mut hover = CaptionHover::default();
    let ordinary = CaptionAdmission::from_status(None, false);
    let construction = CaptionAdmission::from_status(None, true);
    assert_eq!(
        hover.update(bounds, &blocks, Some([100, 100]), ordinary),
        Some((0, [50, 50]))
    );
    assert_eq!(
        hover.update(bounds, &blocks, Some([140, 100]), construction),
        Some((0, [70, 50]))
    );
    assert_eq!(hover.update(bounds, &blocks, None, construction), None);
    assert_eq!(
        hover.update(bounds, &blocks, Some([140, 100]), ordinary),
        Some((1, [70, 50]))
    );
}
