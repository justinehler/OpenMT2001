use super::*;

#[test]
fn block_period_band_follows_arrows_on_both_reports_and_periods() {
    use crate::block_information::business::{Report, Row};
    let mut assets = people_entry_tests::synthetic_assets();
    assets.period_bounds = [[41., 57., 53., 73.], [153., 57., 165., 73.]];
    assets.strings = vec![vec![1]; 1200];
    assets.tab = vec![0; 4 + 128 * 44];
    assets.tab[..4].copy_from_slice(&128u32.to_le_bytes());
    assets.text_palette = [0xffffffff; 18];
    let mut report = crate::block_information::Report {
        initialized: true,
        land_rent: vec![vec![]],
        utilities: crate::utility_report::Report {
            groups: Default::default(),
            total: [0.; 4],
            projections: [[0.; 4]; 4],
        },
        utility_categories: [0; 4],
        railroad_categories: [0; 4],
        railroads: None,
        owners: [0; 52],
        leases: [0; 52],
        categories: vec![Some(vec![])],
        names: vec![],
        title_colors: [0; 52],
        lease_available: [false; 52],
        businesses: None,
    };
    for empty in [false, true] {
        let rows = vec![if empty { Row::Empty } else { Row::Blank }];
        report.businesses = Some(Report {
            profit: [vec![rows.clone()], vec![rows.clone()]],
            efficiency: [vec![rows.clone()], vec![rows.clone()]],
            value: vec![rows],
        });
        for tab in [2, 3, 4] {
            for previous in [false, true] {
                let mut state = crate::utility_report::View::default();
                state.property_tab = tab;
                state.previous_profit = previous;
                state.previous_efficiency = previous;
                let mut surfaces = vec![];
                assets
                    .business_rows(
                        &mut surfaces,
                        &mut [Surface::solid(), Surface::solid()],
                        &report,
                        0,
                        &state,
                    )
                    .unwrap();
                {
                    let [l, t, _, b] = assets.period_bounds[0];
                    let mut expected = Surface::solid();
                    expected.rect(
                        [l + 2., t + 2., assets.period_bounds[1][0] + 5., b - 2.],
                        [report_text::PEOPLE_BACKING_COLOR; 4],
                    );
                    assert_eq!(
                        surfaces.iter().any(|s| s.vertices == expected.vertices),
                        !empty && tab != 4
                    );
                    if !empty && tab != 4 {
                        assert_eq!(surfaces[0].vertices, expected.vertices);
                        assert_eq!(surfaces[0].alpha, expected.alpha);
                        for i in 0..2 {
                            let [l, t, r, b] = assets.period_bounds[i];
                            assert!(
                                surfaces[i + 1]
                                    .vertices
                                    .iter()
                                    .all(|v| (l..=r).contains(&v[0]) && (t..=b).contains(&v[1]))
                            );
                        }
                    }
                }
            }
        }
    }
}
