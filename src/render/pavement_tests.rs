use super::*;

#[test]
fn pavement_names_precede_both_lamp_pool_passes() {
    // Synthetic retained draw list; no adapter or supplied assets are needed.
    let city = [
        SurfaceMode::Sky,
        SurfaceMode::StaticLit,
        SurfaceMode::TreeFoliage,
        SurfaceMode::LightPoolVolume,
        SurfaceMode::LightPoolGlow,
        SurfaceMode::LightHalos,
    ];
    let names = [SurfaceMode::StaticLit; 2];
    let ordered = pavement_draw_order(&city, &names, |&mode| mode).collect::<Vec<_>>();
    assert_eq!(ordered.len(), city.len() + names.len());
    assert!(std::ptr::eq(ordered[3], &names[0]));
    assert!(std::ptr::eq(ordered[4], &names[1]));
    assert!(std::ptr::eq(ordered[5], &city[3]));
    assert!(std::ptr::eq(ordered[6], &city[4]));
    // Every original city draw still appears exactly once, in its old order.
    assert_eq!(
        ordered
            .into_iter()
            .filter(|draw| !names.iter().any(|name| std::ptr::eq(*draw, name)))
            .collect::<Vec<_>>(),
        city.iter().collect::<Vec<_>>()
    );
}

#[test]
fn pavement_names_keep_overlay_order_when_no_pools_exist() {
    let city = [SurfaceMode::StaticLit, SurfaceMode::TreeFoliage];
    let names = [SurfaceMode::StaticLit];
    let ordered = pavement_draw_order(&city, &names, |&mode| mode).collect::<Vec<_>>();
    assert!(std::ptr::eq(ordered[0], &city[0]));
    assert!(std::ptr::eq(ordered[1], &city[1]));
    assert!(std::ptr::eq(ordered[2], &names[0]));
    assert_eq!(ordered.len(), 3);
}

#[test]
fn pavement_names_precede_glow_when_volume_pass_is_absent() {
    let city = [SurfaceMode::StaticLit, SurfaceMode::LightPoolGlow];
    let names = [SurfaceMode::StaticLit];
    let ordered = pavement_draw_order(&city, &names, |&mode| mode).collect::<Vec<_>>();
    assert!(std::ptr::eq(ordered[1], &names[0]));
    assert!(std::ptr::eq(ordered[2], &city[1]));
}
