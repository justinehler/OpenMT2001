use super::*;

fn bounds(id: u32, x: f32, z: f32, half: f32) -> QueryBox {
    QueryBox {
        id,
        center: [x, 0., z],
        radius: half * 1.733,
        bounds: std::array::from_fn(|i| {
            [
                x + if i & 1 == 0 { -half } else { half },
                if i & 2 == 0 { -half } else { half },
                z + if i & 4 == 0 { -half } else { half },
            ]
        }),
    }
}
fn categories() -> Vec<QueryCategory> {
    vec![
        QueryCategory {
            bounds: bounds(7, 0., 30., 6.),
            visible: true,
            buildings: vec![bounds(70, 0., 25., 3.)],
        },
        QueryCategory {
            bounds: bounds(8, 0., 60., 6.),
            visible: true,
            buildings: vec![bounds(80, 0., 55., 3.), bounds(81, 0., 50., 3.)],
        },
    ]
}
fn query(
    categories: &[QueryCategory],
    selected: Option<usize>,
    mode: HoverMode,
    strategic: bool,
) -> Option<QueryHit> {
    hover_mode(
        &QueryProjection::new(640., 480., 45., 4., 3000.).unwrap(),
        &PickingBoxFaces::authored(),
        categories,
        selected,
        [320, 240],
        mode,
        strategic,
    )
    .unwrap()
}
#[test]
fn explicit_block_filters_before_competition_in_both_views() {
    let categories = categories();
    for strategic in [false, true] {
        assert_eq!(
            query(&categories, Some(0), HoverMode::Blocks(Some(8)), strategic),
            Some(QueryHit {
                category: 1,
                building: None
            })
        );
        assert_eq!(
            query(&categories, Some(0), HoverMode::Blocks(Some(99)), strategic),
            None
        );
    }
}
#[test]
fn ordinary_wildcard_block_excludes_selected_and_all_buildings() {
    let categories = categories();
    assert_eq!(
        query(&categories, Some(0), HoverMode::Blocks(None), false),
        Some(QueryHit {
            category: 1,
            building: None
        })
    );
    assert_eq!(
        query(&categories[..1], Some(0), HoverMode::Blocks(None), false),
        None
    );
    assert_eq!(
        query(&categories, None, HoverMode::Blocks(None), true),
        None
    );
}
#[test]
fn ordinary_building_mode_queries_only_selected_property_and_runtime_id() {
    let categories = categories();
    assert_eq!(
        query(
            &categories,
            Some(1),
            HoverMode::SelectedBuildings(None),
            false
        ),
        Some(QueryHit {
            category: 1,
            building: Some(1)
        })
    );
    assert_eq!(
        query(
            &categories,
            Some(1),
            HoverMode::SelectedBuildings(Some(80)),
            false
        ),
        Some(QueryHit {
            category: 1,
            building: Some(0)
        })
    );
    assert_eq!(
        query(
            &categories,
            Some(1),
            HoverMode::SelectedBuildings(Some(70)),
            false
        ),
        None
    );
    assert_eq!(
        query(&categories, None, HoverMode::SelectedBuildings(None), false),
        None
    );
    let mut hidden = categories;
    hidden[1].visible = false;
    assert_eq!(
        query(&hidden, Some(1), HoverMode::SelectedBuildings(None), false),
        None
    );
}
#[test]
fn strategic_building_mode_keeps_property_scan_and_building_id_filter() {
    let categories = categories();
    assert_eq!(
        query(
            &categories,
            None,
            HoverMode::SelectedBuildings(Some(70)),
            true
        ),
        Some(QueryHit {
            category: 0,
            building: Some(0)
        })
    );
    assert_eq!(
        query(
            &categories,
            None,
            HoverMode::SelectedBuildings(Some(80)),
            true
        ),
        Some(QueryHit {
            category: 0,
            building: None
        })
    );
}
#[test]
fn restrictions_precede_shift_person_pool_and_disabled_performs_no_query() {
    for mode in [
        HoverMode::Blocks(None),
        HoverMode::Blocks(Some(8)),
        HoverMode::SelectedBuildings(None),
        HoverMode::SelectedBuildings(Some(80)),
        HoverMode::Disabled,
    ] {
        assert!(!mode.person_pool(false, true));
        assert!(!mode.person_pool(true, true));
    }
    assert!(HoverMode::Unrestricted(None).person_pool(false, true));
    assert!(!HoverMode::Unrestricted(None).person_pool(true, true));
    let mut invalid = categories();
    invalid[0].bounds.center[0] = f32::NAN;
    assert_eq!(query(&invalid, Some(0), HoverMode::Disabled, false), None);
}

#[test]
fn disabled_common_gate_retains_previous_hover_without_running_picker() {
    let previous = Some(QueryHit {
        category: 1,
        building: Some(0),
    });
    assert_eq!(
        HoverMode::Disabled.update_hover(previous, || panic!("disabled picker ran")),
        previous
    );
    assert_eq!(
        HoverMode::Blocks(Some(8)).update_hover(previous, || None),
        None
    );
}
