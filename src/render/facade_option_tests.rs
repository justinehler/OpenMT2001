use super::*;

#[test]
fn facade_fallback_keeps_secondary_data_and_opaque_diffuse_alpha() {
    let vertices = [[1., 2., 3., 0.2, 0.4, 0.6, 0., 0.]; 3];
    let uv = [[0.25, 0.75]; 3];
    let pixels = [19, 43, 71, 137];
    let mut draw = TexturedDraw {
        diffuse_alpha: None,
        light_keys: None,
        view_projection: None,
        vertices: &vertices,
        specular: None,
        mode: SurfaceMode::FacadeOpaque,
        width: 1,
        height: 1,
        rgba: &pixels,
        mipmaps: false,
        secondary: Some(SecondaryTexture {
            uv: &uv,
            diffuse_alpha: 37,
            width: 1,
            height: 1,
            rgba: &pixels,
            mipmaps: false,
        }),
    };
    let fallback = expand_vertices(&draw).unwrap();
    assert!(fallback.iter().all(|vertex| vertex[13] == 1.));
    assert!(fallback.iter().all(|vertex| vertex[11..13] == uv[0]));
    draw.mode = SurfaceMode::FacadeBlend;
    let enabled = expand_vertices(&draw).unwrap();
    assert!(enabled.iter().all(|vertex| vertex[13] == 37. / 255.));
    for (before, after) in fallback.iter().zip(&enabled) {
        assert_eq!(before[..13], after[..13]);
    }
}

#[test]
fn only_the_facade_pair_can_switch_retained_material_modes() {
    assert!(retained_material_compatible(
        SurfaceMode::FacadeBlend,
        SurfaceMode::FacadeOpaque
    ));
    assert!(retained_material_compatible(
        SurfaceMode::FacadeOpaque,
        SurfaceMode::FacadeBlend
    ));
    assert!(retained_material_compatible(
        SurfaceMode::StaticLit,
        SurfaceMode::StaticLit
    ));
    assert!(!retained_material_compatible(
        SurfaceMode::FacadeBlend,
        SurfaceMode::StaticOpaque
    ));
    assert!(!retained_material_compatible(
        SurfaceMode::FacadeOpaque,
        SurfaceMode::StaticLit
    ));
    assert!(!retained_material_compatible(
        SurfaceMode::Overlay,
        SurfaceMode::FacadeOpaque
    ));
}
