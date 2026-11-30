//! Repeatable CPU-only retained-city preparation benchmark. No device or window.
use super::*;
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};

fn digest(scene: &Scene) -> String {
    fn bytes(hash: &mut Sha256, values: &[u8]) {
        hash.update((values.len() as u64).to_le_bytes());
        hash.update(values);
    }
    fn option_bytes(hash: &mut Sha256, values: Option<&[u8]>) {
        hash.update([u8::from(values.is_some())]);
        if let Some(values) = values {
            bytes(hash, values);
        }
    }
    let mut hash = Sha256::new();
    bytes(&mut hash, bytemuck::cast_slice(&scene.camera));
    bytes(&mut hash, bytemuck::cast_slice(&scene.world_size));
    if let Some(fog) = scene.fog {
        hash.update([1]);
        hash.update(fog.color.to_le_bytes());
        hash.update(fog.start.to_le_bytes());
        hash.update(fog.end.to_le_bytes());
    } else {
        hash.update([0]);
    }
    hash.update((scene.draws.len() as u64).to_le_bytes());
    for draw in &scene.draws {
        hash.update([draw.mode as u8]);
        hash.update([u8::from(draw.active_vertices.is_some())]);
        hash.update((draw.active_vertices.unwrap_or(0) as u64).to_le_bytes());
        option_bytes(
            &mut hash,
            draw.view_projection
                .as_ref()
                .map(|values| bytemuck::cast_slice(values)),
        );
        hash.update(draw.width.to_le_bytes());
        hash.update(draw.height.to_le_bytes());
        hash.update([u8::from(draw.mipmaps)]);
        bytes(&mut hash, bytemuck::cast_slice(&draw.vertices));
        option_bytes(
            &mut hash,
            draw.specular
                .as_ref()
                .map(|values| bytemuck::cast_slice(values)),
        );
        option_bytes(&mut hash, draw.diffuse_alpha.as_deref());
        bytes(&mut hash, &draw.rgba);
        hash.update([u8::from(draw.secondary.is_some())]);
        if let Some(secondary) = &draw.secondary {
            hash.update(secondary.width.to_le_bytes());
            hash.update(secondary.height.to_le_bytes());
            hash.update([u8::from(secondary.mipmaps), secondary.diffuse_alpha]);
            bytes(&mut hash, bytemuck::cast_slice(&secondary.uv));
            bytes(&mut hash, &secondary.rgba);
        }
    }
    format!("{:x}", hash.finalize())
}

fn measure(mut action: impl FnMut(u32)) -> f64 {
    for i in 0..10 {
        action(i);
    }
    let started = Instant::now();
    for i in 10..110 {
        action(i);
    }
    started.elapsed().as_secs_f64() * 1000. / 100.
}

#[test]
#[ignore = "requires original scene assets and developed-city save; release CPU benchmark"]
fn developed_city_cpu_preparation() {
    let read = |name| std::fs::read(crate::fixtures::path(name)).unwrap();
    let executable = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build_file = read("BUILD_FILE");
    let suncols = read("SUNCOLS");
    let save = read("DEVELOPED_2010_SAVE");
    let cameras = [
        crate::flyby::CameraSample {
            eye: [600., 400., 600.],
            target: [0.; 3],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        },
        crate::flyby::CameraSample {
            eye: [-250., 150., 100.],
            target: [0.; 3],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        },
        crate::flyby::CameraSample {
            eye: [100., 80., -200.],
            target: [0.; 3],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        },
    ];
    let started = Instant::now();
    let seed = assemble(Request {
        build_file: &build_file,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(9),
        camera: Some(cameras[0]),
        width: 1024,
        height: 768,
        animated: true,
    })
    .unwrap();
    eprintln!(
        "SCENE_BENCH assembly_ms={:.3} draws={} vertices={} buildings={}",
        started.elapsed().as_secs_f64() * 1000.,
        seed.draws.len(),
        seed.vertex_count,
        seed.building_count
    );
    let spans = &seed.animation.as_ref().unwrap().lighting;
    let normal_counts = spans
        .iter()
        .filter_map(|span| match &span.inputs {
            CityLightingInputs::Normals(normals)
            | CityLightingInputs::OrientedNormals { normals, .. } => Some(normals),
            _ => None,
        })
        .map(|normals| {
            let unique = normals
                .iter()
                .map(|n| n.map(f32::to_bits))
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            (normals.len(), unique)
        })
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    eprintln!(
        "SCENE_BENCH lighting_spans={} normals={} span_unique_normals={}",
        spans.len(),
        normal_counts.0,
        normal_counts.1
    );
    for hour in [9, 21] {
        for (index, camera) in cameras.into_iter().enumerate() {
            let mut scene = seed.clone();
            scene.advance_environment(100, camera.eye).unwrap();
            scene.advance_daylight(hour, 100, camera).unwrap();
            scene.reframe(camera).unwrap();
            eprintln!(
                "SCENE_IDENTITY hour={hour} camera={index} sha256={}",
                digest(&scene)
            );
        }
        let camera = cameras[0];
        let mut scene = seed.clone();
        scene.advance_daylight(hour, 0, camera).unwrap();
        scene.reframe(camera).unwrap();
        for run in 1..=3 {
            let mut tick = scene.animation.as_ref().unwrap().environment_tick;
            let total = measure(|i| {
                tick = tick.wrapping_add(1);
                let mut changed = scene.advance_environment(tick, camera.eye).unwrap();
                changed.extend(scene.advance_daylight(hour, i, camera).unwrap());
                changed.sort_unstable();
                changed.dedup();
                for index in changed {
                    black_box(
                        crate::render::expand_vertices(&scene.draws[index].borrowed()).unwrap(),
                    );
                }
            });
            let environment = measure(|_| {
                tick = tick.wrapping_add(1);
                black_box(scene.advance_environment(tick, camera.eye).unwrap());
            });
            let daylight = measure(|i| {
                black_box(scene.advance_daylight(hour, i, camera).unwrap());
            });
            let reframe = measure(|_| {
                black_box(scene.reframe(camera).unwrap());
            });
            let light = scene
                .animation
                .as_ref()
                .unwrap()
                .suncolors
                .as_ref()
                .unwrap()
                .sample(hour, 100)
                .unwrap();
            let palette = crate::lighting::Palette::new(
                light.diffuse,
                light.ambient,
                light.diffuse,
                0,
                light.scale,
            );
            let city_lighting = measure(|_| {
                black_box(
                    relight_city(
                        &mut scene.draws,
                        &scene.animation.as_ref().unwrap().lighting,
                        &palette,
                        light.direction,
                    )
                    .unwrap(),
                );
            });
            let view = crate::camera::scene_view_with_up(camera.eye, camera.target, camera.up);
            let facades = measure(|_| {
                black_box(
                    relight_facades(
                        &mut scene.draws,
                        scene.animation.as_mut().unwrap(),
                        light.diffuse,
                        &view,
                    )
                    .unwrap(),
                );
            });
            let expansion = measure(|_| {
                for draw in &scene.draws {
                    black_box(crate::render::expand_vertices(&draw.borrowed()).unwrap());
                }
            });
            eprintln!(
                "SCENE_BENCH hour={hour} run={run} n=100 total_ms={total:.3} environment_ms={environment:.3} daylight_ms={daylight:.3} reframe_ms={reframe:.3} city_lighting_ms={city_lighting:.3} facade_ms={facades:.3} all_draw_expansion_ms={expansion:.3}"
            );
        }
    }
}
