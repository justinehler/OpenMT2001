//! `relight_city` against the straightforward per-vertex shading it replaced.
use super::*;

fn reference_relight_city<'a>(
    draws: &mut [OwnedDraw],
    spans: impl IntoIterator<Item = &'a CityLightingSpan>,
    palette: &crate::lighting::Palette,
    sun: [f32; 3],
    eye: [f32; 3],
) -> Result<Vec<usize>, String> {
    let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
    // Compute and validate every affected span before changing any city colors.
    let mut pending = Vec::new();
    for span in spans {
        let draw = draws
            .get(span.draw)
            .ok_or("retained lighting draw missing")?;
        if !matches!(
            draw.mode,
            SurfaceMode::StaticLit
                | SurfaceMode::StaticCutout
                | SurfaceMode::StaticOpaque
                | SurfaceMode::FacadeBlend
                | SurfaceMode::FacadeOpaque
        ) {
            return Err("retained lighting leaves ordinary city material".into());
        }
        let count = match &span.inputs {
            CityLightingInputs::Normals(normals)
            | CityLightingInputs::OrientedNormals { normals, .. } => normals.len(),
            CityLightingInputs::ModelNormals { normals, .. } => normals.len(),
            CityLightingInputs::Constant { color, count } => {
                // Preserve the source-selected constant branch, including its
                // sentinel distinction; no normal or material is fabricated.
                if *color == 0xffffffff {
                    return Err("invalid retained constant color".into());
                }
                *count
            }
        };
        let end = span
            .start
            .checked_add(count)
            .ok_or("retained lighting span overflow")?;
        draw.vertices
            .get(span.start..end)
            .ok_or("retained lighting span leaves draw")?;
        let specular = draw
            .specular
            .as_ref()
            .ok_or("retained lighting specular missing")?;
        specular
            .get(span.start..end)
            .ok_or("retained lighting specular span leaves draw")?;
        let (normals, direction, static_detail, half): (&[[f32; 3]], _, _, _) = match &span.inputs {
            CityLightingInputs::Normals(normals) => (
                normals.as_ref(),
                span.runtime.map_or(sun, |(_, pose)| pose.sunlight(sun)),
                false,
                None,
            ),
            CityLightingInputs::OrientedNormals { normals, pose } => {
                (normals.as_ref(), pose.sunlight(sun), false, None)
            }
            CityLightingInputs::ModelNormals {
                normals,
                matrix,
                view_specular,
            } => {
                let direction = model_light_direction(matrix, sun);
                let half = if *view_specular {
                    let eye = crate::lighting::eye_direction(eye, matrix[3])?;
                    Some(crate::lighting::specular_half_vector(
                        direction,
                        model_light_direction(matrix, eye),
                    ))
                } else {
                    None
                };
                (&normals[..], direction, true, half)
            }
            CityLightingInputs::Constant { .. } => continue,
        };
        let colors = normals
            .iter()
            .map(|&normal| {
                if let Some(half) = half {
                    palette.shade_specular(normal, direction, half)
                } else if static_detail {
                    palette.shade_static_detail(normal, direction)
                } else {
                    palette.shade_static(normal, direction)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        pending.push((span.draw, span.start, colors));
    }
    let mut changed = Vec::new();
    for (index, start, colors) in pending {
        let draw = &mut draws[index];
        let specular = draw.specular.as_mut().unwrap();
        for (offset, [diffuse, shine]) in colors.into_iter().enumerate() {
            draw.vertices[start + offset][3..6].copy_from_slice(&unpack(diffuse));
            specular[start + offset] = unpack(shine);
        }
        changed.push(index);
    }
    changed.sort_unstable();
    changed.dedup();
    Ok(changed)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn unit(&mut self) -> f32 {
        self.next() as f32 / (1u32 << 31) as f32 * 2. - 1.
    }
    fn normal(&mut self) -> [f32; 3] {
        // Mix of exact axis normals (flat buildings) and arbitrary ones.
        match self.next() % 5 {
            0 => [0., 1., 0.],
            1 => [1., 0., 0.],
            2 => [0., 0., -1.],
            _ => {
                let v = [self.unit(), self.unit(), self.unit()];
                let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
                v.map(|c| c / length)
            }
        }
    }
}

fn draw(vertices: usize, mode: SurfaceMode) -> OwnedDraw {
    let mut draw = OwnedDraw::texture_page(mode, 1, 1, Arc::from([255; 4]));
    draw.vertices = vec![[1., 2., 3., 0.5, 0.5, 0.5, 0., 0.]; vertices];
    draw.specular = Some(vec![[0.25; 3]; vertices]);
    draw
}

fn palette(rng: &mut Rng) -> crate::lighting::Palette {
    crate::lighting::Palette::new(
        rng.next() & 0xffffff,
        rng.next() & 0xffffff,
        rng.next() & 0xffffff,
        0,
        0.5 + (rng.next() % 100) as f32 / 100.,
    )
}

fn spans(rng: &mut Rng, draws: usize) -> (Vec<OwnedDraw>, Vec<CityLightingSpan>) {
    let mut out = Vec::new();
    let mut spans = Vec::new();
    for draw_index in 0..draws {
        let count = 5 + (rng.next() % 200) as usize;
        out.push(draw(count, SurfaceMode::StaticLit));
        let mut start = 0;
        while start < count {
            let len = (1 + rng.next() as usize % 40).min(count - start);
            let normals: Vec<_> = (0..len).map(|_| rng.normal()).collect();
            let inputs = match rng.next() % 4 {
                0 => CityLightingInputs::Normals(normals.into()),
                1 => CityLightingInputs::OrientedNormals {
                    normals: normals.into(),
                    pose: crate::street_furniture::Pose {
                        position: [1., 0., 2.],
                        yaw: (rng.next() % 360) as f32,
                    },
                },
                2 => CityLightingInputs::ModelNormals {
                    normals: normals.into(),
                    matrix: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [3., 4., 5.]],
                    view_specular: rng.next().is_multiple_of(2),
                },
                _ => CityLightingInputs::Constant {
                    color: 0x123456,
                    count: len,
                },
            };
            spans.push(CityLightingSpan {
                key: (0, 0),
                draw: draw_index,
                start,
                inputs,
                runtime: None,
            });
            start += len;
        }
    }
    (out, spans)
}

type Bits = (Vec<[u32; 8]>, Vec<[u32; 3]>);

fn snapshot(draws: &[OwnedDraw]) -> Vec<Bits> {
    draws
        .iter()
        .map(|draw| {
            (
                draw.vertices.iter().map(|v| v.map(f32::to_bits)).collect(),
                draw.specular
                    .as_ref()
                    .unwrap()
                    .iter()
                    .map(|v| v.map(f32::to_bits))
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn ramp_relight_matches_per_vertex_shading_and_reports_only_moved_draws() {
    let mut rng = Rng(7);
    for round in 0..40 {
        let (mut reference, spans) = spans(&mut rng, 6);
        let mut fast = reference.clone();
        let mut previous_changed: Vec<usize> = Vec::new();
        // Several successive times of day on the same retained draws, with a
        // repeated palette so unchanged colours are exercised too.
        let mut sun = [0.3, -0.8, 0.5];
        let mut colours = palette(&mut rng);
        for step in 0..6 {
            if step % 3 != 2 {
                colours = palette(&mut rng);
            }
            if step % 2 == 0 {
                sun = [rng.unit(), rng.unit(), rng.unit()];
            }
            let eye = [rng.unit() * 50., 20., rng.unit() * 50.];
            let before = snapshot(&fast);
            let expected = reference_relight_city(&mut reference, &spans, &colours, sun, eye);
            let actual = relight_city(&mut fast, &spans, &colours, sun, eye);
            assert_eq!(
                expected.is_ok(),
                actual.is_ok(),
                "round {round} step {step}"
            );
            let (Ok(expected), Ok(actual)) = (expected, actual) else {
                // A failed relight leaves nothing half applied.
                assert!(snapshot(&fast) == before, "failed relight changed draws");
                reference = fast.clone();
                continue;
            };
            assert!(
                snapshot(&fast) == snapshot(&reference),
                "round {round} step {step}"
            );
            // Only draws whose bytes moved are reported, and every one that
            // moved is reported.
            assert!(actual.iter().all(|i| expected.contains(i)));
            let after = snapshot(&fast);
            for i in 0..fast.len() {
                assert_eq!(after[i] != before[i], actual.contains(&i), "draw {i}");
            }
            previous_changed = actual;
        }
        let _ = previous_changed;
    }
}

#[test]
fn identical_light_reports_nothing_to_upload() {
    let mut rng = Rng(99);
    let (mut draws, spans) = spans(&mut rng, 4);
    let colours = palette(&mut rng);
    let sun = [0.2, -0.9, 0.1];
    relight_city(&mut draws, &spans, &colours, sun, [0.; 3]).unwrap();
    // Specular-view spans depend on the eye only; keep it fixed.
    assert!(
        relight_city(&mut draws, &spans, &colours, sun, [0.; 3])
            .unwrap()
            .is_empty()
    );
}

#[test]
#[ignore = "timing probe: run with --release -- --ignored --nocapture"]
fn relight_timing_probe() {
    let mut rng = Rng(5);
    let (mut a, spans) = {
        let mut draws = Vec::new();
        let mut spans = Vec::new();
        for draw_index in 0..400 {
            draws.push(draw(1500, SurfaceMode::StaticLit));
            for start in (0..1500).step_by(150) {
                let normals: Vec<_> = (0..150).map(|_| rng.normal()).collect();
                spans.push(CityLightingSpan {
                    key: (0, 0),
                    draw: draw_index,
                    start,
                    inputs: CityLightingInputs::Normals(normals.into()),
                    runtime: None,
                });
            }
        }
        (draws, spans)
    };
    let mut b = a.clone();
    let time = |f: &mut dyn FnMut(&crate::lighting::Palette, [f32; 3])| {
        let started = std::time::Instant::now();
        for step in 0..20 {
            let colours = crate::lighting::Palette::new(
                0x808080 + step * 0x010101,
                0x202020,
                0x808080,
                0,
                1.,
            );
            let sun = [0.3 + step as f32 * 0.01, -0.8, 0.5];
            let length = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
            f(&colours, sun.map(|v| v / length));
        }
        started.elapsed() / 20
    };
    let old = time(&mut |p, sun| {
        reference_relight_city(&mut a, &spans, p, sun, [0.; 3]).unwrap();
    });
    let new = time(&mut |p, sun| {
        relight_city(&mut b, &spans, p, sun, [0.; 3]).unwrap();
    });
    eprintln!("relight 600k vertices: per-vertex {old:?}, ramp {new:?}");
}

fn facade_scene() -> Scene {
    let mut scene = super::draw_distance_tests::scene();
    let mut draw = OwnedDraw::texture_page(SurfaceMode::FacadeBlend, 1, 1, Arc::from([73; 4]));
    draw.vertices = vec![[1., 2., 3., 1., 1., 1., 0., 0.]; 6];
    draw.specular = Some(vec![[0.; 3]; 6]);
    draw.secondary = Some(OwnedSecondary {
        uv: vec![[0.; 2]; 6],
        diffuse_alpha: 123,
        width: 1,
        height: 1,
        rgba: Arc::from([89; 4]),
        mipmaps: false,
    });
    scene.draws.push(draw);
    let state = scene.animation.as_mut().unwrap();
    state.facades = vec![(
        0,
        (0..6)
            .map(|i| ([i as f32, 2. * i as f32, 3.], [i as f32 / 7., 0.5]))
            .collect(),
    )];
    state.facade_material = FacadeMaterial::select(0, true, true);
    state.facade_images = Some([31, 97].map(|value| FacadeImage {
        width: 1,
        height: 1,
        rgba: Arc::from([value; 4]),
    }));
    scene
}

fn facade_bits(scene: &Scene) -> (SurfaceMode, Vec<[u32; 2]>, u8, usize) {
    let draw = &scene.draws[0];
    let secondary = draw.secondary.as_ref().unwrap();
    (
        draw.mode,
        secondary.uv.iter().map(|uv| uv.map(f32::to_bits)).collect(),
        secondary.diffuse_alpha,
        Arc::as_ptr(&secondary.rgba) as *const u8 as usize,
    )
}

#[test]
fn unchanged_facades_are_neither_rewritten_nor_reported() {
    let camera = |x: f32| crate::flyby::CameraSample {
        eye: [x, 10., 0.],
        target: [x, 10., -1.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    };
    let mut fast = facade_scene();
    let mut slow = facade_scene();
    // Phases across night, dawn, day and dusk with several counters, plain
    // repeats, camera moves and an effects switch in between.
    let steps: Vec<(u32, u32, f32, bool)> = (0..48)
        .map(|i| {
            (
                (i / 3) % 24,
                (i * 37) % 625,
                ((i / 5) * 3) as f32,
                i % 11 == 10,
            )
        })
        .collect();
    for (phase, counter, x, toggle) in steps {
        if toggle {
            for scene in [&mut fast, &mut slow] {
                let on = scene.animation.as_ref().unwrap().effects_enabled;
                scene.apply_water_options(!on, 2).unwrap();
            }
        }
        let before = facade_bits(&fast);
        // The reference forgets what it wrote, so it always recomputes.
        {
            let state = slow.animation.as_mut().unwrap();
            state.facade_uv_stamp = None;
            state.facade_material = FacadeMaterial::select(0, true, true);
            if let Some(images) = &mut state.facade_images {
                images[0].rgba = Arc::from([31; 4]);
            }
            slow.draws[0].secondary.as_mut().unwrap().rgba = Arc::from([0; 4]);
        }
        let mut quick = fast.reframe(camera(x)).unwrap();
        let mut full = slow.reframe(camera(x)).unwrap();
        quick.extend(fast.advance_daylight(phase, counter, camera(x)).unwrap());
        full.extend(slow.advance_daylight(phase, counter, camera(x)).unwrap());
        // Same data except where the reference's own pointer differs.
        let (a, b) = (facade_bits(&fast), facade_bits(&slow));
        assert_eq!(
            (&a.0, &a.1, a.2),
            (&b.0, &b.1, b.2),
            "phase {phase} counter {counter}"
        );
        if facade_bits(&fast) != before {
            assert!(quick.contains(&0), "changed facade draw must be reported");
        }
        let _ = full;
        // A repeat with nothing new changes nothing and reports nothing.
        let again = fast.advance_daylight(phase, counter, camera(x)).unwrap();
        assert!(!again.contains(&0), "repeat reported the facades again");
        assert_eq!(facade_bits(&fast), a);
    }
}

#[test]
fn daylight_split_reports_recoloured_draws_apart_and_leaves_their_geometry_alone() {
    let camera = crate::flyby::CameraSample {
        eye: [0., 10., 0.],
        target: [0., 10., -1.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    };
    let mut rng = Rng(21);
    let mut scene = super::draw_distance_tests::scene();
    let mut spans = Vec::new();
    for _ in 0..3 {
        let draw_index = scene.draws.len();
        let mut draw = OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, Arc::from([200; 4]));
        draw.vertices = (0..24)
            .map(|i| [i as f32, 2., 3., 0.1, 0.2, 0.3, i as f32 / 24., 0.5])
            .collect();
        draw.specular = Some(vec![[0.; 3]; 24]);
        scene.draws.push(draw);
        spans.push(CityLightingSpan {
            key: (0, 0),
            draw: draw_index,
            start: 0,
            inputs: CityLightingInputs::Normals(
                (0..24).map(|_| rng.normal()).collect::<Vec<_>>().into(),
            ),
            runtime: None,
        });
    }
    scene.animation.as_mut().unwrap().lighting = spans;
    let mut reference = scene.clone();
    let static_part = |scene: &Scene| -> Vec<Vec<[u32; 5]>> {
        scene
            .draws
            .iter()
            .map(|draw| {
                draw.vertices
                    .iter()
                    .map(|v| [v[0], v[1], v[2], v[6], v[7]].map(f32::to_bits))
                    .collect()
            })
            .collect()
    };
    let mut recoloured_at_least_once = false;
    for (phase, counter) in [
        (2, 0),
        (2, 40),
        (9, 100),
        (9, 101),
        (9, 400),
        (13, 5),
        (21, 0),
        (21, 37),
    ] {
        let before = static_part(&scene);
        let split = scene
            .advance_daylight_split(phase, counter, camera)
            .unwrap();
        let union = reference.advance_daylight(phase, counter, camera).unwrap();
        let mut both = split.geometry.clone();
        both.extend(&split.colours);
        both.sort_unstable();
        assert_eq!(both, union, "phase {phase} counter {counter}");
        assert!(split.colours.iter().all(|i| !split.geometry.contains(i)));
        for &index in &split.colours {
            assert_eq!(
                static_part(&scene)[index],
                before[index],
                "draw {index} recoloured only"
            );
        }
        recoloured_at_least_once |= !split.colours.is_empty();
        assert!(snapshot(&scene.draws) == snapshot(&reference.draws));
    }
    assert!(recoloured_at_least_once);
}

#[test]
fn light_key_table_matches_relight_city_bit_for_bit_across_all_span_kinds() {
    let mut rng = Rng(31415);
    let (mut ref_draws, mut test_spans) = spans(&mut rng, 8);
    // Add scaled runtime building spans and an extended-range static detail span.
    for (scale, normal) in [
        ([1., 1., 1.], [0., 1., 0.]),
        ([0.5, 0.5, 0.5], [0., 1., 0.]),
        ([0.25, 0.75, 0.5], [0.6, 0.8, 0.]),
    ] {
        let draw_index = ref_draws.len();
        ref_draws.push(draw(12, SurfaceMode::StaticOpaque));
        test_spans.push(CityLightingSpan {
            key: (0, 0),
            draw: draw_index,
            start: 0,
            inputs: CityLightingInputs::Normals(vec![normal; 12].into()),
            runtime: Some((
                draw_index,
                BuildingPose {
                    translation: [10., 0., 20.],
                    scale,
                },
            )),
        });
    }
    // Static detail with scaled matrix reaching out-of-palette indices (-635..=635,
    // including -128).
    {
        let draw_index = ref_draws.len();
        ref_draws.push(draw(6, SurfaceMode::StaticLit));
        test_spans.push(CityLightingSpan {
            key: (0, 0),
            draw: draw_index,
            start: 0,
            inputs: CityLightingInputs::ModelNormals {
                normals: vec![
                    [0., 1., 0.],
                    [0., -1., 0.],
                    [1., 0., 0.],
                    [-1., 0., 0.],
                    [0., 0., 1.],
                    [0., 0., -1.],
                ]
                .into(),
                matrix: [[2., 0., 0.], [0., 3., 0.], [0., 0., 2.], [5., 6., 7.]],
                view_specular: false,
            },
            runtime: None,
        });
    }

    let mut table_draws = ref_draws.clone();
    let mut table = LightKeyTable::new();
    validate_lighting_spans(&table_draws, &test_spans).unwrap();
    table.ensure_synced(&mut table_draws, &test_spans).unwrap();
    let total_lit: usize = test_spans
        .iter()
        .map(|s| match &s.inputs {
            CityLightingInputs::Normals(n)
            | CityLightingInputs::OrientedNormals { normals: n, .. }
            | CityLightingInputs::ModelNormals { normals: n, .. } => n.len(),
            CityLightingInputs::Constant { .. } => 0,
        })
        .sum();
    let unique_keys = table.entries.len() - 1;
    assert!(
        unique_keys > 0 && unique_keys < total_lit,
        "expected deduplication: {unique_keys} keys for {total_lit} lit vertices"
    );

    // Day, dusk, night palettes + camera eye moves.
    type Step = (u32, u32, f32, [f32; 3], [f32; 3]);
    let steps: [Step; 4] = [
        (
            0xfff8f0e0,
            0xff506070,
            1.25,
            [0.3, 0.85, -0.43],
            [100., 80., 100.],
        ),
        (
            0xffd87840,
            0xff302848,
            1.1,
            [-0.85, 0.25, 0.46],
            [-200., 50., 120.],
        ),
        (
            0xff203058,
            0xff101828,
            1.0,
            [0.2, -0.7, 0.68],
            [40., 300., -90.],
        ),
        (
            0xff203058,
            0xff101828,
            1.0,
            [0.2, -0.7, 0.68],
            [40., 300., -90.],
        ), // repeat
    ];
    for (step, &(diffuse, ambient, scale, raw_sun, eye)) in steps.iter().enumerate() {
        let len =
            (raw_sun[0] * raw_sun[0] + raw_sun[1] * raw_sun[1] + raw_sun[2] * raw_sun[2]).sqrt();
        let sun = raw_sun.map(|v| v / len);
        let colours = crate::lighting::Palette::new(diffuse, ambient, diffuse, 0, scale);
        reference_relight_city(&mut ref_draws, &test_spans, &colours, sun, eye).unwrap();
        let moved = table.evaluate(&colours, sun, eye).unwrap();
        if step == 3 {
            assert!(
                !moved,
                "identical daylight + eye must report unchanged table"
            );
        } else {
            assert!(moved, "step {step} should update table");
        }
        for span in &test_spans {
            let ref_draw = &ref_draws[span.draw];
            let tbl_draw = &table_draws[span.draw];
            match &span.inputs {
                CityLightingInputs::Constant { count, .. } => {
                    if let Some(keys) = &tbl_draw.light_keys {
                        for offset in 0..*count {
                            assert_eq!(
                                keys[span.start + offset],
                                0,
                                "constant span must keep light_key 0"
                            );
                        }
                    }
                }
                CityLightingInputs::Normals(n)
                | CityLightingInputs::OrientedNormals { normals: n, .. }
                | CityLightingInputs::ModelNormals { normals: n, .. } => {
                    let keys = tbl_draw.light_keys.as_ref().expect("lit draw has keys");
                    for offset in 0..n.len() {
                        let i = span.start + offset;
                        let key = keys[i] as usize;
                        assert_ne!(key, 0, "lit vertex must have nonzero light key");
                        let [d, s] = table.entries[key];
                        assert_eq!(
                            d.map(f32::to_bits),
                            [
                                ref_draw.vertices[i][3],
                                ref_draw.vertices[i][4],
                                ref_draw.vertices[i][5]
                            ]
                            .map(f32::to_bits),
                            "step {step} draw {} vertex {i} diffuse bits",
                            span.draw
                        );
                        assert_eq!(
                            s.map(f32::to_bits),
                            ref_draw.specular.as_ref().unwrap()[i].map(f32::to_bits),
                            "step {step} draw {} vertex {i} specular bits",
                            span.draw
                        );
                    }
                }
            }
        }
    }

    // View-specular camera-only update matches reference_relight_city bit-for-bit.
    let (_, diffuse, ambient, scale, raw_sun): (u32, u32, u32, f32, [f32; 3]) =
        (0, 0xfff8f0e0, 0xff506070, 1.25, [0.3, 0.85, -0.43]);
    let len = (raw_sun[0] * raw_sun[0] + raw_sun[1] * raw_sun[1] + raw_sun[2] * raw_sun[2]).sqrt();
    let sun = raw_sun.map(|v| v / len);
    let colours = crate::lighting::Palette::new(diffuse, ambient, diffuse, 0, scale);
    let eye_a = [100., 80., 100.];
    let eye_b = [-350., 120., -220.];
    table.evaluate(&colours, sun, eye_a).unwrap();
    reference_relight_city(&mut ref_draws, &test_spans, &colours, sun, eye_b).unwrap();
    table.evaluate_view_specular(&colours, sun, eye_b).unwrap();
    for span in &test_spans {
        let CityLightingInputs::ModelNormals {
            normals,
            view_specular: true,
            ..
        } = &span.inputs
        else {
            continue;
        };
        let keys = table_draws[span.draw].light_keys.as_ref().unwrap();
        for offset in 0..normals.len() {
            let i = span.start + offset;
            let [d, s] = table.entries[keys[i] as usize];
            assert_eq!(
                d.map(f32::to_bits),
                [
                    ref_draws[span.draw].vertices[i][3],
                    ref_draws[span.draw].vertices[i][4],
                    ref_draws[span.draw].vertices[i][5]
                ]
                .map(f32::to_bits),
            );
            assert_eq!(
                s.map(f32::to_bits),
                ref_draws[span.draw].specular.as_ref().unwrap()[i].map(f32::to_bits),
            );
        }
    }

    // Atomic error handling: a failed evaluation leaves table entries and
    // generation untouched.
    let gen_before = table.generation;
    let entries_before: Vec<_> = table.entries.iter().map(entry_bits).collect();
    assert!(table.evaluate(&colours, [f32::NAN, 1., 0.], eye_b).is_err());
    assert_eq!(table.generation, gen_before);
    assert_eq!(
        table.entries.iter().map(entry_bits).collect::<Vec<_>>(),
        entries_before
    );
}

#[test]
fn advance_daylight_table_skips_vertex_writes_and_survives_pose_scale_patches() {
    let camera = crate::flyby::CameraSample {
        eye: [100., 50., 100.],
        target: [0., 0., 0.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    };
    let mut scene = super::draw_distance_tests::scene();
    // Draw 0: static building (unpatched); Draw 1: runtime-patched building.
    for _ in 0..2 {
        let mut d = OwnedDraw::texture_page(SurfaceMode::StaticOpaque, 1, 1, Arc::from([200; 4]));
        d.vertices = vec![
            [0., 0., 0., 0.1, 0.2, 0.3, 0., 0.],
            [1., 0., 0., 0.1, 0.2, 0.3, 1., 0.],
            [0., 1., 0., 0.1, 0.2, 0.3, 0., 1.],
        ];
        d.specular = Some(vec![[0.; 3]; 3]);
        scene.draws.push(d);
    }
    let normals_a = vec![[0., 1., 0.], [1., 0., 0.], [0., 0., -1.]];
    let normals_b = vec![[0., 1., 0.], [0.6, 0.8, 0.], [0., 0., 1.]];
    let init_pose = BuildingPose {
        translation: [10., 0., 20.],
        scale: [1., 1., 1.],
    };
    scene.animation.as_mut().unwrap().lighting = vec![
        CityLightingSpan {
            key: (0, 0),
            draw: 0,
            start: 0,
            inputs: CityLightingInputs::Normals(normals_a.clone().into()),
            runtime: None,
        },
        CityLightingSpan {
            key: (0, 0),
            draw: 1,
            start: 0,
            inputs: CityLightingInputs::Normals(normals_b.clone().into()),
            runtime: Some((0, init_pose)),
        },
    ];
    scene.runtime_patches = Some(RuntimePatches {
        spans: vec![RuntimeSpan {
            slot: 0,
            key: (0, 0),
            draw: 1,
            start: 0,
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: normals_b.clone(),
        }],
        sunlight: [0., 1., 0.],
        palette: None,
    });

    let mut reference = scene.clone();
    let initial_cpu_vertices = scene.draws[0].vertices.clone();

    // Advance via table path: draw 0 CPU vertex colours are NOT rewritten,
    // while `scene.light_table()[key]` equals `reference.draws` bit-for-bit.
    let changes = scene.advance_daylight_table(12, 100, camera).unwrap();
    assert!(changes.light_table_changed);
    assert_eq!(
        scene.draws[0].vertices, initial_cpu_vertices,
        "advance_daylight_table must not rewrite static draw vertex colours"
    );
    reference.advance_daylight(12, 100, camera).unwrap();
    let check_matches = |scene: &Scene, reference: &Scene, label: &str| {
        let table = scene.light_table();
        for draw_index in 0..2 {
            let keys = scene.draws[draw_index].light_keys.as_ref().unwrap();
            for i in 0..3 {
                let [d, s] = table[keys[i] as usize];
                assert_eq!(
                    d.map(f32::to_bits),
                    [
                        reference.draws[draw_index].vertices[i][3],
                        reference.draws[draw_index].vertices[i][4],
                        reference.draws[draw_index].vertices[i][5],
                    ]
                    .map(f32::to_bits),
                    "{label} draw {draw_index} vertex {i} diffuse"
                );
                assert_eq!(
                    s.map(f32::to_bits),
                    reference.draws[draw_index].specular.as_ref().unwrap()[i].map(f32::to_bits),
                    "{label} draw {draw_index} vertex {i} specular"
                );
            }
        }
    };
    check_matches(&scene, &reference, "day 12:100");

    // Patch runtime building slot 0 scale from 1.0 -> 0.5: unpatched draw 0
    // keeps its exact keys, patched draw 1 gets new keys, and the table matches
    // reference both immediately and after the next daylight tick.
    let draw0_keys_before = scene.draws[0].light_keys.clone();
    let mut before_rec = vec![[0u8; 0x394]; 1];
    before_rec[0][0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
    for axis in 0..3 {
        before_rec[0][0x58 + axis * 4..0x5c + axis * 4]
            .copy_from_slice(&init_pose.translation[axis].to_le_bytes());
        before_rec[0][0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&1.0f32.to_le_bytes());
    }
    let mut after_rec = before_rec.clone();
    for axis in 0..3 {
        after_rec[0][0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&0.5f32.to_le_bytes());
    }
    let gen_before = scene.light_table_generation();
    let patched = scene
        .patch_runtime_poses(&before_rec, &after_rec)
        .unwrap()
        .unwrap();
    assert_eq!(patched, vec![1]);
    assert_eq!(scene.draws[0].light_keys, draw0_keys_before);
    assert!(scene.light_table_generation() > gen_before);
    reference
        .patch_runtime_poses(&before_rec, &after_rec)
        .unwrap()
        .unwrap();
    check_matches(&scene, &reference, "after scale 0.5 patch");

    // Subsequent daylight tick updates both unpatched and patched keys.
    scene.advance_daylight_table(19, 250, camera).unwrap();
    reference.advance_daylight(19, 250, camera).unwrap();
    check_matches(&scene, &reference, "dusk 19:250 after patch");
}

#[test]
#[ignore = "timing probe: run with --release --features capture --lib light_key_table_timing_probe -- --ignored --nocapture"]
fn light_key_table_timing_probe() {
    // Synthetic developed-city scale: ~300,000 lit vertices across 3,400 draws
    // collapsing to ~13k unique light keys.
    let mut rng = Rng(2010);
    let unique_plain: Vec<[f32; 3]> = (0..7_633).map(|_| rng.normal()).collect();
    let unique_oriented: Vec<[f32; 3]> = (0..2_036).map(|_| rng.normal()).collect();
    let unique_spec: Vec<[f32; 3]> = (0..1_186).map(|_| rng.normal()).collect();

    let mut draws = Vec::with_capacity(3_400);
    let mut spans = Vec::with_capacity(6_300);
    for draw_index in 0..3_400 {
        let count = 88; // 3400 * 88 = 299,200 lit vertices
        draws.push(draw(count, SurfaceMode::StaticOpaque));
        if draw_index < 2_900 {
            let normals = (0..count)
                .map(|j| unique_plain[(draw_index * 17 + j) % unique_plain.len()])
                .collect();
            spans.push(CityLightingSpan {
                key: (0, 0),
                draw: draw_index,
                start: 0,
                inputs: CityLightingInputs::Normals(normals),
                runtime: None,
            });
        } else if draw_index < 3_330 {
            let yaw = ((draw_index - 2_900) % 16) as f32 * 22.5;
            let normals = (0..count)
                .map(|j| unique_oriented[(draw_index * 13 + j) % unique_oriented.len()])
                .collect();
            spans.push(CityLightingSpan {
                key: (0, 0),
                draw: draw_index,
                start: 0,
                inputs: CityLightingInputs::OrientedNormals {
                    normals,
                    pose: crate::street_furniture::Pose {
                        position: [0.; 3],
                        yaw,
                    },
                },
                runtime: None,
            });
        } else {
            let normals: Vec<[f32; 3]> = (0..count)
                .map(|j| unique_spec[(draw_index * 7 + j) % unique_spec.len()])
                .collect();
            spans.push(CityLightingSpan {
                key: (0, 0),
                draw: draw_index,
                start: 0,
                inputs: CityLightingInputs::ModelNormals {
                    normals: normals.into(),
                    matrix: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [10., 0., 10.]],
                    view_specular: true,
                },
                runtime: None,
            });
        }
    }
    let total_vertices: usize = draws.iter().map(|d| d.vertices.len()).sum();
    let mut table_draws = draws.clone();
    let mut table = LightKeyTable::new();
    validate_lighting_spans(&table_draws, &spans).unwrap();
    table.ensure_synced(&mut table_draws, &spans).unwrap();

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(crate::render::Renderer::new(descriptor)).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let mut stream_prepared = renderer
        .prepare(
            &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
            identity,
            None,
        )
        .unwrap();
    let mut table_prepared = renderer
        .prepare(
            &table_draws
                .iter()
                .map(OwnedDraw::borrowed)
                .collect::<Vec<_>>(),
            identity,
            None,
        )
        .unwrap();

    let ticks = 30u32;
    let mut cpu_stream = std::time::Duration::ZERO;
    let mut upload_stream = std::time::Duration::ZERO;
    let mut bytes_stream = 0usize;
    let mut cpu_table = std::time::Duration::ZERO;
    let mut upload_table = std::time::Duration::ZERO;
    let mut bytes_table = 0usize;

    for step in 0..ticks {
        let colours = crate::lighting::Palette::new(
            0x808080 + step * 0x020202,
            0x202020 + step * 0x010101,
            0x808080,
            0,
            1.1,
        );
        let raw_sun = [0.2 + step as f32 * 0.02, 0.85, -0.4];
        let len =
            (raw_sun[0] * raw_sun[0] + raw_sun[1] * raw_sun[1] + raw_sun[2] * raw_sun[2]).sqrt();
        let sun = raw_sun.map(|v| v / len);
        let eye = [100., 80., 100.];

        let t = std::time::Instant::now();
        let changed = relight_city(&mut draws, &spans, &colours, sun, eye).unwrap();
        cpu_stream += t.elapsed();
        let t = std::time::Instant::now();
        let updates: Vec<_> = changed
            .iter()
            .map(|&i| {
                bytes_stream += draws[i].vertices.len() * 24;
                (i, draws[i].borrowed())
            })
            .collect();
        renderer
            .update_colours_batch(&mut stream_prepared, &updates)
            .unwrap();
        upload_stream += t.elapsed();

        let t = std::time::Instant::now();
        table.evaluate(&colours, sun, eye).unwrap();
        cpu_table += t.elapsed();
        let t = std::time::Instant::now();
        if renderer
            .sync_light_table(&mut table_prepared, &table.entries, table.generation)
            .unwrap()
        {
            bytes_table += table.entries.len() * 24;
        }
        upload_table += t.elapsed();
    }
    eprintln!(
        "developed-scale synthetic city: {} draws, {} lit vertices -> {} unique light keys ({:.1}x fewer)",
        draws.len(),
        total_vertices,
        table.entries.len() - 1,
        total_vertices as f64 / (table.entries.len() - 1) as f64
    );
    eprintln!(
        "colour stream per tick: cpu {:?}, gpu upload {:?}, total {:?}, avg {:.1} KB/tick",
        cpu_stream / ticks,
        upload_stream / ticks,
        (cpu_stream + upload_stream) / ticks,
        (bytes_stream as f64 / ticks as f64) / 1024.0
    );
    eprintln!(
        "light-key table per tick: cpu {:?}, gpu upload {:?}, total {:?}, avg {:.1} KB/tick",
        cpu_table / ticks,
        upload_table / ticks,
        (cpu_table + upload_table) / ticks,
        (bytes_table as f64 / ticks as f64) / 1024.0
    );
}

#[test]
#[ignore = "requires original city assets and GPU adapter"]
fn original_city_light_key_table_matches_colour_stream_bit_for_bit() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let build = read("OPENMT2001_BUILD_FILE");
    let suncols = read("OPENMT2001_SUNCOLS");
    let save = read("OPENMT2001_SAVE_ONE");
    let camera = crate::flyby::CameraSample {
        eye: [600., 400., 600.],
        target: [0., 0., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    let mut table_scene = assemble(Request {
        build_file: &build,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(12),
        camera: Some(camera),
        width: 256,
        height: 192,
        animated: true,
    })
    .unwrap();
    let mut stream_scene = table_scene.clone();
    fn without_keys(d: &OwnedDraw) -> crate::render::TexturedDraw<'_> {
        crate::render::TexturedDraw {
            light_keys: None,
            ..d.borrowed()
        }
    }
    let lit_vertices: usize = table_scene
        .animation
        .as_ref()
        .unwrap()
        .lighting
        .iter()
        .map(|s| match &s.inputs {
            CityLightingInputs::Normals(n)
            | CityLightingInputs::OrientedNormals { normals: n, .. }
            | CityLightingInputs::ModelNormals { normals: n, .. } => n.len(),
            CityLightingInputs::Constant { .. } => 0,
        })
        .sum();
    let key_count = table_scene.light_key_count();
    eprintln!(
        "original save city: {} draws, {} lit vertices -> {} unique light keys ({:.1}x reduction, {:.1} KB table)",
        table_scene.draws.len(),
        lit_vertices,
        key_count,
        lit_vertices as f64 / key_count as f64,
        (table_scene.light_table().len() * 24) as f64 / 1024.0
    );
    assert!(key_count > 0 && key_count * 10 < lit_vertices);

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(crate::render::Renderer::new(descriptor)).unwrap();
    let mut stream_prepared = renderer
        .prepare(
            &stream_scene
                .draws
                .iter()
                .map(without_keys)
                .collect::<Vec<_>>(),
            stream_scene.camera,
            stream_scene.fog,
        )
        .unwrap();
    let mut table_prepared = renderer
        .prepare(
            &table_scene
                .draws
                .iter()
                .map(OwnedDraw::borrowed)
                .collect::<Vec<_>>(),
            table_scene.camera,
            table_scene.fog,
        )
        .unwrap();
    renderer
        .sync_light_table(
            &mut table_prepared,
            table_scene.light_table(),
            table_scene.light_table_generation(),
        )
        .unwrap();

    let render_rgba = |prepared: &crate::render::PreparedScene, scene: &Scene| -> Vec<u8> {
        let size = wgpu::Extent3d {
            width: 256,
            height: 192,
            depth_or_array_layers: 1,
        };
        let make = |format, usage| {
            renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = make(
            crate::render::COLOR_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let depth = make(
            crate::render::DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let empty = renderer.prepare(&[], scene.camera, scene.fog).unwrap();
        renderer.draw_city_with_pavement_labels(
            &color.create_view(&Default::default()),
            &depth.create_view(&Default::default()),
            prepared,
            &empty,
            None,
            &scene.city_light_passes(),
        );
        let row = 256 * 4;
        let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * 192),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(192),
                },
            },
            size,
        );
        renderer.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        renderer
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        rx.recv().unwrap().unwrap();
        buffer.slice(..).get_mapped_range().unwrap().to_vec()
    };

    for (label, hour, counter) in [("day", 12, 197), ("dusk", 19, 310), ("night", 23, 450)] {
        // Reference: colour-stream path (`advance_daylight_split` + `update_colours_batch`).
        let split = stream_scene
            .advance_daylight_split(hour, counter, camera)
            .unwrap();
        let colour_updates: Vec<_> = split
            .colours
            .iter()
            .map(|&i| (i, without_keys(&stream_scene.draws[i])))
            .collect();
        renderer
            .update_colours_batch(&mut stream_prepared, &colour_updates)
            .unwrap();
        for &i in &split.geometry {
            renderer
                .update_dynamic_vertices(
                    &mut stream_prepared,
                    i,
                    &without_keys(&stream_scene.draws[i]),
                )
                .unwrap();
        }
        let cameras: Vec<_> = stream_scene
            .draws
            .iter()
            .map(|d| d.view_projection.unwrap_or(stream_scene.camera))
            .collect();
        renderer
            .update_cameras(&stream_prepared, &cameras, stream_scene.fog)
            .unwrap();

        // Target: light-key table path (`advance_daylight_table` + `sync_light_table`).
        let tbl = table_scene
            .advance_daylight_table(hour, counter, camera)
            .unwrap();
        renderer
            .sync_light_table(
                &mut table_prepared,
                table_scene.light_table(),
                table_scene.light_table_generation(),
            )
            .unwrap();
        for &i in &tbl.geometry {
            renderer
                .update_dynamic_vertices(&mut table_prepared, i, &table_scene.draws[i].borrowed())
                .unwrap();
        }
        let cameras: Vec<_> = table_scene
            .draws
            .iter()
            .map(|d| d.view_projection.unwrap_or(table_scene.camera))
            .collect();
        renderer
            .update_cameras(&table_prepared, &cameras, table_scene.fog)
            .unwrap();

        // CPU bit-identity check on every lit vertex.
        let entries = table_scene.light_table();
        for span in &table_scene.animation.as_ref().unwrap().lighting {
            let count = match &span.inputs {
                CityLightingInputs::Normals(n)
                | CityLightingInputs::OrientedNormals { normals: n, .. }
                | CityLightingInputs::ModelNormals { normals: n, .. } => n.len(),
                CityLightingInputs::Constant { .. } => continue,
            };
            let keys = table_scene.draws[span.draw].light_keys.as_ref().unwrap();
            let ref_draw = &stream_scene.draws[span.draw];
            for offset in 0..count {
                let i = span.start + offset;
                let [d, s] = entries[keys[i] as usize];
                assert_eq!(
                    d.map(f32::to_bits),
                    [
                        ref_draw.vertices[i][3],
                        ref_draw.vertices[i][4],
                        ref_draw.vertices[i][5]
                    ]
                    .map(f32::to_bits),
                    "{label} draw {} vertex {i} diffuse",
                    span.draw
                );
                assert_eq!(
                    s.map(f32::to_bits),
                    ref_draw.specular.as_ref().unwrap()[i].map(f32::to_bits),
                    "{label} draw {} vertex {i} specular",
                    span.draw
                );
            }
        }

        // GPU pixel bit-identity check.
        let expected = render_rgba(&stream_prepared, &stream_scene);
        let actual = render_rgba(&table_prepared, &table_scene);
        let differing = actual
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        eprintln!(
            "{label} ({hour}:{counter}): {differing} differing pixels out of {}",
            256 * 192
        );
        assert_eq!(differing, 0, "{label} GPU frame differed");
        assert_eq!(actual, expected, "{label} GPU RGBA bytes");
    }
}
