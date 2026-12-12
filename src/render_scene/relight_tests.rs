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
                (normals.as_slice(), direction, true, half)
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
                    normals,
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
