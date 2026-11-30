use super::*;

#[test]
fn repeated_normals_preserve_scalar_lighting_bytes_and_order() {
    let mut normals = vec![[0., 1., 0.]; 18];
    normals.extend([[1., 0., 0.]; 12]);
    normals.extend([[-1., 0., 0.]; 6]);
    normals.extend([[0., 0., 1.], [-0., 0., 1.], [0., 0., 1.]]);
    let retained = LightingNormals::from(normals.clone());
    assert_eq!(retained.len(), normals.len());
    assert_eq!(retained.runs.len(), 6);
    assert_eq!(
        retained
            .iter()
            .map(|n| n.map(f32::to_bits))
            .collect::<Vec<_>>(),
        normals
            .iter()
            .map(|n| n.map(f32::to_bits))
            .collect::<Vec<_>>()
    );
    assert!(LightingNormals::from(Vec::new()).runs.is_empty());
    let mut draw = OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, vec![255; 4].into());
    draw.vertices = (0..normals.len() * 2 + 3)
        .map(|i| [i as f32, 2., 3., 0.1, 0.2, 0.3, 0.4, 0.5])
        .collect();
    draw.specular = Some(vec![[0.6, 0.7, 0.8]; draw.vertices.len()]);
    let pose = crate::street_furniture::Pose {
        position: [20., 0., -10.],
        yaw: 90.,
    };
    for runtime in [
        None,
        Some((
            7,
            BuildingPose {
                translation: [1.; 3],
                scale: [0.5, 0.75, 0.6],
            },
        )),
    ] {
        let spans = [
            CityLightingSpan {
                key: (0, 0),
                draw: 0,
                start: 0,
                inputs: CityLightingInputs::Normals(normals.clone().into()),
                runtime,
            },
            CityLightingSpan {
                key: (0, 0),
                draw: 0,
                start: normals.len(),
                inputs: CityLightingInputs::Constant {
                    color: 0xff123456,
                    count: 3,
                },
                runtime: None,
            },
            CityLightingSpan {
                key: (0, 0),
                draw: 0,
                start: normals.len() + 3,
                inputs: CityLightingInputs::OrientedNormals {
                    normals: normals.clone().into(),
                    pose,
                },
                runtime: None,
            },
        ];
        for sun in [[0.3, 0.8, 0.4], [-0.4, -0.7, 0.2]] {
            for diffuse in [0xff203040, 0xffe0d0b0] {
                let palette = crate::lighting::Palette::new(diffuse, 0xff102030, diffuse, 0, 1.2);
                let mut expected = draw.clone();
                let rgb =
                    |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
                for (start, direction) in [
                    (0, runtime.map_or(sun, |(_, pose)| pose.sunlight(sun))),
                    (normals.len() + 3, pose.sunlight(sun)),
                ] {
                    for (offset, &normal) in normals.iter().enumerate() {
                        let [diffuse, specular] = palette.shade_static(normal, direction).unwrap();
                        expected.vertices[start + offset][3..6].copy_from_slice(&rgb(diffuse));
                        expected.specular.as_mut().unwrap()[start + offset] = rgb(specular);
                    }
                }
                let mut actual = [draw.clone()];
                assert_eq!(
                    relight_city(&mut actual, &spans, &palette, sun).unwrap(),
                    [0]
                );
                assert_eq!(
                    bytemuck::cast_slice::<_, u8>(&actual[0].vertices),
                    bytemuck::cast_slice::<_, u8>(&expected.vertices)
                );
                assert_eq!(
                    bytemuck::cast_slice::<_, u8>(actual[0].specular.as_ref().unwrap()),
                    bytemuck::cast_slice::<_, u8>(expected.specular.as_ref().unwrap())
                );
            }
        }
    }
}

#[test]
fn invalid_lighting_run_keeps_every_draw_unchanged() {
    let mut draw = OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, vec![255; 4].into());
    draw.vertices = vec![[0.125; 8]; 6];
    draw.specular = Some(vec![[0.25; 3]; 6]);
    let palette = crate::lighting::Palette::new(0xfff0d0b0, 0xff102030, 0xfff0d0b0, 0, 1.);
    let spans = [
        CityLightingSpan {
            key: (0, 0),
            draw: 0,
            start: 0,
            inputs: CityLightingInputs::Normals(vec![[0., 1., 0.]; 3].into()),
            runtime: None,
        },
        CityLightingSpan {
            key: (0, 0),
            draw: 0,
            start: 3,
            inputs: CityLightingInputs::Normals(vec![[f32::NAN, 0., 0.]; 3].into()),
            runtime: None,
        },
    ];
    let mut actual = [draw.clone()];
    assert!(relight_city(&mut actual, &spans, &palette, [0., 1., 0.]).is_err());
    assert_eq!(actual[0].vertices, draw.vertices);
    assert_eq!(actual[0].specular, draw.specular);
}
