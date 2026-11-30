//! Live-city 004b5760 light points from original flashing-light locators.
use openmt2001::{
    archive::ArchiveIndex, flyby::CameraSample, pulse_lights::PulseLights, render_scene::OwnedDraw,
};

use crate::result_presentation::{
    fireworks::Point,
    particles_gpu::{self, FireworkTexture},
};

pub struct Assets {
    positions: [[f32; 3]; 4],
}

impl Assets {
    pub fn load(index: &ArchiveIndex, archive: &[u8]) -> Result<Self, String> {
        Ok(Self::from_positions(openmt2001::city_light_locators::read(
            index, archive,
        )?))
    }
    pub fn load_optional(index: &ArchiveIndex, archive: &[u8]) -> Option<Self> {
        openmt2001::city_light_locators::optional(index, archive).map(Self::from_positions)
    }
    fn from_positions([mut first, mut second]: [[f32; 3]; 2]) -> Self {
        // 004b57a1 adds the caller's literal 0.5 to these two heights.
        first[1] = (f64::from(first[1]) + f64::from(0.5f32)) as f32;
        second[1] = (f64::from(second[1]) + f64::from(0.5f32)) as f32;
        Self {
            positions: [
                first,
                second,
                [
                    f32::from_bits(0xc35b199a),
                    f32::from_bits(0x42d36666),
                    f32::from_bits(0xc3c54000),
                ],
                [
                    f32::from_bits(0xc4d670f6),
                    f32::from_bits(0x4308999a),
                    f32::from_bits(0x448ac429),
                ],
            ],
        }
    }

    /// The first three 004ec0b0 points use the emitter's size=5. The last
    /// 004ec120 point scales that size by row3's original integer 7.
    pub fn points(&self, state: &PulseLights) -> [Point; 4] {
        std::array::from_fn(|i| Point {
            position: self.positions[i],
            argb: state.rows()[i].color(),
            size: if i == 3 {
                5. * state.rows()[i].size() as f32
            } else {
                5.
            },
        })
    }

    /// 004b5930 selects texture handle 00687c7c for all four submissions:
    /// the same black-edged billboard flare the result fireworks select at
    /// 004b16d0. It is opaque, so it shows as a glow only with additive
    /// blending; a flat white page draws each light as a solid square.
    pub fn empty_draw(&self, flare: &FireworkTexture) -> OwnedDraw {
        flare.empty_draw()
    }

    pub fn fill(
        &self,
        draw: &mut OwnedDraw,
        state: &PulseLights,
        detail: u8,
        camera: CameraSample,
    ) -> Result<(), String> {
        let points = self.points(state);
        // 004b5930 draws none of these at Low detail (00452770).
        let shown: &[Point] = if detail == 0 { &[] } else { &points };
        // 004ec0b0 and 004ec120 store each point's size as the square's
        // half-width; unlike the result fireworks, nothing halves it.
        particles_gpu::fill_with_scale(draw, shown, camera, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::{pe::PeImage, render::SurfaceMode};

    #[test]
    fn pulse_lights_draw_as_textured_flares_not_flat_squares() {
        let flare: std::sync::Arc<[u8]> = (0..16u8).flat_map(|i| [i, 0, 0, 255]).collect();
        let flare = FireworkTexture::synthetic(4, 4, flare);
        let assets = Assets {
            positions: [
                [0., 0., 10.],
                [5., 0., 10.],
                [-219., 105.7, -394.5],
                [0., 5., 10.],
            ],
        };
        let mut rows = [0u8; 96];
        for (i, color) in [0xff0000u32, 0xff0000, 0x0000ff, 0xffffff]
            .into_iter()
            .enumerate()
        {
            let row = &mut rows[i * 24..i * 24 + 24];
            row[4..8].copy_from_slice(&5u32.to_le_bytes());
            row[8..12].copy_from_slice(&(200i32).to_le_bytes());
            row[16..20].copy_from_slice(&(0xc8 << 24 | color).to_le_bytes());
            row[20..24].copy_from_slice(&7u32.to_le_bytes());
        }
        let state = PulseLights::from_bytes(&rows).unwrap();
        let mut draw = assets.empty_draw(&flare);
        assert_eq!(draw.mode, SurfaceMode::ResultFireworks);
        assert_eq!((draw.width, draw.height), (4, 4));
        assert!(draw.mipmaps);
        let camera = CameraSample {
            eye: [0., 0., 0.],
            target: [0., 0., -1.],
            up: [0., 1., 0.],
            vertical_fov: 1.,
        };
        assets.fill(&mut draw, &state, 2, camera).unwrap();
        // Four camera-facing quads, each sampling the whole flare page.
        assert_eq!(draw.vertices.len(), 24);
        for quad in draw.vertices.chunks(6) {
            let uv = quad.iter().map(|v| [v[6], v[7]]).collect::<Vec<_>>();
            for corner in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
                assert!(uv.contains(&corner));
            }
        }
        let blue = &draw.vertices[12..18];
        assert!(blue.iter().all(|v| v[3..6] == [0., 0., 1.]));
        assert!(
            draw.rgba.chunks(4).any(|t| t[0] != t[1]),
            "flare texels kept"
        );
    }

    // Invented points, sizes and colours.
    fn synthetic_lights() -> (Assets, PulseLights, FireworkTexture, CameraSample) {
        let assets = Assets {
            positions: [[0., 0., 40.], [20., 0., 40.], [0., 20., 40.], [20., 20., 40.]],
        };
        let mut rows = [0u8; 96];
        for row in rows.chunks_mut(24) {
            row[4..8].copy_from_slice(&9u32.to_le_bytes());
            row[16..20].copy_from_slice(&0x8040_2010u32.to_le_bytes());
            row[20..24].copy_from_slice(&3u32.to_le_bytes());
        }
        let camera = CameraSample {
            eye: [0.; 3],
            target: [0., 0., -1.],
            up: [0., 1., 0.],
            vertical_fov: 1.,
        };
        (
            assets,
            PulseLights::from_bytes(&rows).unwrap(),
            FireworkTexture::synthetic(1, 1, vec![255; 4].into()),
            camera,
        )
    }

    #[test]
    fn synthetic_pulse_light_size_is_the_squares_half_width() {
        let (assets, state, flare, camera) = synthetic_lights();
        let mut draw = assets.empty_draw(&flare);
        assets.fill(&mut draw, &state, 2, camera).unwrap();
        let points = assets.points(&state);
        assert_eq!(draw.vertices.len(), points.len() * 6);
        for (quad, point) in draw.vertices.chunks(6).zip(points) {
            for axis in 0..2 {
                let low = quad.iter().map(|v| v[axis]).fold(f32::MAX, f32::min);
                let high = quad.iter().map(|v| v[axis]).fold(f32::MIN, f32::max);
                assert_eq!(
                    [low, high],
                    [
                        point.position[axis] - point.size,
                        point.position[axis] + point.size
                    ]
                );
            }
        }
    }

    #[test]
    fn synthetic_pulse_lights_are_hidden_only_at_low_detail() {
        let (assets, state, flare, camera) = synthetic_lights();
        let mut draw = assets.empty_draw(&flare);
        // One retained surface, as in play, across changes of the option.
        for (detail, quads) in [(2, 4), (0, 0), (1, 4), (0, 0), (2, 4)] {
            assets.fill(&mut draw, &state, detail, camera).unwrap();
            assert_eq!(draw.borrowed().vertices.len(), quads * 6, "detail {detail}");
        }
    }

    #[test]
    #[ignore = "requires original v1.4 archive and executable"]
    fn native_four_light_submissions() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(&index, &archive).unwrap();
        let exe = read("OPENMT2001_EXE");
        let image = PeImage::parse(&exe).unwrap();
        let mut state = PulseLights::from_original(&image).unwrap();
        for _ in 0..50 {
            state.tick();
        }
        let points = assets.points(&state);
        let positions = [
            [0x439800a2, 0x42da5b7e, 0xc47b02de],
            [0x438df838, 0x432f6b21, 0xc47fb79d],
            [0xc35b199a, 0x42d36666, 0xc3c54000],
            [0xc4d670f6, 0x4308999a, 0x448ac429],
        ];
        let colors = [0x0fff0000, 0xf0ff0000, 0x0f0000ff, 0xc3ffffff];
        for (i, point) in points.iter().enumerate() {
            for (axis, expected) in positions[i].into_iter().enumerate() {
                assert_eq!(
                    point.position[axis].to_bits(),
                    expected,
                    "point {i} axis {axis}"
                );
            }
            assert_eq!(point.argb, colors[i], "point {i} color");
            assert_eq!(point.size, if i == 3 { 35. } else { 5. });
        }
    }

    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "requires original flashing-light model and GPU"]
    fn captures_native_pulsing_lights() {
        use glam::Mat4;
        use openmt2001::{camera, render::Renderer};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(&index, &archive).unwrap();
        let flare = FireworkTexture::load(&index, &archive).unwrap();
        let exe = read("OPENMT2001_EXE");
        let image = PeImage::parse(&exe).unwrap();
        let mut state = PulseLights::from_original(&image).unwrap();
        for _ in 0..40 {
            state.tick();
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let folder =
            std::path::PathBuf::from(std::env::var("OPENMT2001_CITY_PULSE_CAPTURE").unwrap());
        std::fs::create_dir_all(&folder).unwrap();
        for (name, eye, target) in [
            ("two-red", [294., 162., 850.], [294., 142., 1013.]),
            ("blue", [-219., 130., 250.], [-219., 106., 394.5]),
            ("white", [-1715., 155., -950.], [-1715., 137., -1110.]),
        ] {
            let camera = CameraSample {
                eye,
                target,
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let mut draw = assets.empty_draw(&flare);
            assets.fill(&mut draw, &state, 2, camera).unwrap();
            let [near, far] = camera::city_clip(eye[1]).unwrap();
            let projection = camera::projection(
                45.,
                near,
                far,
                crate::frame_target::LOGICAL_SIZE[0] as i32,
                crate::frame_target::LOGICAL_SIZE[1] as i32,
                [0., 1., 0., 1.],
            )
            .unwrap();
            let view = camera::view_with_up(eye, target, camera.up);
            let vp =
                (Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&view)).to_cols_array();
            let prepared = renderer.prepare(&[draw.borrowed()], vp, None).unwrap();
            let path = folder.join(format!("city-pulse-{name}.png"));
            crate::capture_test::capture_standalone(&renderer, &prepared, &path.to_string_lossy());
            let mut reader =
                png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()))
                    .read_info()
                    .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let frame = reader.next_frame(&mut pixels).unwrap();
            assert!(
                pixels[..frame.buffer_size()]
                    .chunks_exact(4)
                    .any(|pixel| pixel[..3] != [6, 9, 13]),
                "{name} pulse absent from GPU image"
            );
        }
    }
}
