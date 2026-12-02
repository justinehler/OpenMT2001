use super::*;

#[test]
fn resident_report_paints_the_separate_monetary_heading_before_cash() {
    let mut assets = crate::locator::people_entry_tests::synthetic_assets();
    assets.bounds = [30., 40., 190., 300.];
    assets.property_title_text_bounds = [40., 6., 180., 24.];
    assets.rights_tab = ui::synthetic_text_font(3, 5);
    assets.rights_fonts = vec![Surface::solid()];
    assets.tab = ui::synthetic_text_font(4, 6);
    assets.fonts = vec![Surface::solid()];
    assets.strings = vec![vec![]; 2300];
    assets.text_palette[0] = 0xff527bac;
    assets.text_palette[report_text::VALUE_PALETTE] = 0xff946231;
    let heading = b"Zamphoric";
    assets.strings[openmt2001::gameplay_values::panels::RESIDENT_MONETARY_HEADING as usize] =
        heading.iter().map(|b| b - 32).collect();
    let report = openmt2001::citizen::Report {
        name: [1, 2],
        age: None,
        class: None,
        activity: 3,
        home: None,
        workplace: None,
        home_amount: None,
        cash: Some(17.25),
        desires: vec![],
    };
    let (surfaces, _, _) = assets.citizen_surfaces(&report, 0).unwrap();
    let layout = report_text::Layout {
        bounds: [30., 60., 189., 300.],
    };
    let [l, t, r, b] = layout.line(3, false);
    assert_eq!(
        crate::save_dialog::glyphs_in(&surfaces, [l - 1., t - 1., r, b], assets.text_palette[0]),
        heading.len(),
        "paint a standalone heading after resident identity/activity rows"
    );
    let [l, t, r, b] = layout.line(4, true);
    assert!(
        crate::save_dialog::glyphs_in(
            &surfaces,
            [l - 1., t - 1., r, b],
            assets.text_palette[report_text::VALUE_PALETTE]
        ) > 0,
        "cash follows on its own row"
    );
}
