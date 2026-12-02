use super::*;

#[test]
fn block_period_band_follows_arrows_on_both_reports_and_periods() {
    use crate::block_information::business::{Report, Row};
    let mut assets = people_entry_tests::synthetic_assets();
    // Deliberately invented, unequal dimensions exercise bank choice and truncation.
    assets.period_arrows = [[11, 13], [27, 31], [47, 53]].map(|[width, height]| {
        std::array::from_fn(|direction| {
            std::array::from_fn(|phase| {
                let mut image = Surface::solid();
                image.width = width;
                image.height = height;
                image.pixels = vec![width as u8, direction as u8, phase as u8, 255];
                image
            })
        })
    });
    assets.period_bounds = [[41., 65., 52., 78.], [162., 65., 173., 78.]];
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
        build_available: [false; 52],
        businesses: None,
    };
    // With bounds [30,20,195,300], the invented banks normalize to
    // 11x13, 21x24 and 29x33. Expectations are explicit, not helper output.
    for (display, bank, arrows, band) in [
        (
            [800, 600],
            1,
            [[51., 65., 72., 89.], [132., 65., 153., 89.]],
            [53., 67., 137., 87.],
        ),
        (
            [1024, 768],
            2,
            [[59., 65., 88., 98.], [108., 65., 137., 98.]],
            [61., 67., 113., 96.],
        ),
        (
            [640, 480],
            0,
            [[41., 65., 52., 78.], [162., 65., 173., 78.]],
            [43., 67., 167., 76.],
        ),
        (
            [1600, 1200],
            1,
            [[51., 65., 72., 89.], [132., 65., 153., 89.]],
            [53., 67., 137., 87.],
        ),
        (
            [1280, 960],
            0,
            [[41., 65., 52., 78.], [162., 65., 173., 78.]],
            [43., 67., 167., 76.],
        ),
    ] {
        assert!(assets.update_city_header(display));
        assert!(!assets.update_city_header(display));
        assert_eq!(assets.period_bounds, arrows, "{display:?}");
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
                        let mut expected = Surface::solid();
                        expected.rect(band, [report_text::PEOPLE_BACKING_COLOR; 4]);
                        assert_eq!(
                            surfaces.iter().any(|s| s.vertices == expected.vertices),
                            !empty && tab != 4
                        );
                        if !empty && tab != 4 {
                            assert_eq!(surfaces[0].vertices, expected.vertices);
                            assert_eq!(surfaces[0].alpha, expected.alpha);
                            for i in 0..2 {
                                let [l, t, r, b] = arrows[i];
                                assert_eq!(
                                    surfaces[i + 1].pixels,
                                    assets.period_arrows[bank][i][0].pixels
                                );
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
}
