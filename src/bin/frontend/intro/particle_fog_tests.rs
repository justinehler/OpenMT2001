//! Chimney smoke and demolition dust take the city's fog.
use super::update_city_smoke;
use openmt_frontend::{capture_test, dust_scene};
use openmt2001::{
    chimney_smoke::Smoke,
    demolition_effect::Point,
    flyby::CameraSample,
    render::{EyeFog, PreparedScene, Renderer},
    render_scene::{self, Scene},
};

const CAMERA: CameraSample = CameraSample {
    eye: [0.; 3],
    target: [0., 0., -1.],
    up: [0., 1., 0.],
    vertical_fov: 45.,
};

/// Eye depth is 1 under these affine cameras: halfway through the blue fog.
const FOG: EyeFog = EyeFog {
    color: 0xff00_00ff,
    start: 0.,
    end: 2.,
};

fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

fn pixels(renderer: &Renderer, prepared: &PreparedScene, name: &str) -> Vec<u8> {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("CAPTURE");
    let path = scratch.0.join(format!("{name}.png"));
    capture_test::capture_standalone(renderer, prepared, path.to_str().unwrap());
    let file = std::io::BufReader::new(std::fs::File::open(&path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    drop(reader);
    std::fs::remove_file(path).unwrap();
    pixels
}

/// Black particles over the clear colour: only fog can add blue to them.
fn assert_fog_tints_the_particles(clear: &[u8], unfogged: &[u8], fogged: &[u8]) {
    let mut covered = 0;
    for ((clear, unfogged), fogged) in clear
        .as_chunks::<4>()
        .0
        .iter()
        .zip(unfogged.as_chunks::<4>().0)
        .zip(fogged.as_chunks::<4>().0)
    {
        if clear == unfogged {
            assert!(fogged == clear, "fog must not touch uncovered pixels");
        } else {
            covered += 1;
            assert!(fogged[2] >= unfogged[2]);
        }
    }
    assert!(covered > 0, "the particles must draw");
    assert!(fogged != unfogged, "the particles must take the fog");
}

/// A square synthetic model, enough to build a real `Scene` without originals.
fn synthetic_scene() -> Scene {
    let mut build = [0u8; 204];
    let words = [
        (0, 0x4c6d_4266u32),
        (1, 9),
        (2, 204),
        (11, 4),
        (12, 100), // points
        (13, 4),
        (14, 132), // point attributes
        (15, 1),
        (16, 136), // polygon
        (17, 1),
        (18, 140), // attribute range
        (19, 1),
        (20, 144), // layer
        (21, 1),
        (22, 176), // model
    ];
    for (index, word) in words {
        build[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    for (i, point) in [[-1f32, -1.], [1., -1.], [1., 1.], [-1., 1.]]
        .into_iter()
        .enumerate()
    {
        for (axis, value) in point.into_iter().enumerate() {
            let at = 100 + i * 8 + axis * 4;
            build[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    build[136..140].copy_from_slice(&(4u32 << 24).to_le_bytes());
    build[156..160].copy_from_slice(&10f32.to_le_bytes());
    build[160] = 1; // flat roof
    build[180..184].copy_from_slice(&1u32.to_le_bytes()); // one model layer
    render_scene::assemble(render_scene::Request {
        build_file: &build,
        source: render_scene::Source::Model {
            index: 0,
            height: 4,
            variation: 0,
        },
        original: None,
        suncols: None,
        phase: None,
        camera: None,
        width: crate::frame_target::LOGICAL_SIZE[0],
        height: crate::frame_target::LOGICAL_SIZE[1],
        animated: false,
    })
    .unwrap()
}

#[test]
fn chimney_smoke_takes_the_city_fog() {
    let renderer = renderer();
    let mut scene = synthetic_scene();
    scene.draws = vec![openmt_frontend::chimney_smoke_scene::empty(
        &dust_scene::Assets::synthetic(),
    )];
    // Fit the rising puffs into clip space while keeping w at 1.
    scene.camera = [
        0.02, 0., 0., 0., 0., 0.02, 0., 0., 0., 0., 0.002, 0., 0., 0., 0.5, 1.,
    ];
    let mut smoke = Smoke::new(0, &[[0., -10., 0.]]);
    for tick in 10..30 {
        smoke.tick(tick);
    }
    let draws = scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>();
    let mut prepared = renderer.prepare(&draws, scene.camera, None).unwrap();
    let clear = pixels(&renderer, &prepared, "smoke-fog-clear");
    let mut submit = |scene: &mut Scene, fog, name| {
        scene.fog = fog;
        update_city_smoke(
            &renderer,
            (Some(0), Some(&smoke), 2),
            None,
            CAMERA,
            scene,
            &mut prepared,
        )
        .unwrap();
        pixels(&renderer, &prepared, name)
    };
    let unfogged = submit(&mut scene, None, "smoke-fog-off");
    let fogged = submit(&mut scene, Some(FOG), "smoke-fog-on");
    assert_fog_tints_the_particles(&clear, &unfogged, &fogged);
    assert!(
        submit(&mut scene, None, "smoke-fog-off-again") == unfogged,
        "switching fog off must restore the unfogged smoke"
    );
}

#[test]
fn demolition_dust_takes_the_city_fog() {
    let renderer = renderer();
    let assets = dust_scene::Assets::synthetic();
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let point = Point {
        position: [0., 0., 0.5],
        argb: 0x8000_0000,
        size: 0.5,
        model: 1,
        slot: 0,
    };
    let clear = pixels(
        &renderer,
        &renderer.prepare(&[], identity, None).unwrap(),
        "dust-fog-clear",
    );
    let mut view = dust_scene::View::default();
    let mut submit = |fog, name| {
        view.update(&assets, &renderer, &[point], CAMERA, identity, fog)
            .unwrap();
        pixels(&renderer, view.prepared.as_ref().unwrap(), name)
    };
    // The first update prepares the sixteen streams; later ones refill them.
    let first_fogged = submit(Some(FOG), "dust-fog-first");
    let unfogged = submit(None, "dust-fog-off");
    let fogged = submit(Some(FOG), "dust-fog-on");
    assert_fog_tints_the_particles(&clear, &unfogged, &fogged);
    assert!(
        first_fogged == fogged,
        "preparing and refilling the dust must fog alike"
    );
}
