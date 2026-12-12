//! The Buy/Sell page while the auction notice stands in for the offer controls.
use super::*;

fn page_assets() -> Assets {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.tab = ui::synthetic_text_font(6, 9);
    assets.fonts = vec![Surface::solid(); 2];
    assets.bounds = [30., 20., 195., 300.];
    assets.offer_button_tab = ui::synthetic_text_font(6, 9);
    assets.offer_button_fonts = vec![Surface::solid(); 2];
    assets.offer_button_bounds = [75., 126., 141., 136.];
    // Invented glyph strings, one length per caption so each is told apart.
    assets.strings = (0..1408).map(|id| vec![33; 1 + id % 7]).collect();
    assets
}

fn report() -> crate::block_information::Report {
    crate::block_information::Report {
        initialized: true,
        land_rent: vec![vec![]; 52],
        utilities: crate::utility_report::Report {
            groups: std::array::from_fn(|_| vec![]),
            total: [0.; 4],
            projections: [[0.; 4]; 4],
        },
        utility_categories: [1, 2, 3, 4],
        railroad_categories: [5, 6, 7, 8],
        railroads: None,
        owners: [0; 52],
        leases: [0; 52],
        categories: (0..52).map(|_| Some(vec![])).collect(),
        names: vec![b"Alpha Street".to_vec(); 52],
        title_colors: [0; 52],
        businesses: None,
        lease_available: std::array::from_fn(|i| i == 4),
        build_available: [false; 52],
    }
}

/// Vertices of the glyph rows that fall inside `[top, top + 9)`.
fn rows_at(fonts: &[Surface], top: f32) -> usize {
    fonts
        .iter()
        .flat_map(|page| &page.vertices)
        .filter(|v| v[1] >= top && v[1] < top + 9.)
        .count()
}

fn draw(assets: &Assets, view: &crate::utility_report::View) -> Vec<Surface> {
    let mut surfaces = Vec::new();
    let mut fonts = assets.fonts.clone();
    let mut body = assets.ownership_fonts.clone();
    assets
        .offer_rows(&mut surfaces, &mut fonts, &mut body, &report(), 4, view)
        .unwrap();
    fonts
}

fn inspection(visible: u8, action_visible: u8) -> openmt2001::session::property::Inspection {
    openmt2001::session::property::Inspection {
        category: 4,
        owned: false,
        panel: openmt2001::property_offer::Panel {
            visible,
            action_visible,
            ..Default::default()
        },
        submitted: false,
    }
}

#[test]
fn pending_auction_notice_drops_the_price_heading_and_keeps_the_rows_above() {
    let assets = page_assets();
    let page = report_text::LeasePage::new(assets.bounds);
    let owner_row = page.labels[0].0[1];
    let guide_row = page.labels[1].0[1];
    let heading_row = page.labels[2].0[1];

    // Auction pending: the same path the live panel takes (status, then the
    // offer page re-opened, then the worker's reply with the controls closed).
    let mut view = crate::utility_report::View::default();
    view.select(Some(4));
    view.apply_property_status(&[9]);
    view.open_property_offer(4);
    view.apply_property_inspection(4, Ok(inspection(0, 0)));
    assert!(view.property_offer_open());
    assert_eq!(view.selection_caption(), Some(1407));
    let pending = draw(&assets, &view);
    assert!(rows_at(&pending, owner_row) > 0, "owner row stays");
    assert!(rows_at(&pending, guide_row) > 0, "guide price row stays");
    assert_eq!(rows_at(&pending, heading_row), 0, "no price heading");

    // Same block with nothing pending and the controls open: heading is back.
    let mut view = crate::utility_report::View::default();
    view.select(Some(4));
    view.open_property_offer(4);
    view.apply_property_inspection(4, Ok(inspection(1, 1)));
    let open = draw(&assets, &view);
    assert!(rows_at(&open, owner_row) > 0);
    assert!(rows_at(&open, guide_row) > 0);
    assert!(rows_at(&open, heading_row) > 0, "heading with the controls");
}
