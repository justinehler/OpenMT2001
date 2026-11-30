use super::*;

fn triangle() -> OwnedDraw {
    let mut draw = OwnedDraw::texture_page(SurfaceMode::FacadeBlend, 1, 1, vec![255; 4].into());
    draw.vertices = vec![[0.; 8]; 3];
    draw.specular = Some(vec![[0.; 3]; 3]);
    draw.diffuse_alpha = Some(vec![255; 3]);
    draw.secondary = Some(OwnedSecondary {
        uv: vec![[0.; 2]; 3],
        diffuse_alpha: 255,
        width: 1,
        height: 1,
        rgba: vec![255; 4].into(),
        mipmaps: false,
    });
    draw
}

#[test]
fn borrowed_rejects_short_channels_and_invalid_active_counts() {
    for length in [0, 2] {
        for channel in 0..4 {
            let mut draw = triangle();
            match channel {
                0 => draw.vertices.truncate(length),
                1 => draw.specular.as_mut().unwrap().truncate(length),
                2 => draw.diffuse_alpha.as_mut().unwrap().truncate(length),
                3 => draw.secondary.as_mut().unwrap().uv.truncate(length),
                _ => unreachable!(),
            }
            draw.active_vertices = Some(3);
            let borrowed = draw.borrowed();
            assert!(
                borrowed.vertices.is_empty(),
                "channel {channel}, length {length}"
            );
            assert!(borrowed.specular.unwrap().is_empty());
            assert!(borrowed.diffuse_alpha.unwrap().is_empty());
            assert!(borrowed.secondary.unwrap().uv.is_empty());
            // Geometry remains available for a later producer repair.
            assert_eq!(draw.active_vertices, Some(3));
        }
    }
}

#[test]
fn borrowed_respects_culling_and_absent_channel_defaults() {
    let mut draw = triangle();
    draw.active_vertices = Some(2);
    let borrowed = draw.borrowed();
    assert_eq!(borrowed.vertices.len(), 2);
    assert_eq!(borrowed.specular.unwrap().len(), 2);
    assert_eq!(borrowed.diffuse_alpha.unwrap().len(), 2);
    assert_eq!(borrowed.secondary.unwrap().uv.len(), 2);
    draw.set_visible(false);
    assert!(draw.borrowed().vertices.is_empty());
    draw.set_visible(true);
    assert_eq!(draw.borrowed().vertices.len(), 3);
    draw.specular = None;
    draw.diffuse_alpha = None;
    draw.secondary = None;
    draw.mode = SurfaceMode::StaticOpaque;
    let borrowed = draw.borrowed();
    assert_eq!(borrowed.vertices.len(), 3);
    assert!(borrowed.specular.is_none());
    assert!(borrowed.diffuse_alpha.is_none());
    assert!(borrowed.secondary.is_none());
}
