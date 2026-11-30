use super::*;

fn bounds(id: u32, x: f32, z: f32) -> QueryBox {
    QueryBox {
        id,
        bounds: std::array::from_fn(|i| {
            [
                x + if i & 1 == 0 { -10. } else { 10. },
                if i & 2 == 0 { -10. } else { 10. },
                z + if i & 4 == 0 { -10. } else { 10. },
            ]
        }),
        center: [x, 0., z],
        radius: 18.,
    }
}

fn city() -> Vec<QueryCategory> {
    [50., 150.]
        .into_iter()
        .enumerate()
        .map(|(id, z)| QueryCategory {
            bounds: bounds(id as u32 + 7, 0., z),
            visible: true,
            buildings: vec![bounds(40 + id as u32, 0., z)],
        })
        .collect()
}

fn pick(
    categories: &[QueryCategory],
    selected: Option<usize>,
    restriction: Restriction,
) -> Option<QueryHit> {
    restricted_hover(
        &QueryProjection::new(640., 480., 45., 4., 3000.).unwrap(),
        &PickingBoxFaces::authored(),
        categories,
        selected,
        [320, 240],
        restriction,
        false,
    )
    .unwrap()
}

#[test]
fn fixed_block_ignores_other_blocks_and_never_picks_a_building() {
    let mut categories = city();
    assert_eq!(
        pick(&categories, None, Restriction::Block(Some(8))),
        Some(QueryHit {
            category: 1,
            building: None
        })
    );
    categories[1].bounds = bounds(8, 200., 150.);
    assert_eq!(pick(&categories, None, Restriction::Block(Some(8))), None);
    assert_eq!(pick(&categories, None, Restriction::Block(Some(99))), None);
}

#[test]
fn block_minus_one_excludes_committed_category_and_buildings() {
    let categories = city();
    assert_eq!(
        pick(&categories, Some(0), Restriction::Block(None)),
        Some(QueryHit {
            category: 1,
            building: None
        })
    );
    assert_eq!(
        pick(&categories[..1], Some(0), Restriction::Block(None)),
        None
    );
    assert_eq!(
        pick(&categories, None, Restriction::Block(None)),
        Some(QueryHit {
            category: 0,
            building: None
        })
    );
}

#[test]
fn building_only_requires_visible_committed_property() {
    let mut categories = city();
    assert_eq!(pick(&categories, None, Restriction::Building(None)), None);
    assert_eq!(
        pick(&categories, Some(1), Restriction::Building(None)),
        Some(QueryHit {
            category: 1,
            building: Some(0)
        })
    );
    categories[1].buildings.clear();
    assert_eq!(
        pick(&categories, Some(1), Restriction::Building(None)),
        None
    );
    categories[1].buildings.push(bounds(41, 0., 150.));
    categories[1].visible = false;
    assert_eq!(
        pick(&categories, Some(1), Restriction::Building(None)),
        None
    );
}

#[test]
fn building_id_filter_runs_before_nearest_query() {
    let mut categories = city();
    categories[1].buildings.insert(0, bounds(99, 0., 75.));
    assert_eq!(
        pick(&categories, Some(1), Restriction::Building(Some(41))),
        Some(QueryHit {
            category: 1,
            building: Some(1)
        })
    );
    assert_eq!(
        pick(&categories, Some(1), Restriction::Building(Some(40))),
        None
    );
}

#[test]
fn cleared_restriction_restores_ordinary_property_and_building_queries() {
    let categories = city();
    assert_eq!(pick(&categories, None, Restriction::Building(None)), None);
    assert_eq!(
        pick(&categories, None, Restriction::None),
        Some(QueryHit {
            category: 0,
            building: Some(0)
        })
    );
}

#[test]
fn strategic_fixed_block_does_not_return_its_building() {
    let projection = QueryProjection::new(640., 480., 45., 4., 3000.).unwrap();
    assert_eq!(
        restricted_hover(
            &projection,
            &PickingBoxFaces::authored(),
            &city(),
            None,
            [320, 240],
            Restriction::Block(Some(8)),
            true
        )
        .unwrap(),
        Some(QueryHit {
            category: 1,
            building: None
        })
    );
}
