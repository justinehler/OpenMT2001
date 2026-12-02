use super::*;

#[test]
fn save_name_modal_uses_the_native_backdrop_and_input_palette() {
    use openmt2001::gameplay_values::panels::{SAVE_NAME_BACKDROP, SAVE_NAME_INPUT_FILL};
    let assets = scroll_test_support::synthetic_assets();
    let view = View {
        visible: true,
        modal: Some(Modal::Name),
        name: "Zilven".into(),
        ..Default::default()
    };
    let mut shapes = Surface::solid();
    let mut fonts = vec![Surface::solid(); 4];
    assets
        .paint_name_modal(&mut shapes, &mut fonts, &view, None)
        .unwrap();
    let rectangles = solid_rects(&shapes);
    assert!(
        rectangles.contains(&(NAME_MODAL, SAVE_NAME_BACKDROP)),
        "native modal backdrop opacity"
    );
    assert!(
        rectangles.contains(&(NAME_INPUT, SAVE_NAME_INPUT_FILL)),
        "native input blue fill"
    );
}
