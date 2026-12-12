//! Synthetic witnesses for simulation geometry; no original assets are needed.
use openmt2001::{
    build_file::{BuildingLayer, OutlinePoint},
    building_pool,
    geometry::{self, FacadePoint, PreparedLayer},
    pe::PeImage,
    x87::Precision,
};
#[path = "support/building_image.rs"]
mod building_image;

fn layer(positions: &[[f32; 2]], edge: i32) -> PreparedLayer {
    PreparedLayer {
        flags: 0,
        base: 0.,
        height: 1.,
        kind: 0,
        repetitions: 1,
        parameters: [0.; 2],
        surface: 0,
        points: positions
            .iter()
            .enumerate()
            .map(|(i, &position)| FacadePoint {
                position,
                edge,
                group: 0,
                u: i as f32,
                repetitions: 1.,
            })
            .collect(),
    }
}

#[test]
fn building_center_keeps_y_origin_until_the_coordinate_store() {
    let bytes = building_image::fixture();
    let image = PeImage::parse(&bytes).unwrap();
    let tiny = 2f32.powi(-50);
    let mut category = [0; 0x17c];
    for at in [0xe0, 0xe4] {
        category[at..at + 4].copy_from_slice(&tiny.to_le_bytes());
    }
    let origin = f64::from(tiny) - 35.;
    let binary64 = ((40. + origin + (30. + origin)) * 0.5) as f32;
    assert_eq!(binary64, 0.);
    assert_eq!(
        building_pool::center(&category, [3; 4], &image).unwrap(),
        [0., tiny]
    );
    assert_eq!(
        building_pool::center_with_precision(&category, [3; 4], &image, Precision::Pc53).unwrap(),
        [0.; 2]
    );
}

#[test]
fn marked_entrance_keeps_the_sum_through_scaling() {
    let large = f32::from_bits(0x3f80_0002);
    let tiny = 2f32.powi(-60);
    let layers = [layer(&[[large; 2], [tiny; 2]], 10)];
    let binary64 = ((f64::from(large) + f64::from(tiny)) * 5.) as f32;
    assert_eq!(binary64.to_bits(), 0x40a0_0002);
    let extended = geometry::entrance_positions(&layers).unwrap();
    assert_eq!(
        extended[0].map(f32::to_bits),
        [0x40a0_0003, 6f32.to_bits(), 0x40a0_0003]
    );
    assert_eq!(
        geometry::entrance_positions_with_precision(&layers, Precision::Pc53).unwrap()[0][0],
        binary64
    );
}

#[test]
fn fallback_entrance_keeps_the_unspilled_initial_z_maximum() {
    let large = f32::from_bits(0x3f80_0002);
    let tiny = 2f32.powi(-60);
    let layers = [layer(&[[0., large], [0., tiny]], 0)];
    let min_z = (f64::from(tiny) * 10.) as f32;
    let max_z = f64::from(large) * 10.;
    let binary64 = ((f64::from(min_z) + max_z) * 0.5) as f32;
    assert_eq!(binary64.to_bits(), 0x40a0_0002);
    assert_eq!(
        geometry::entrance_positions(&layers).unwrap()[0][2].to_bits(),
        0x40a0_0003
    );
    assert_eq!(
        geometry::entrance_positions_with_precision(&layers, Precision::Pc53).unwrap()[0][2],
        binary64
    );
}

#[test]
fn profile_point_removal_compares_the_retained_slope_difference() {
    let tolerance = 0.01f32;
    let tiny = 2f32.powi(-60);
    let binary64 = f64::from(tolerance) - f64::from(tiny);
    assert_eq!(binary64, f64::from(tolerance));
    let layer = BuildingLayer {
        base: 0.,
        height: 1.,
        repetitions: 1,
        kind: 0,
        surface: 0,
        repeat_weight: 0,
        flags: 0,
        parameters: [0; 2],
        outline: [[-tolerance, 0.], [0.; 2], [tiny, 0.]]
            .map(|position| OutlinePoint {
                position,
                attributes: [10, 0],
            })
            .to_vec(),
    };
    let layers = [layer];
    let extended = geometry::prepare(&layers);
    let binary64 = geometry::prepare_with_precision(&layers, Precision::Pc53);
    assert_eq!(extended[0].points.len(), 2);
    assert_eq!(binary64[0].points.len(), 3);
    assert_eq!(geometry::entrance_positions(&extended).unwrap().len(), 1);
    assert_eq!(geometry::entrance_positions(&binary64).unwrap().len(), 2);
}

#[test]
fn category_bounds_retains_squared_radius_in_caller_precision() {
    struct TallGeometry(f32);
    impl building_pool::GeometryBinding for TallGeometry {
        fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
            Ok(())
        }
        fn model_height(&mut self, _: u32) -> Result<f32, String> {
            Ok(self.0)
        }
    }
    let height = f32::from_bits(0x5080_0800);
    for (precision, expected) in [
        (Precision::Pc53, 0x6080_1000u32),
        (Precision::Pc64, 0x6080_1001),
    ] {
        let mut category = [0u8; 0x17c];
        let mut records = vec![[0u8; 916]; 600];
        building_pool::reset(&mut records, &mut [0; 916]).unwrap();
        records[0][0x3f] = 1;
        records[0][0x7c..0x80].copy_from_slice(&1u32.to_le_bytes());
        records[0][8] = 1;
        building_pool::bind_category_with_precision(
            &mut category,
            &mut records,
            0,
            0x591318,
            0x617628,
            &mut TallGeometry(height),
            precision,
        )
        .unwrap();
        assert_eq!(
            u32::from_le_bytes(category[0x154..0x158].try_into().unwrap()),
            expected
        );
    }
}

#[test]
fn layer_merging_compares_retained_top_and_spilled_unit_height() {
    let outline = |edge| {
        [[0., 0.], [1., 0.]]
            .map(|position| OutlinePoint {
                position,
                attributes: [edge, 0],
            })
            .to_vec()
    };
    let make = |base, height, repetitions| BuildingLayer {
        base,
        height,
        repetitions,
        kind: 0,
        surface: 0,
        repeat_weight: 0,
        flags: 0,
        parameters: [0; 2],
        outline: outline(1),
    };

    // Spilled f32 unit_height (1/3 as f32) does not equal the retained quotient 1/3.
    let non_dyadic = [make(0., 1., 3), make(1., 1., 3)];
    for precision in [Precision::Pc53, Precision::Pc64] {
        let prepared = geometry::prepare_with_precision(&non_dyadic, precision);
        assert_eq!(prepared[1].points[0].edge, 1);
        assert_eq!(prepared[0].points[0].repetitions, 3.);
    }

    // Exact dyadic unit_height (3/3 = 1.0) merges in both precision domains.
    let dyadic = [make(0., 3., 3), make(3., 3., 3)];
    for precision in [Precision::Pc53, Precision::Pc64] {
        let prepared = geometry::prepare_with_precision(&dyadic, precision);
        assert_eq!(prepared[1].points[0].edge, -1);
        assert_eq!(prepared[0].points[0].repetitions, 6.);
    }

    // Retained top = (height / repetitions) * repetitions + base distinguishes PC53 from PC64.
    let tiny = 2f32.powi(-55);
    let layers = [make(1., tiny, 1), make(1., tiny, 1)];
    let pc53 = geometry::prepare_with_precision(&layers, Precision::Pc53);
    let pc64 = geometry::prepare_with_precision(&layers, Precision::Pc64);
    assert_eq!(pc53[1].points[0].edge, -1);
    assert_eq!(pc53[0].points[0].repetitions, 2.);
    assert_eq!(pc64[1].points[0].edge, 1);
    assert_eq!(pc64[0].points[0].repetitions, 1.);
}
