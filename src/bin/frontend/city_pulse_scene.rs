//! Live-city 004b5760 light points from original flashing-light locators.
use openmt2001::{
    archive::ArchiveIndex,
    flyby::CameraSample,
    game_data::presentation::{FLASHING_LIGHTS, FlashingLights},
    pe::PeImage,
    pulse_lights::PulseLights,
    render_scene::OwnedDraw,
};

use crate::result_presentation::{
    fireworks::Point,
    particles_gpu::{self, FireworkTexture},
};

pub struct Assets {
    positions: [[f32; 3]; 4],
    size: f32,
}

impl Assets {
    /// Absent locator art or an absent executable item disables the lights.
    pub fn load_optional(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Option<Self>, String> {
        let Some(locators) = openmt2001::city_light_locators::optional(index, archive) else {
            return Ok(None);
        };
        Ok(image
            .game_data()?
            .get(FLASHING_LIGHTS)
            .ok()
            .map(|lights| Self::from_positions(locators, lights)))
    }
    fn from_positions([mut first, mut second]: [[f32; 3]; 2], lights: &FlashingLights) -> Self {
        // 004b57a1 raises the two model-placed lights.
        first[1] += lights.y_offset;
        second[1] += lights.y_offset;
        let [third, fourth] = lights.placed;
        Self {
            positions: [first, second, third, fourth],
            size: lights.size,
        }
    }

    /// The first three 004ec0b0 points use the emitter's size. The last
    /// 004ec120 point scales that size by its own row.
    pub fn points(&self, state: &PulseLights) -> [Point; 4] {
        std::array::from_fn(|i| Point {
            position: self.positions[i],
            argb: state.rows()[i].color(),
            size: if i == 3 {
                self.size * state.rows()[i].size() as f32
            } else {
                self.size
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
        let points = if detail == openmt2001::gameplay_values::render::CITY_PULSE_DISABLED_DETAIL {
            &[][..]
        } else {
            &points[..]
        };
        // The city collector stores its scale as the radius, unlike the
        // result collector's separate half-size setup.
        particles_gpu::fill_with_scale(
            draw,
            points,
            camera,
            openmt2001::gameplay_values::render::CITY_PULSE_RADIUS_SCALE,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::render::SurfaceMode;

    /// The lights as the game loads them from the supplied files.
    fn original(exe: &[u8]) -> (Assets, ArchiveIndex, Vec<u8>) {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let image = PeImage::parse(exe).unwrap();
        let assets = Assets::load_optional(&image, &index, &archive)
            .unwrap()
            .unwrap();
        (assets, index, archive)
    }

    #[test]
    fn pulse_lights_draw_as_textured_flares_not_flat_squares() {
        let flare: std::sync::Arc<[u8]> = (0..16u8).flat_map(|i| [i, 0, 0, 255]).collect();
        let flare = FireworkTexture::synthetic(4, 4, flare);
        // Invented positions, size, offsets and colours.
        let assets = Assets::from_positions(
            [[0., -1., 10.], [5., -1., 10.]],
            &FlashingLights {
                size: 2.,
                y_offset: 1.,
                placed: [[-5., 0., 10.], [0., 5., 10.]],
            },
        );
        assert_eq!(assets.positions[0], [0., 0., 10.]);
        assert_eq!(assets.positions[1], [5., 0., 10.]);
        let mut rows = [0u8; 96];
        for (i, color) in [0x00ff00u32, 0xff00ff, 0xffff00, 0x00ffff]
            .into_iter()
            .enumerate()
        {
            let row = &mut rows[i * 24..i * 24 + 24];
            row[4..8].copy_from_slice(&9u32.to_le_bytes());
            row[8..12].copy_from_slice(&(200i32).to_le_bytes());
            row[16..20].copy_from_slice(&(0xc8 << 24 | color).to_le_bytes());
            row[20..24].copy_from_slice(&3u32.to_le_bytes());
        }
        let state = PulseLights::from_bytes(&rows).unwrap();
        assert_eq!(assets.points(&state).map(|p| p.size), [2., 2., 2., 6.]);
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
        // An axis-aligned camera exposes each billboard's full diameter.
        for (quad, point) in draw
            .vertices
            .as_chunks::<6>()
            .0
            .iter()
            .zip(assets.points(&state))
        {
            let left = quad.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
            let right = quad.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max);
            assert_eq!(right - left, point.size + point.size);
        }
        let third = &draw.vertices[12..18];
        assert!(third.iter().all(|v| v[3..6] == [1., 1., 0.]));
        assert!(
            draw.rgba.chunks(4).any(|t| t[0] != t[1]),
            "flare texels kept"
        );
    }

    #[test]
    fn low_detail_clears_live_pulse_draw_and_higher_detail_restores_it() {
        let assets = Assets::from_positions(
            [[1., 2., 3.], [4., 5., 6.]],
            &FlashingLights {
                size: 3.,
                y_offset: 2.,
                placed: [[7.; 3], [8.; 3]],
            },
        );
        let state = PulseLights::from_bytes(&[0; 96]).unwrap();
        let flare = FireworkTexture::synthetic(1, 1, std::sync::Arc::from([127; 4]));
        let mut draw = assets.empty_draw(&flare);
        let camera = CameraSample {
            eye: [0.; 3],
            target: [0., 0., -1.],
            up: [0., 1., 0.],
            vertical_fov: 1.,
        };
        for detail in [2, 0, 1, 0, 2] {
            assets.fill(&mut draw, &state, detail, camera).unwrap();
            let expected = if detail == 0 {
                0
            } else {
                assets.points(&state).len() * 6
            };
            assert_eq!(draw.borrowed().vertices.len(), expected);
            assert_eq!(draw.specular.as_ref().unwrap().len(), expected);
            assert_eq!(draw.diffuse_alpha.as_ref().unwrap().len(), expected);
        }
    }

    #[test]
    #[ignore = "requires original archive and executables of 1.0, 1.2, 1.3 and 1.4"]
    fn native_four_light_submissions_match_in_every_version() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let submissions = ["EXE", "EXE_10", "EXE_12", "EXE_13"].map(|key| {
            let exe = read(key);
            let (assets, index, archive) = original(&exe);
            let image = PeImage::parse(&exe).unwrap();
            let lights = image.game_data().unwrap().get(FLASHING_LIGHTS).unwrap();
            let locators = openmt2001::city_light_locators::read(&index, &archive).unwrap();
            let mut state = PulseLights::from_original(&image).unwrap();
            for _ in 0..50 {
                state.tick();
            }
            let points = assets.points(&state);
            for (point, locator) in points.iter().zip(locators) {
                let raised = [locator[0], locator[1] + lights.y_offset, locator[2]];
                assert_eq!(point.position.map(f32::to_bits), raised.map(f32::to_bits));
            }
            for (point, placed) in points[2..].iter().zip(lights.placed) {
                assert_eq!(point.position.map(f32::to_bits), placed.map(f32::to_bits));
            }
            let last = state.rows()[3].size() as f32;
            assert_eq!(
                points.map(|p| p.size),
                [1., 1., 1., last].map(|n| n * lights.size),
                "{key}"
            );
            points.map(|p| (p.position.map(f32::to_bits), p.argb, p.size.to_bits()))
        });
        assert!(submissions.iter().all(|s| *s == submissions[0]));
    }

    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "requires original flashing-light model and GPU"]
    fn captures_native_pulsing_lights() {
        use glam::Mat4;
        use openmt2001::{camera, render::Renderer};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let (assets, index, archive) = original(&exe);
        let flare = FireworkTexture::load(&index, &archive).unwrap();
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
        for (name, light) in [("pair", 0), ("third", 2), ("fourth", 3)] {
            // Particle submission mirrors z; look at the light from nearby.
            let [x, y, z] = assets.positions[light];
            let target = [x, y, -z];
            let eye = [x, y + 20., -z - 160.];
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
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[..3] != [6, 9, 13]),
                "{name} pulse absent from GPU image"
            );
        }
    }
}
