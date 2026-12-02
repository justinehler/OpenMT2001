//! Original sky dome geometry and daylight colors, 004c3de0/004c4840.
use crate::gameplay_values::render::sky as sky_values;

pub struct Sky {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u16>,
}

#[derive(Clone, Copy, Debug)]
pub struct Star {
    pub position: [f32; 3],
    pub color: u32,
}

/// Original004c41c0 camera-space celestial sprite, before projection.
#[derive(Clone, Copy, Debug)]
pub struct CelestialQuad {
    pub positions: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub texture: usize,
    pub color: u32,
}

/// The scene camera matrix remains explicit:004c41c0 transforms world centers
/// through saved93b248 while the renderer temporarily uses a +Z-facing camera.
pub fn celestial_quads(
    origin: [f32; 3],
    scene_view: [f32; 12],
    angle: f32,
    sun: [f32; 3],
    sun_color: u32,
) -> [CelestialQuad; 2] {
    let sun_center = std::array::from_fn(|i| {
        (f64::from(sun[i]) * sky_values::CELESTIAL_DISTANCE + f64::from(origin[i])) as f32
    });
    let moon_angle = f64::from(angle) + sky_values::MOON_ANGLE_OFFSET;
    let moon_center = [
        (moon_angle.cos() * sky_values::CELESTIAL_DISTANCE + f64::from(origin[0])) as f32,
        (f64::from(moon_angle as f32).sin() * sky_values::CELESTIAL_DISTANCE + f64::from(origin[1]))
            as f32,
        origin[2],
    ];
    std::array::from_fn(|texture| {
        let center =
            crate::camera::transform_scene_point(scene_view, [sun_center, moon_center][texture]);
        let [x, y, z] = center;
        CelestialQuad {
            positions: [
                [
                    x + sky_values::CELESTIAL_EXTENT,
                    y - sky_values::CELESTIAL_EXTENT,
                    z,
                ],
                [
                    x + sky_values::CELESTIAL_EXTENT,
                    y + sky_values::CELESTIAL_EXTENT,
                    z,
                ],
                [
                    x - sky_values::CELESTIAL_EXTENT,
                    y + sky_values::CELESTIAL_EXTENT,
                    z,
                ],
                [
                    x - sky_values::CELESTIAL_EXTENT,
                    y - sky_values::CELESTIAL_EXTENT,
                    z,
                ],
            ],
            uv: [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            texture,
            color: if texture == 0 { sun_color } else { 0xffffffff },
        }
    })
}

/// Original004c3de0 compacts the embedded catalog in input order, retaining
/// positive Y. Coordinates are already in the original sky coordinate system.
pub fn stars(image: &crate::pe::PeImage<'_>) -> Result<Vec<Star>, String> {
    let data = image.game_data()?;
    let Ok(catalogue) = data.get(crate::game_data::presentation::STARS) else {
        return Ok(Vec::new());
    };
    let mut stars = Vec::new();
    for values in &catalogue.records {
        if values[1] > 0. {
            let converted =
                (f64::from(values[3]) * sky_values::STAR_MAGNITUDE_SCALE).trunc() as i32;
            let alpha = sky_values::STAR_BASE_ALPHA.wrapping_sub(converted).min(255);
            stars.push(Star {
                position: [values[0], values[1], values[2]],
                color: (alpha as u32).wrapping_shl(24).wrapping_add(0xffffff),
            });
        }
    }
    Ok(stars)
}

/// Original004c4510 incremental cloud state. Offset3 is retained even though
/// the original vertex loop uses the offset2 delta for both secondary axes.
#[derive(Clone, Copy, Debug, Default)]
pub struct CloudMotion {
    pub offsets: [f32; 4],
    pub previous_tick: u32,
}

impl CloudMotion {
    pub fn advance(&mut self, tick: u32, coordinates: &mut [[f32; 4]]) {
        if tick == self.previous_tick {
            return;
        }
        let elapsed = f64::from(tick.wrapping_sub(self.previous_tick) as f32);
        self.previous_tick = tick;
        let mut first = elapsed * f64::from(sky_values::CLOUD_MOTION[0]);
        let mut vertical = 0f64;
        let mut second = elapsed * f64::from(sky_values::CLOUD_MOTION[1]);
        self.offsets[0] = (f64::from(self.offsets[0]) + first) as f32;
        let mut secondary = f64::from(self.offsets[2]) + second;
        self.offsets[2] = secondary as f32;
        self.offsets[3] = (f64::from(self.offsets[3])
            + f64::from((elapsed * f64::from(sky_values::CLOUD_MOTION[2])) as f32))
            as f32;
        let mut primary = f64::from(self.offsets[0]);
        while primary > 1. {
            primary -= 1.;
            first -= 1.;
        }
        self.offsets[0] = primary as f32;
        let mut v = f64::from(self.offsets[1]);
        while v > 1. {
            v -= 1.;
            vertical -= 1.;
        }
        self.offsets[1] = v as f32;
        if secondary > 1. {
            while secondary > 1. {
                secondary -= 1.;
                second -= 1.;
            }
            self.offsets[2] = secondary as f32;
        }
        for uv in coordinates {
            for (value, delta) in uv.iter_mut().zip([first, vertical, second, second]) {
                *value = (f64::from(*value) + delta) as f32;
            }
        }
    }
}

/// Original004f1260 upper view angle, in degrees.
pub fn upper_view_angle(
    eye: [f32; 3],
    target: [f32; 3],
    up: [f32; 3],
    fov: f32,
) -> Result<f32, String> {
    if !eye
        .into_iter()
        .chain(target)
        .chain(up)
        .chain([fov])
        .all(f32::is_finite)
        || !(0.0..180.0).contains(&fov)
        || fov == 0.
    {
        return Err("invalid sky camera".into());
    }
    let [x, y, z] = std::array::from_fn(|i| f64::from(eye[i]) - f64::from(target[i]));
    // 0x4f1260 preserves a full dome for every authored nondefault up vector.
    // X/Z use numeric zero comparisons (including -0); Y uses its exact word.
    let pitch = if up[0] != 0. || up[1].to_bits() != 1.0f32.to_bits() || up[2] != 0. {
        90.
    } else {
        -y.atan2((z * z + x * x).sqrt()) * f64::from(f32::from_bits(0x42652ee1))
    };
    Ok((pitch + f64::from(fov) * 0.5) as f32)
}

/// Original004c4970 skips the dome below -20 degrees and otherwise submits
/// a prefix of its16 strips. The division retains x87 precision until FTOL.
pub fn visible_strips(upper_angle: f32) -> Result<usize, String> {
    if !upper_angle.is_finite() {
        return Err("non-finite sky angle".into());
    }
    Ok(if upper_angle < sky_values::MINIMUM_VISIBLE_ANGLE {
        0
    } else {
        ((f64::from(upper_angle) / sky_values::VISIBILITY_STRIP_ANGLE
            + sky_values::VISIBILITY_STRIP_OFFSET)
            .trunc() as i32)
            .clamp(1, sky_values::STRIPS as i32) as usize
    })
}

impl Sky {
    /// 004c4840 updates upper cloud colors only; bottom ring remains zero.
    pub fn cloud_colors(&self, sun: [f32; 3]) -> Vec<u32> {
        let mut colors = self.colors(sun);
        colors[..sky_values::SECTORS].fill(0);
        for color in &mut colors[sky_values::SECTORS..] {
            *color = (*color >> 1) & 0x7f7f7f7f;
        }
        colors
    }

    /// Initial cloud coordinates from004c3de0: two texture layers per vertex.
    pub fn cloud_coordinates(&self) -> Vec<[f32; 4]> {
        let mut uv = vec![[0.; 4]; self.positions.len()];
        let mut phi = 0f64;
        for ring in 0..sky_values::STRIPS {
            let tangent = ((f64::from(f32::from_bits(0x3fc90fdb))
                - (phi * f64::from(sky_values::CLOUD_RING_SCALE)
                    + f64::from(sky_values::CLOUD_RING_OFFSET)))
                * f64::from(sky_values::CLOUD_TANGENT_SCALE))
            .tan();
            let mut theta = 0f64;
            for sector in 0..sky_values::SECTORS {
                let u = tangent * theta.cos();
                let v = tangent * f64::from(theta.sin() as f32);
                uv[(ring + 1) * sky_values::SECTORS + sector] = [
                    (u * f64::from(sky_values::CLOUD_TEXTURE_SCALES[0])) as f32,
                    (v * f64::from(sky_values::CLOUD_TEXTURE_SCALES[0])) as f32,
                    (u * f64::from(sky_values::CLOUD_TEXTURE_SCALES[1])) as f32,
                    (f64::from(v as f32) * f64::from(sky_values::CLOUD_TEXTURE_SCALES[1])) as f32,
                ];
                theta += f64::from(sky_values::SECTOR_ANGLE_STEP);
            }
            phi += f64::from(sky_values::RING_ANGLE_STEP);
        }
        // The initializer replaces provisional bottom-ring UVs by extrapolation.
        for sector in 0..sky_values::SECTORS {
            uv[sector] = std::array::from_fn(|i| {
                let first = f64::from(uv[sky_values::SECTORS + sector][i]);
                (first - (f64::from(uv[2 * sky_values::SECTORS + sector][i]) - first)) as f32
            });
        }
        uv
    }

    pub fn original() -> Self {
        let mut positions = Vec::with_capacity((sky_values::STRIPS + 1) * sky_values::SECTORS);
        let step = f64::from(sky_values::SECTOR_ANGLE_STEP);
        let mut theta = 0f64;
        for _ in 0..sky_values::SECTORS {
            positions.push([
                (theta.cos() * sky_values::BOTTOM_RADIUS_SCALE * sky_values::WORLD_SCALE) as f32,
                sky_values::BOTTOM_Y,
                -(theta.sin() * sky_values::BOTTOM_RADIUS_SCALE * sky_values::WORLD_SCALE) as f32,
            ]);
            theta += step;
        }
        let mut phi = 0f64;
        for _ in 0..sky_values::STRIPS {
            let cosine = phi.cos();
            let radius = (cosine + cosine + 1.) as f32;
            let cosine = f64::from(cosine as f32);
            let radius = f64::from(radius);
            let y = (phi.sin() * radius * sky_values::WORLD_SCALE) as f32;
            theta = 0.;
            for _ in 0..sky_values::SECTORS {
                positions.push([
                    (theta.cos() * cosine * radius * sky_values::WORLD_SCALE) as f32,
                    y,
                    -(theta.sin() * cosine * radius * sky_values::WORLD_SCALE) as f32,
                ]);
                theta += step;
            }
            phi += f64::from(sky_values::RING_ANGLE_STEP);
        }
        let mut indices = Vec::with_capacity(sky_values::STRIPS * sky_values::SECTORS * 6);
        for ring in 0..sky_values::STRIPS as u16 {
            for sector in 0..sky_values::SECTORS as u16 {
                let a = ring * sky_values::SECTORS as u16 + sector;
                let b =
                    ring * sky_values::SECTORS as u16 + (sector + 1) % sky_values::SECTORS as u16;
                indices.extend_from_slice(&[
                    a,
                    b,
                    a + sky_values::SECTORS as u16,
                    b,
                    b + sky_values::SECTORS as u16,
                    a + sky_values::SECTORS as u16,
                ]);
            }
        }
        Self { positions, indices }
    }

    pub fn colors(&self, sun: [f32; 3]) -> Vec<u32> {
        let mut colors = vec![0; self.positions.len()];
        for (position, color) in self.positions[sky_values::SECTORS..]
            .iter()
            .zip(&mut colors[sky_values::SECTORS..])
        {
            let direction = position.map(|v| {
                (f64::from(v)
                    * f64::from(crate::gameplay_values::behaviour::SKY_DOME_DIRECTION_SCALE))
                    as f32
            });
            let [r, g, b] = crate::water::sky_color(direction, sun);
            *color = 0xff000000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
        colors.copy_within(sky_values::SECTORS..2 * sky_values::SECTORS, 0);
        colors
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_up_preserves_pinned_upper_angle_bits() {
        // Pin the pitch-only results so the override cannot change ordinary cameras.
        for (eye, target, fov, bits) in [
            ([0., 0., 0.], [0., 0., 1.], 45., 0x41b40000),
            ([10., 10., 10.], [0.; 3], 53., 0xc10c3af1),
            ([0., 1., 0.], [0.; 3], 45., 0xc2870000),
            ([0., -1., 0.], [0.; 3], 45., 0x42e10000),
            ([13.25, 75.5, -91.75], [-4.5, 2.75, 17.125], 53., 0xc0dcf179),
            ([0., 1., 1.], [0.; 3], 45., 0xc1b40000),
        ] {
            for up in [[0., 1., 0.], [-0., 1., -0.]] {
                assert_eq!(
                    upper_view_angle(eye, target, up, fov).unwrap().to_bits(),
                    bits
                );
            }
        }
    }

    #[test]
    fn nondefault_up_overrides_pitch_before_adding_half_fov() {
        for up in [
            [f32::from_bits(1), 1., 0.],
            [0., f32::from_bits(1.0f32.to_bits() - 1), 0.],
            [0., f32::from_bits(1.0f32.to_bits() + 1), 0.],
            [0., 1., -f32::from_bits(1)],
            [0., 0., 0.],
            [0., -1., 0.],
        ] {
            for fov in [1., 45., 53., 179.] {
                let upper = upper_view_angle([0., 100., 0.], [0.; 3], up, fov).unwrap();
                assert_eq!(upper.to_bits(), (90. + fov * 0.5).to_bits(), "{up:?}");
                assert_eq!(visible_strips(upper).unwrap(), 16);
            }
        }
    }

    #[test]
    fn sky_colors_scales_dome_positions_into_directions() {
        let sky = super::Sky::original();
        let sun = [0.0, 1.0, 0.0];
        let colors = sky.colors(sun);
        assert_eq!(colors.len(), sky.positions.len());
        assert_eq!(&colors[..64], &colors[64..128]);
        let direction = sky.positions[64].map(|v| {
            (f64::from(v) * f64::from(crate::gameplay_values::behaviour::SKY_DOME_DIRECTION_SCALE))
                as f32
        });
        let [r, g, b] = crate::water::sky_color(direction, sun);
        let expected = 0xff000000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        assert_eq!(colors[64], expected);
    }

    #[test]
    #[ignore = "requires original cut-scene camera tracks"]
    fn original_flyby_frames_retain_sky_for_nondefault_up() {
        let installer = crate::fixtures::path("INSTALLER");
        let mut entries: Vec<_> = std::fs::read_dir(installer.join("Standard/Cut_scenes"))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        let mut mismatches = 0;
        let mut affected_tracks = 0;
        for entry in entries {
            if !entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tm"))
            {
                continue;
            }
            let bytes = std::fs::read(entry.path()).unwrap();
            let track = crate::flyby::Flyby::parse(&bytes).unwrap();
            let mut tilted = 0;
            for frame in 1..track.frame_count() {
                let camera = track.sample(frame).unwrap();
                if camera.up[0] != 0.
                    || camera.up[1].to_bits() != 1.0f32.to_bits()
                    || camera.up[2] != 0.
                {
                    tilted += 1;
                    let upper =
                        upper_view_angle(camera.eye, camera.target, camera.up, camera.vertical_fov)
                            .unwrap();
                    mismatches += usize::from(upper.to_bits() != 112.5f32.to_bits());
                    mismatches += usize::from(visible_strips(upper).unwrap() != 16);
                }
            }
            eprintln!(
                "{}: {tilted}/{} nondefault-up frames",
                entry.file_name().display(),
                track.frame_count() - 1
            );
            affected_tracks += usize::from(tilted != 0);
        }
        assert!(affected_tracks > 0);
        assert_eq!(
            mismatches, 0,
            "authored tilted cameras must retain all sky/cloud strips"
        );
    }

    #[test]
    #[ignore = "requires original celestial quad observations"]
    fn matches_native_celestial_quads() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_CELESTIAL")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let float = |at| f32::from_bits(word(at));
        assert_eq!(&bytes[..8], b"MTCELES1");
        assert_eq!((word(8), word(12)), (36, 0x027f));
        let mut at = 16;
        for case in 0..36 {
            let origin = std::array::from_fn(|i| float(at + i * 4));
            let angle = float(at + 12);
            let sun = std::array::from_fn(|i| float(at + 16 + i * 4));
            let matrix = std::array::from_fn(|i| float(at + 28 + i * 4));
            at += 76;
            for quad in super::celestial_quads(origin, matrix, angle, sun, 0xffabcdef) {
                assert_eq!(word(at), [0x11111111, 0x22222222][quad.texture]);
                assert_eq!(word(at + 4), quad.color);
                at += 8;
                for value in quad
                    .positions
                    .into_iter()
                    .flatten()
                    .chain(quad.uv.into_iter().flatten())
                {
                    assert_eq!(
                        value.to_bits(),
                        word(at),
                        "celestial case {case} texture {} offset {at}",
                        quad.texture
                    );
                    at += 4;
                }
            }
        }
        assert_eq!(at, bytes.len());
    }
    use super::*;
    #[test]
    #[ignore = "requires original executable and initialized star observations"]
    fn matches_native_stars() {
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_STARS")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSTARS1");
        assert_eq!(word(12), 0x037f);
        let stars = stars(&image).unwrap();
        assert_eq!(stars.len(), word(8) as usize);
        assert_eq!(bytes.len(), 16 + stars.len() * 16);
        for (i, star) in stars.iter().enumerate() {
            assert_eq!(
                star.position.map(f32::to_bits),
                std::array::from_fn(|j| word(16 + i * 16 + j * 4)),
                "star{i} position"
            );
            assert_eq!(star.color, word(28 + i * 16), "star{i} color");
        }
    }
    #[test]
    #[ignore = "requires original incremental cloud animation observations"]
    fn matches_native_cloud_motion() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_CLOUD_MOTION")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTCANIM1");
        assert_eq!((word(8), word(16)), (1088, 0x037f));
        let mut motion = CloudMotion {
            offsets: std::array::from_fn(|i| f32::from_bits(word(20 + i * 4))),
            previous_tick: word(36),
        };
        let mut uv = Sky::original().cloud_coordinates();
        let mut at = 40;
        let check_uv = |uv: &[[f32; 4]], at: &mut usize| {
            for (i, vertex) in uv.iter().enumerate() {
                for (j, value) in vertex.iter().enumerate() {
                    assert_eq!(value.to_bits(), word(*at), "vertex{i} coordinate{j} at{at}");
                    *at += 4;
                }
            }
        };
        check_uv(&uv, &mut at);
        for case in 0..word(12) {
            motion.advance(word(at), &mut uv);
            at += 4;
            for (i, value) in motion.offsets.iter().enumerate() {
                assert_eq!(value.to_bits(), word(at + i * 4), "case{case} offset{i}");
            }
            assert_eq!(motion.previous_tick, word(at + 16));
            at += 20;
            check_uv(&uv, &mut at);
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original cloud coordinate observations"]
    fn matches_native_cloud_coordinates() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_CLOUD_UVS")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTCLOUD2");
        assert_eq!((word(8), word(12)), (1088, 0x037f));
        assert_eq!(word(16), 6);
        for (vertex, uv) in Sky::original().cloud_coordinates().iter().enumerate() {
            for (channel, value) in uv.iter().enumerate() {
                assert_eq!(
                    value.to_bits(),
                    word(20 + vertex * 16 + channel * 4),
                    "vertex{vertex} channel{channel}"
                );
            }
        }
        let mut at = 20 + 1088 * 16;
        for case in 0..word(16) {
            let sun = std::array::from_fn(|i| f32::from_bits(word(at + i * 4)));
            at += 12;
            for (i, color) in Sky::original().cloud_colors(sun).iter().enumerate() {
                assert_eq!(*color, word(at), "cloud color{case} vertex{i}");
                at += 4;
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original sky camera observations"]
    fn matches_native_sky_visibility() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_SKY_VISIBILITY")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSKYVIS");
        assert_eq!(word(12), 0x027f);
        let mut at = 16;
        for case in 0..word(8) {
            let eye = std::array::from_fn(|i| f32::from_bits(word(at + i * 4)));
            let target = std::array::from_fn(|i| f32::from_bits(word(at + 12 + i * 4)));
            let upper =
                upper_view_angle(eye, target, [0., 1., 0.], f32::from_bits(word(at + 24))).unwrap();
            assert_eq!(upper.to_bits(), word(at + 28), "case{case} upper angle");
            assert_eq!(
                visible_strips(upper).unwrap(),
                word(at + 32) as usize,
                "case{case} strips"
            );
            at += 36;
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original sky observations"]
    fn matches_native_sky_geometry_and_colors() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_SKY")).unwrap();
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSKY001");
        let sky = Sky::original();
        assert_eq!((word(8), word(12), word(20)), (1088, 6144, 0x037f));
        let mut at = 24;
        for (i, position) in sky.positions.iter().enumerate() {
            assert_eq!(
                position.map(f32::to_bits),
                [word(at), word(at + 4), word(at + 8)],
                "sky vertex{i}"
            );
            at += 12;
        }
        for &index in &sky.indices {
            assert_eq!(
                index,
                u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
            );
            at += 2;
        }
        for case in 0..word(16) {
            let sun = std::array::from_fn(|i| f32::from_bits(word(at + i * 4)));
            at += 12;
            for (i, color) in sky.colors(sun).into_iter().enumerate() {
                assert_eq!(color, word(at), "sky color{case} vertex{i}");
                at += 4;
            }
        }
        assert_eq!(at, bytes.len());
    }
}
