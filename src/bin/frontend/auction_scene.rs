//! Original4655f0/465c40 auction scene records and4b4580 presentation.
use openmt2001::{
    archive::ArchiveIndex,
    game_data::presentation::{AUCTION_SUN, RESULT_ACTOR_POSITIONS, ResultActorPositions},
    mesh::CachedMesh,
    pe::PeImage,
    render::SurfaceMode,
    render_scene::OwnedDraw,
    scene_assets,
};

/// Used when the player's executable yields no room light: straight overhead.
const OVERHEAD: [f32; 3] = [0., 1., 0.];

const PATHS: [u32; 14] = [
    0x546724, 0x5466f0, 0x5466c8, 0x5466ac, 0x546c8c, 0x546c60, 0x546c38, 0x546c10, 0x546be8,
    0x546bc0, 0x546b9c, 0x546b74, 0x546b48, 0x546b18,
];
const RESULT_PATHS: [u32; 21] = [
    0x546aec, 0x546abc, 0x546a90, 0x546a64, 0x546a38, 0x546a08, 0x5469d8, 0x5469a8, 0x546978,
    0x546948, 0x54691c, 0x5468ec, 0x5468c0, 0x546894, 0x546868, 0x546838, 0x54680c, 0x5467e0,
    0x5467b4, 0x546784, 0x5474fc,
];

#[derive(Clone, Debug)]
pub struct Pose {
    pub model: usize,
    pub position: [f32; 3],
    pub yaw: f32,
    pub frame: usize,
    pub flags: u16,
    pub visible: bool,
}

/// Original scene rows retain their insertion order. The dynamic row0 chair
/// is intentional: retail465c30 (auctioneer animation) is a literal RET.
pub fn initial_layout(characters: &[u32]) -> Result<Vec<Pose>, String> {
    if characters.is_empty() || characters.len() > 6 || characters.iter().any(|&c| c >= 10) {
        return Err("Auction scene requires one to six original characters".into());
    }
    let row = |model, position, flags| Pose {
        model,
        position,
        yaw: 0.,
        frame: 0,
        flags,
        visible: true,
    };
    let mut result = vec![row(0, [0.; 3], 9), row(1, [0., 2., 37.], 9)];
    for position in [
        [14., 0., -2.],
        [14., 0., 22.],
        [-14., 0., -2.],
        [-14., 0., 22.],
    ] {
        result.push(row(2, position, 9));
    }
    result.push(row(3, [0., 2., 37.], 0));
    let mut x = ((characters.len() + 1) as f64 * f64::from(1.4_f32)) as f32;
    for &character in characters {
        x = (f64::from(x) - f64::from(2.8_f32)) as f32;
        result.push(Pose {
            model: 4 + character as usize,
            position: [x, 0.2, 20.],
            yaw: 180.,
            frame: 1,
            flags: 0,
            visible: true,
        });
    }
    let mut x = (-((characters.len() + 1) as f64) * f64::from(1.4_f32)) as f32;
    for _ in characters {
        x = (f64::from(x) + f64::from(2.8_f32)) as f32;
        result.push(Pose {
            model: 3,
            position: [x, 0.2, 20.],
            yaw: 180.,
            frame: 0,
            flags: 9,
            visible: true,
        });
    }
    Ok(result)
}

/// 0x4b46a2 tests live player +0x10 for each character, every presentation.
/// Keep the complete layout so chairs, animation rows and label positions
/// retain their original slot indices even when a character is hidden.
pub fn update_seated(
    poses: &mut [Pose],
    participants: &[openmt2001::auction_labels::Participant],
) -> Result<bool, String> {
    if poses.len() != 7 + participants.len() * 2 {
        return Err("Auction participant count differs from prepared scene".into());
    }
    let mut changed = false;
    for (pose, participant) in poses[7..].iter_mut().zip(participants) {
        changed |= pose.visible != participant.seated;
        pose.visible = participant.seated;
    }
    Ok(changed)
}

///4b3130 submits the winner standing and loser sitting at fixed city positions.
/// Character10 is the original Mr Monopoly fallback in the standing slot;
/// the sitting slot is omitted for that sentinel. Without the executable's
/// positions neither actor is placed.
pub fn result_layout(
    positions: Option<&ResultActorPositions>,
    characters: (u32, u32),
) -> Result<Vec<Pose>, String> {
    if characters.0 > 10 || characters.1 > 10 {
        return Err("Result actor character outside original roster".into());
    }
    let Some(positions) = positions else {
        return Ok(Vec::new());
    };
    let mut poses = vec![Pose {
        model: if characters.0 == 10 {
            20
        } else {
            characters.0 as usize
        },
        position: positions.standing,
        yaw: 0.,
        frame: 0,
        flags: 8,
        visible: true,
    }];
    if characters.1 != 10 {
        poses.push(Pose {
            model: 10 + characters.1 as usize,
            position: positions.seated,
            yaw: 0.,
            frame: 0,
            flags: 8,
            visible: true,
        });
    }
    Ok(poses)
}

struct Model {
    frames: Vec<Vec<[f32; 3]>>,
    parts: Vec<(openmt2001::people::PreparedPart, usize)>,
    uvs: Vec<[f32; 2]>,
}
pub struct Assets {
    models: Vec<Model>,
    surfaces: Vec<OwnedDraw>,
    marker: Option<MarkerTexture>,
    /// Light of draws that carry no sampled city light.
    sun: [f32; 3],
    result_positions: Option<ResultActorPositions>,
}

struct MarkerTexture {
    surface: OwnedDraw,
    uv: [f32; 4],
}

pub use openmt2001::audio_requests::gameplay::AuctionActorCue as ActorCue;

#[derive(Clone, Copy, Debug)]
struct FrameRange {
    start: u16,
    end: u16,
}

#[derive(Clone, Debug)]
struct Actor {
    character: u32,
    ranges: [FrameRange; 3],
    frame: u16,
    end: u16,
    pending: u32,
}

/// The original 465c40 calls 465980(kind 1), then kind 7 for each actor.
/// Kind 7 installs a type-2 4eccc0 animation whose 4ecc20 completion callback
/// dispatches the current pending kind. 4ece30 advances it once per logic tick.
pub struct Actors {
    pub poses: Vec<Pose>,
    rows: Vec<Actor>,
    bid_voice_suppressed: bool,
}

impl Actors {
    /// 4d9fc3 reads pool 685968. Its first descriptor is appended at 465cbb;
    /// the six scenery rows belong to the separate pool drawn at 4b461d.
    pub fn script_actor_position(&self, actor: i32, component: usize) -> Result<f64, String> {
        let actor = usize::try_from(actor).map_err(|_| "negative auction actor index")?;
        let pose = self
            .poses
            .get(6..)
            .and_then(|actors| actors.get(actor))
            .ok_or("auction actor descriptor index outside scene")?;
        pose.position
            .get(component)
            .copied()
            .map(f64::from)
            .ok_or_else(|| "invalid actor coordinate".into())
    }

    pub fn from_original(
        image: &PeImage<'_>,
        assets: &Assets,
        characters: &[u32],
    ) -> Result<Self, String> {
        let poses = initial_layout(characters)?;
        let mut rows = Vec::with_capacity(characters.len());
        for &character in characters {
            let read = |address: u32| -> Result<u16, String> {
                let at = address + character * 4;
                Ok(u16::from_le_bytes(image.at(at, 2)?.try_into().unwrap()))
            };
            // 4659f4/465a37/465b7f pass these exact start/end table words
            // to 4ecde0. The end is exclusive in the 4ece30 comparison.
            let ranges = [
                FrameRange {
                    start: read(0x53c55c)?,
                    end: read(0x53c584)?,
                },
                FrameRange {
                    start: read(0x53c5ac)?,
                    end: read(0x53c5d4)?,
                },
                FrameRange {
                    start: read(0x53c5fc)?,
                    end: read(0x53c624)?,
                },
            ];
            let model = assets
                .models
                .get(4 + character as usize)
                .ok_or("Auction actor model")?;
            for range in ranges {
                if range.start >= range.end || usize::from(range.end) > model.frames.len() {
                    return Err(format!(
                        "Auction character {character} has invalid original frame range"
                    ));
                }
            }
            rows.push(Actor {
                character,
                ranges,
                frame: ranges[0].start,
                end: ranges[0].end,
                pending: 1,
            });
        }
        Ok(Self {
            poses,
            rows,
            bid_voice_suppressed: false,
        })
    }

    pub fn set_bid_voice_suppressed(&mut self, suppressed: bool) {
        self.bid_voice_suppressed = suppressed;
    }

    /// 464769 plays the third character voice immediately after the auction
    /// rotation reports no winner; it does not wait for an actor animation.
    pub fn withdraw(&self, participant: u32) -> Result<ActorCue, String> {
        let row = self
            .rows
            .get(participant as usize)
            .ok_or("Auction withdraw participant outside prepared scene")?;
        Ok(ActorCue::Withdraw {
            participant,
            character: row.character,
            suppressed: self.bid_voice_suppressed,
        })
    }

    /// Incoming kind 2/5 only changes the stored state at 7f92bc. It does not
    /// play a sound or replace the running animation before its callback.
    pub fn effect(&mut self, participant: u32, kind: u32) -> Result<(), String> {
        if !(1..=5).contains(&kind) {
            return Err(format!("Unsupported auction actor effect {kind}"));
        }
        let row = self
            .rows
            .get_mut(participant as usize)
            .ok_or("Auction actor participant outside prepared scene")?;
        row.pending = kind;
        Ok(())
    }

    pub fn advance(&mut self) -> Vec<ActorCue> {
        let mut cues = Vec::new();
        for (participant, row) in self.rows.iter_mut().enumerate() {
            row.frame += 1;
            if row.frame >= row.end {
                let (range, next) = match row.pending {
                    1 => (row.ranges[0], 1),
                    2 => {
                        cues.push(ActorCue::Bid {
                            participant: participant as u32,
                            character: row.character,
                            suppressed: self.bid_voice_suppressed,
                        });
                        (row.ranges[1], 1)
                    }
                    3 => (row.ranges[0], 4),
                    4 => (row.ranges[0], 5),
                    5 => {
                        cues.push(ActorCue::Win {
                            character: row.character,
                        });
                        cues.push(ActorCue::Applause);
                        (row.ranges[2], 1)
                    }
                    _ => unreachable!("effect validates pending kinds"),
                };
                row.frame = range.start;
                row.end = range.end;
                row.pending = next;
            }
            self.poses[7 + participant].frame = usize::from(row.frame);
        }
        cues
    }
}
impl Assets {
    pub fn prepare(
        &self,
        renderer: &openmt2001::render::Renderer,
        characters: &[u32],
    ) -> Result<openmt2001::render::PreparedScene, String> {
        let draws = self.auction_draws(&initial_layout(characters)?, None)?;
        renderer.prepare(
            &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
            Self::camera_matrix()?,
            None,
        )
    }

    pub fn refresh(
        &self,
        renderer: &openmt2001::render::Renderer,
        poses: &[Pose],
        scene: &mut openmt2001::render::PreparedScene,
        world_size: [f32; 2],
        camera: openmt2001::flyby::CameraSample,
        podium_x: Option<u32>,
    ) -> Result<(), String> {
        let draws = self.auction_draws(poses, podium_x)?;
        renderer.refresh_prepared(
            scene,
            &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
            Self::camera_matrix_for_pose(camera, world_size)?,
            None,
        )
    }

    pub(crate) fn camera_matrix() -> Result<[f32; 16], String> {
        Self::camera_matrix_for_size([1280., 960.])
    }

    pub(crate) fn camera_matrix_for_size(world_size: [f32; 2]) -> Result<[f32; 16], String> {
        Self::camera_matrix_for_pose(initial_camera(), world_size)
    }

    pub fn camera_matrix_for_pose(
        sample: openmt2001::flyby::CameraSample,
        world_size: [f32; 2],
    ) -> Result<[f32; 16], String> {
        let [near, far] = openmt2001::camera::city_clip(sample.eye[1])?;
        let projection = openmt2001::camera::projection_for_size(
            sample.vertical_fov,
            near,
            far,
            world_size,
            [0., 1., 0., 1.],
        )?;
        let view = openmt2001::camera::view_with_up(sample.eye, sample.target, sample.up);
        let matrix = (glam::Mat4::from_cols_array(&projection)
            * glam::Mat4::from_cols_array(&view))
        .to_cols_array();
        Ok(matrix)
    }
    pub fn load(image: &PeImage<'_>, index: &ArchiveIndex, archive: &[u8]) -> Result<Self, String> {
        Self::load_paths(image, index, archive, &PATHS, false)
    }
    pub fn load_result(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        Self::load_paths(image, index, archive, &RESULT_PATHS, true)
    }
    fn load_paths(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &[u8],
        paths: &[u32],
        result: bool,
    ) -> Result<Self, String> {
        let textures = if result {
            scene_assets::result_textures(image, index, archive, 1280)?
        } else {
            scene_assets::auction_textures(image, index, archive, 1280)?
        };
        let (pages, regions) = scene_assets::scenery_pages(&textures)?;
        let surfaces: Vec<_> = pages
            .into_iter()
            .map(|page| {
                OwnedDraw::texture_page(
                    if openmt2001::texture::uploaded_page_flags(page.flags) & 0x8000 != 0 {
                        SurfaceMode::StaticOpaque
                    } else {
                        SurfaceMode::StaticLit
                    },
                    page.side,
                    page.side,
                    page.rgba.into(),
                )
            })
            .collect();
        let marker = if result {
            None
        } else {
            let panels = openmt2001::panels::FontPanels::from_v14(image, index, archive, 1280)?;
            // 0x4bd6f0 registers the first billboard at 0x6858e8.
            let region = regions
                .get(panels.billboards.start)
                .ok_or("Auction marker texture")?;
            let mut surface = surfaces[region.page].clone();
            surface.mode = SurfaceMode::Celestial;
            Some(MarkerTexture {
                surface,
                uv: region.uv,
            })
        };
        let mut models = Vec::new();
        for &address in paths {
            let name = image.at(address, 260)?;
            let end = name
                .iter()
                .position(|b| *b == 0)
                .ok_or("Auction path terminator")?;
            let name = std::str::from_utf8(&name[..end]).map_err(|e| e.to_string())?;
            let entry = index
                .find(name)
                .ok_or_else(|| format!("Missing auction model {name}"))?;
            let mesh = CachedMesh::parse(
                archive
                    .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                    .ok_or("Auction model range")?,
            )?;
            let materials = mesh
                .texture_names
                .iter()
                .map(|name| {
                    let key = name.rsplit('\\').next().unwrap();
                    textures
                        .iter()
                        .position(|texture| {
                            texture.name.as_ref().is_some_and(|name| {
                                name.as_bytes().get(..key.len()).is_some_and(|prefix| {
                                    prefix.eq_ignore_ascii_case(key.as_bytes())
                                })
                            })
                        })
                        .map(|i| &regions[i])
                        .or_else(|| {
                            // Original4ffb56 returns texture slot zero when
                            // these non-file material names miss registration.
                            (key.eq_ignore_ascii_case("standing_poses_phong3")
                                || key.eq_ignore_ascii_case("maya_models_white4by4.tt"))
                            .then(|| regions.first())
                            .flatten()
                        })
                        .ok_or_else(|| format!("Unresolved auction texture {key}"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let uvs = scene_assets::scenery_mesh_uvs(
                &mesh,
                &materials.iter().map(|r| r.uv).collect::<Vec<_>>(),
            )?;
            let prepared = openmt2001::people::prepare_mesh(&mesh, &mesh)?;
            let parts = prepared
                .parts
                .into_iter()
                .map(|part| {
                    let texture =
                        u16::from_le_bytes(part.material_header[4..6].try_into().unwrap()) as usize;
                    let page = materials.get(texture).ok_or("Auction part material")?.page;
                    Ok((part, page))
                })
                .collect::<Result<_, String>>()?;
            let frames = (0..mesh.frames)
                .map(|frame| mesh.positions(frame))
                .collect::<Result<_, _>>()?;
            models.push(Model { frames, parts, uvs });
        }
        let data = image.game_data()?;
        Ok(Self {
            models,
            surfaces,
            marker,
            sun: data.get(AUCTION_SUN).map_or(OVERHEAD, |sun| sun.direction),
            result_positions: data.get(RESULT_ACTOR_POSITIONS).ok().copied(),
        })
    }

    /// The result actors at the positions held by the player's executable.
    pub fn result_layout(&self, characters: (u32, u32)) -> Result<Vec<Pose>, String> {
        result_layout(self.result_positions.as_ref(), characters)
    }

    /// 0x4b4580 paints the room, then 0x466160, then the actor descriptors.
    fn auction_draws(
        &self,
        poses: &[Pose],
        podium_x: Option<u32>,
    ) -> Result<Vec<OwnedDraw>, String> {
        if poses.len() < 9 || !(poses.len() - 7).is_multiple_of(2) {
            return Err("Auction marker layout missing roster seats".into());
        }
        let mut draws = self.draws(&poses[..6])?;
        let marker = self
            .marker
            .as_ref()
            .ok_or("Auction marker resource missing")?;
        draws.push(marker.draw(poses, podium_x));
        draws.extend(self.draws(&poses[6..])?);
        Ok(draws)
    }

    pub fn draws(&self, poses: &[Pose]) -> Result<Vec<OwnedDraw>, String> {
        self.draws_lit(poses, None)
    }

    /// 004b3a2b enables the result actor's camera highlight before 004b3130.
    /// Rebuild on each camera sample: the original 004f2390 does so per draw.
    pub fn draws_result(
        &self,
        poses: &[Pose],
        light: &openmt2001::lighting::SceneLight,
        eye: [f32; 3],
    ) -> Result<Vec<OwnedDraw>, String> {
        self.draws_lit(poses, Some((light, eye)))
    }

    fn draws_lit(
        &self,
        poses: &[Pose],
        result: Option<(&openmt2001::lighting::SceneLight, [f32; 3])>,
    ) -> Result<Vec<OwnedDraw>, String> {
        let palette = if let Some((light, _)) = result {
            openmt2001::lighting::Palette::new(
                light.diffuse,
                light.ambient,
                light.diffuse,
                0,
                light.scale,
            )
        } else {
            openmt2001::lighting::Palette::new(u32::MAX, 0x3f3f3f, u32::MAX, 0, 1.)
        };
        let sun = result.map_or(self.sun, |(light, _)| light.direction);
        let rgb = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let mut draws = self.surfaces.clone();
        for pose in poses.iter().filter(|pose| pose.visible) {
            let model = self.models.get(pose.model).ok_or("Auction pose model")?;
            let positions = model.frames.get(pose.frame).ok_or("Auction pose frame")?;
            let radians = f64::from((f64::from(pose.yaw) * f64::from(0.017453292_f32)) as f32);
            let (s, c) = radians.sin_cos();
            let s = f64::from(s as f32);
            let matrix = [
                [c as f32, 0., s as f32],
                [0., 1., 0.],
                [(-s) as f32, 0., c as f32],
                pose.position,
            ];
            let sun = if result.is_some() {
                [sun[0], sun[1], -sun[2]]
            } else {
                sun
            };
            let local_sun = std::array::from_fn(|i| {
                (f64::from(sun[2]) * f64::from(matrix[i][2])
                    + (f64::from(sun[1]) * f64::from(matrix[i][1])
                        + f64::from(sun[0]) * f64::from(matrix[i][0]))) as f32
            });
            let half = result.map(|(_, eye)| {
                let delta = [
                    eye[0] - pose.position[0],
                    eye[1] - pose.position[1],
                    -(eye[2] - pose.position[2]),
                ];
                let local_eye = std::array::from_fn(|i| {
                    (f64::from(delta[2]) * f64::from(matrix[i][2])
                        + (f64::from(delta[1]) * f64::from(matrix[i][1])
                            + f64::from(delta[0]) * f64::from(matrix[i][0])))
                        as f32
                });
                crate::result_presentation::lighting::camera_half(local_sun, local_eye, [0.; 3])
            });
            let mut transform = openmt2001::people::PeopleTransform {
                matrix,
                translation_only: pose.yaw == 0.,
            };
            transform.matrix[2] = transform.matrix[2].map(|v| -v);
            for (part, page) in &model.parts {
                let draw = &mut draws[*page];
                for triangle in &part.triangles {
                    for &local in triangle {
                        let local = local as usize;
                        let source = part.source_vertices[local];
                        let p = transform.position(positions[source]);
                        let uv = model.uvs[source];
                        let shades = if let Some(half) = half {
                            crate::result_presentation::lighting::shade_vertex(
                                &palette,
                                part.normals[local],
                                local_sun,
                                half,
                            )?
                        } else {
                            palette.shade_static(part.normals[local], local_sun)?
                        };
                        let color = rgb(shades[0]);
                        draw.vertices
                            .push([p[0], p[1], p[2], color[0], color[1], color[2], uv[0], uv[1]]);
                        draw.specular.as_mut().unwrap().push(rgb(shades[1]));
                    }
                }
            }
        }
        draws.retain(|draw| !draw.vertices.is_empty());
        // Original4f22d0/4f2160 submit opaque queued pages before blended
        // pages. Transparent texels still write depth in the original state.
        draws.sort_by_key(|draw| u8::from(draw.mode != SurfaceMode::StaticOpaque));
        Ok(draws)
    }
}

impl MarkerTexture {
    /// 0x466050/0x466160: floor quads use the same texture and state as the sun,
    /// with depth disabled only for this pass. Actors subsequently cover them.
    fn draw(&self, poses: &[Pose], podium_x: Option<u32>) -> OwnedDraw {
        let mut draw = self.surface.clone();
        draw.specular = None;
        let mut alpha = Vec::new();
        let mut quad = |x: f32, z: f32, extent: f32, shade: u8| {
            let corners = [
                [x - extent, z - extent],
                [x + extent, z - extent],
                [x + extent, z + extent],
                [x - extent, z + extent],
            ];
            let uv: [[f32; 2]; 4] = [[0.98, 0.98], [0.02, 0.98], [0.02, 0.02], [0.98, 0.02]];
            for i in [0, 1, 2, 0, 2, 3] {
                let [x, z] = corners[i];
                let rgb = f32::from(shade) / 255.;
                let [u, v] = std::array::from_fn(|axis| {
                    (f64::from(uv[i][axis]) * f64::from(self.uv[axis])
                        + f64::from(self.uv[axis + 2])) as f32
                });
                draw.vertices.push([x, 0., z, rgb, rgb, rgb, u, v]);
                alpha.push(63);
            }
        };
        if let Some(x) = podium_x {
            quad(f32::from_bits(x), 20., 1.6, 127);
        }
        let count = (poses.len() - 7) / 2;
        for seat in &poses[7..7 + count] {
            quad(seat.position[0], seat.position[2], 1., 0);
        }
        draw.diffuse_alpha = Some(alpha);
        draw
    }
}

pub fn initial_camera() -> openmt2001::flyby::CameraSample {
    let angle = f64::from(std::f32::consts::FRAC_PI_2);
    openmt2001::flyby::CameraSample {
        eye: [
            (angle.cos() * 10.) as f32,
            10.,
            (angle.sin() * 10. + 30.) as f32,
        ],
        target: [0., 5., 30.],
        up: [0., 1., 0.],
        vertical_fov: 35.,
    }
}

/// 465e30 builds a 32-sided fan, radius 1.6, with its tip eight units up.
/// 4661d0 places it in world space after the room and actors have been drawn.
pub fn spotlight_draw(
    poses: &[Pose],
    spotlights: &[openmt2001::auction_spotlights::Spotlight],
) -> Result<OwnedDraw, String> {
    let mut draw = OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, vec![255; 4].into());
    draw.mipmaps = false;
    draw.specular = None;
    let mut alphas = Vec::new();
    for light in spotlights {
        let seat = poses
            .get(7 + light.participant)
            .ok_or("Auction spotlight seat missing")?;
        let x = light.turn_x.map_or(seat.position[0], f32::from_bits);
        let ring = |segment: usize| {
            let angle = (segment + 1) as f64 * f64::from(0.19634955_f32);
            [
                x + (angle.cos() * f64::from(1.6_f32)) as f32,
                0.,
                seat.position[2] + (angle.sin() * f64::from(1.6_f32)) as f32,
            ]
        };
        for segment in 0..32 {
            for (position, alpha) in [
                ([x, 8., seat.position[2]], light.tip_alpha),
                (ring(segment), light.rim_alpha),
                (ring((segment + 1) % 32), light.rim_alpha),
            ] {
                draw.vertices
                    .push([position[0], position[1], position[2], 1., 1., 1., 0., 0.]);
                alphas.push(alpha);
            }
        }
    }
    draw.diffuse_alpha = Some(alphas);
    Ok(draw)
}

#[test]
fn spotlight_geometry_uses_controller_seats_and_vertex_alpha() {
    for count in 1..=6 {
        let poses = initial_layout(&vec![0; count]).unwrap();
        for participant in 0..count {
            assert_eq!(
                openmt2001::auction_spotlights::seat_x(count, participant as u32).to_bits(),
                poses[7 + participant].position[0].to_bits(),
            );
        }
    }
    let poses = initial_layout(&[0, 2, 8]).unwrap();
    let mut record = [0; 344];
    record[8] = 1;
    record[20] = 1;
    record[0x50..0x54].copy_from_slice(&u32::MAX.to_le_bytes());
    record[0x58..0x5c].copy_from_slice(&1u32.to_le_bytes());
    let lights = openmt2001::auction_spotlights::from_record(&record, 3, 31, (-1.25_f32).to_bits());
    let draw = spotlight_draw(&poses, &lights).unwrap();
    assert_eq!(draw.mode, SurfaceMode::StaticLit);
    assert_eq!(draw.vertices.len(), 192);
    let alpha = draw.diffuse_alpha.as_ref().unwrap();
    assert_eq!(&draw.vertices[0][..3], &[poses[7].position[0], 8., 20.]);
    assert_eq!(&draw.vertices[96][..3], &[-1.25, 8., 20.]);
    assert_eq!(&alpha[..3], &[80, 5, 5]);
    assert_eq!(&alpha[96..99], &[255, 5, 5]);
    for triangle in draw.vertices.as_chunks::<3>().0 {
        assert_eq!(triangle[1][1], 0.);
        assert_eq!(triangle[2][1], 0.);
    }
    record[20] = 0;
    let lights = openmt2001::auction_spotlights::from_record(&record, 3, 31, (-1.25_f32).to_bits());
    assert_eq!(spotlight_draw(&poses, &lights).unwrap().vertices.len(), 96);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_camera_actor_positions_exclude_scenery_and_retain_hidden_slots() {
        let mut poses = initial_layout(&[9, 3]).unwrap();
        for (index, pose) in poses.iter_mut().enumerate() {
            let index = index as f32;
            pose.position = [index + 0.25, index + 10.5, -index - 0.75];
        }
        poses[7].visible = false;
        let expected = poses[6..].iter().map(|p| p.position).collect::<Vec<_>>();
        let actors = Actors {
            poses,
            rows: Vec::new(),
            bid_voice_suppressed: false,
        };
        for (actor, position) in expected.iter().enumerate() {
            for (component, value) in position.iter().enumerate() {
                assert_eq!(
                    actors
                        .script_actor_position(actor as i32, component)
                        .unwrap(),
                    f64::from(*value)
                );
            }
        }
        assert!(actors.script_actor_position(-1, 0).is_err());
        assert!(
            actors
                .script_actor_position(expected.len() as i32, 0)
                .is_err()
        );
        assert!(actors.script_actor_position(0, 3).is_err());

        // Exercise the registered Lua tuple adapter used by the shipped auction
        // camera, rather than substituting participant or scene-row indices.
        let mut runtime = openmt2001::lua4::Runtime::new().unwrap();
        openmt2001::level_script::camera::register(&mut runtime).unwrap();
        let mut hooks = openmt2001::session::Hooks::new();
        hooks.script_camera = Some(Box::new(move |request| {
            let openmt2001::camera::script_api::Request::ActorPosition { actor, component } =
                request
            else {
                return Err("unexpected camera request".into());
            };
            actors.script_actor_position(actor, component).map(Some)
        }));
        for actor in [0, 1, expected.len() - 1] {
            runtime
                .execute(
                    "auction actor camera",
                    format!("X,Y,Z,W=Camera.GetActorPosition({actor})").as_bytes(),
                    &mut |id, args| openmt2001::level_script::camera::handle(id, args, &mut hooks),
                )
                .unwrap();
            for (name, value) in ["X", "Y", "Z"].into_iter().zip(expected[actor]) {
                assert_eq!(runtime.number(name).unwrap(), Some(f64::from(value)));
            }
            assert_eq!(runtime.number("W").unwrap(), None);
        }
    }

    #[test]
    fn auction_floor_markers_cover_every_slot_and_follow_the_smoothed_podium() {
        let marker = MarkerTexture {
            surface: OwnedDraw::texture_page(SurfaceMode::Celestial, 2, 2, vec![123; 16].into()),
            uv: [0.5, 0.25, 0.125, 0.375],
        };
        let mut poses = initial_layout(&[0, 1, 2, 3, 4, 5]).unwrap();
        // A hidden actor retains its seat patch, independently of participation.
        poses[8].visible = false;
        // Read both X and Z from the descriptor rather than reconstructing a row.
        poses[9].position = [-3.25, 0.2, 22.];
        let corners = [0, 1, 2, 0, 2, 3];
        let expected_uv = [[0.615, 0.62], [0.135, 0.62], [0.135, 0.38], [0.615, 0.38]];
        for podium in [Some((-1.25_f32).to_bits()), None] {
            let draw = marker.draw(&poses, podium);
            assert_eq!(draw.mode, SurfaceMode::Celestial);
            assert_eq!([draw.width, draw.height], [2, 2]);
            assert!(std::sync::Arc::ptr_eq(&draw.rgba, &marker.surface.rgba));
            assert!(draw.mipmaps);
            assert!(draw.secondary.is_none());
            assert!(draw.specular.is_none());
            let alpha = draw.diffuse_alpha.as_ref().unwrap();
            assert_eq!(alpha.len(), draw.vertices.len());
            assert!(alpha.iter().all(|&value| value == 63));
            let expected = podium
                .into_iter()
                .map(|_| (-1.25, 20., 1.6, 127u8))
                .chain(
                    poses[7..13]
                        .iter()
                        .map(|p| (p.position[0], p.position[2], 1., 0u8)),
                )
                .collect::<Vec<_>>();
            assert_eq!(expected.len(), if podium.is_some() { 7 } else { 6 });
            assert_eq!(draw.vertices.len(), expected.len() * 6);
            assert_eq!(draw.borrowed().vertices.len(), draw.vertices.len());
            for (quad, &(x, z, extent, shade)) in
                draw.vertices.as_chunks::<6>().0.iter().zip(&expected)
            {
                let positions = [
                    [x - extent, 0., z - extent],
                    [x + extent, 0., z - extent],
                    [x + extent, 0., z + extent],
                    [x - extent, 0., z + extent],
                ];
                for (vertex, corner) in quad.iter().zip(corners) {
                    assert_eq!(&vertex[..3], &positions[corner]);
                    assert_eq!(&vertex[3..6], &[f32::from(shade) / 255.; 3]);
                    for axis in 0..2 {
                        assert!((vertex[6 + axis] - expected_uv[corner][axis]).abs() < 1e-7);
                    }
                }
            }
        }
    }

    #[test]
    fn result_actors_stand_where_the_supplied_positions_put_them() {
        // Invented positions.
        let positions = ResultActorPositions {
            standing: [71., 72., 73.],
            seated: [81., 82., 83.],
        };
        let placed = |characters| {
            result_layout(Some(&positions), characters)
                .unwrap()
                .iter()
                .map(|pose| (pose.model, pose.position))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            placed((2, 3)),
            [(2, positions.standing), (13, positions.seated)]
        );
        assert_eq!(placed((10, 10)), [(20, positions.standing)]);
        assert!(result_layout(None, (2, 3)).unwrap().is_empty());
        assert!(result_layout(None, (11, 0)).is_err());
    }

    #[test]
    fn auction_draw_list_places_markers_between_room_and_actors() {
        let surface = || OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, vec![255; 4].into());
        let assets = Assets {
            sun: OVERHEAD,
            result_positions: None,
            surfaces: vec![surface()],
            marker: Some(MarkerTexture {
                surface: OwnedDraw::texture_page(SurfaceMode::Celestial, 1, 1, vec![255; 4].into()),
                uv: [1., 1., 0., 0.],
            }),
            models: (0..10)
                .map(|_| Model {
                    frames: vec![vec![[0.; 3]]; 2],
                    uvs: vec![[0.; 2]],
                    parts: vec![(
                        openmt2001::people::PreparedPart {
                            source_vertices: vec![0],
                            triangles: vec![[0; 3]],
                            normals: vec![[0., 1., 0.]],
                            uvs: vec![[0.; 2]],
                            material_header: [0; 20],
                        },
                        0,
                    )],
                })
                .collect(),
        };
        let draws = assets
            .auction_draws(&initial_layout(&[0, 1, 2, 3, 4, 5]).unwrap(), Some(0))
            .unwrap();
        assert_eq!(
            draws.iter().map(|d| d.mode).collect::<Vec<_>>(),
            [
                SurfaceMode::StaticLit,
                SurfaceMode::Celestial,
                SurfaceMode::StaticLit
            ]
        );
        assert_eq!(draws[0].vertices.len(), 6 * 3);
        assert_eq!(draws[1].vertices.len(), 7 * 6);
        assert_eq!(draws[2].vertices.len(), 13 * 3);
        for draw in draws {
            for count in [
                draw.specular.as_ref().map(Vec::len),
                draw.diffuse_alpha.as_ref().map(Vec::len),
                draw.secondary.as_ref().map(|s| s.uv.len()),
            ]
            .into_iter()
            .flatten()
            {
                assert_eq!(count, draw.vertices.len());
            }
            assert_eq!(draw.borrowed().vertices.len(), draw.vertices.len());
        }
    }

    #[test]
    fn auction_seats_follow_live_player_activity_and_keep_all_labels() {
        use openmt2001::auction_labels::{Participant, Text};
        let mut record = [0; 344];
        record[0x50..0x54].copy_from_slice(&1u32.to_le_bytes()); // seller
        record[0x60..0x64].copy_from_slice(&u32::MAX.to_le_bytes());
        for slot in [0, 3, 4] {
            record[8 + slot * 12] = 1;
        }
        record[0x12 + 2 * 12] = 1; // permanently left the auction
        let mut players = (0u32..6)
            .map(|slot| {
                let mut bytes = vec![0; 0x650];
                bytes[0x10] = if slot == 5 { 0 } else { 2 };
                bytes[0x150..0x154].copy_from_slice(&slot.to_le_bytes());
                bytes[0x158..0x15d].copy_from_slice(b"Horse");
                openmt2001::player_manager::Player {
                    reference: slot + 1,
                    bytes,
                    auxiliaries: vec![],
                }
            })
            .collect::<Vec<_>>();
        let snapshot = |players: &[openmt2001::player_manager::Player]| {
            players
                .iter()
                .enumerate()
                .map(|(slot, player)| {
                    Participant::from_records(&record, slot, player, -1237.).unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut poses = initial_layout(&[0, 1, 2, 3, 4, 5]).unwrap();
        let participants = snapshot(&players);
        assert!(update_seated(&mut poses, &participants).unwrap());
        assert_eq!(participants.len(), 6);
        assert_eq!(participants[5].name, b"Horse");
        assert_eq!(participants[5].label.cash, -1237);
        assert_eq!(participants[5].label.status, Text::Empty);
        assert!(poses[13..].iter().all(|pose| pose.visible)); // all six chairs
        assert_eq!(
            poses[7..13]
                .iter()
                .map(|pose| pose.visible)
                .collect::<Vec<_>>(),
            [true, true, true, true, true, false]
        );

        // Exercise the actual draw submission with tiny synthetic geometry:
        // one triangle per character, no original files or GPU required.
        let assets = Assets {
            sun: OVERHEAD,
            result_positions: None,
            marker: None,
            surfaces: vec![OwnedDraw::texture_page(
                SurfaceMode::StaticLit,
                1,
                1,
                vec![255; 4].into(),
            )],
            models: (0..10)
                .map(|model| Model {
                    frames: vec![vec![[0.; 3]]; 2],
                    uvs: vec![[0.; 2]],
                    parts: if model < 4 {
                        vec![]
                    } else {
                        vec![(
                            openmt2001::people::PreparedPart {
                                source_vertices: vec![0],
                                triangles: vec![[0; 3]],
                                normals: vec![[0., 1., 0.]],
                                uvs: vec![[0.; 2]],
                                material_header: [0; 20],
                            },
                            0,
                        )]
                    },
                })
                .collect(),
        };
        let draws = assets.draws(&poses).unwrap();
        assert_eq!(draws.len(), 1);
        let submitted_x = |draws: &[OwnedDraw]| {
            draws[0]
                .vertices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|triangle| triangle[0][0])
                .collect::<Vec<_>>()
        };
        assert_eq!(
            submitted_x(&draws),
            poses[7..12]
                .iter()
                .map(|pose| pose.position[0])
                .collect::<Vec<_>>()
        );

        // LEAVE and seller exclusion kept their characters above. Only the
        // live active byte changes visibility, even after room preparation.
        players[0].bytes[0x10] = 0;
        players[5].bytes[0x10] = 1;
        assert!(update_seated(&mut poses, &snapshot(&players)).unwrap());
        assert_eq!(
            submitted_x(&assets.draws(&poses).unwrap()),
            poses[8..13]
                .iter()
                .map(|pose| pose.position[0])
                .collect::<Vec<_>>()
        );
        assert!(!update_seated(&mut poses, &snapshot(&players)).unwrap());
    }

    #[test]
    #[ignore = "requires original auction models and v1.4 animation tables"]
    fn original_auction_win_waits_for_actor_completion() {
        use openmt2001::ai_messages::offers::auction::{self, Command};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(&image, &index, &archive).unwrap();
        let mut actors = Actors::from_original(&image, &assets, &[0]).unwrap();
        assert_eq!(
            (actors.rows[0].ranges[0].start, actors.rows[0].ranges[0].end),
            (1, 20)
        );
        assert_eq!(
            (actors.rows[0].ranges[2].start, actors.rows[0].ranges[2].end),
            (71, 170)
        );
        for _ in 0..5 {
            assert!(actors.advance().is_empty());
        }
        let mut state = [0u8; 128];
        state[0x60..0x64].copy_from_slice(&0u32.to_le_bytes());
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut host_auction = Some(openmt2001::auction_panel::Auction::default());
        let mut omitted = std::collections::BTreeSet::new();
        auction::apply(
            Command {
                action: 4,
                participant: 3,
                amount: 0,
            },
            &mut state,
            1,
            true,
            |call, _| {
                openmt2001::auction_panel::action(
                    call,
                    &mut host_auction,
                    &mut omitted,
                    0,
                    &Some(sender.clone()),
                    &std::cell::Cell::new(false),
                )
                .map(|_| ())
            },
        )
        .unwrap();
        assert!(!omitted.contains(&0x465980));
        let effects = receiver.try_iter().collect::<Vec<_>>();
        assert_eq!(
            effects,
            vec![crate::auction_bridge::ActorEvent::Effect {
                participant: 0,
                kind: 5
            }]
        );
        for effect in effects {
            if let crate::auction_bridge::ActorEvent::Effect { participant, kind } = effect {
                actors.effect(participant, kind).unwrap();
            }
        }
        assert_eq!(
            actors.poses[7].frame, 6,
            "kind5 cannot jump to the win pose"
        );
        for _ in 0..13 {
            assert!(actors.advance().is_empty());
        }
        assert_eq!(actors.poses[7].frame, 19);
        assert_eq!(
            actors.advance(),
            vec![ActorCue::Win { character: 0 }, ActorCue::Applause]
        );
        assert_eq!(actors.poses[7].frame, 71);
        for _ in 0..98 {
            assert!(actors.advance().is_empty());
        }
        assert_eq!(actors.poses[7].frame, 169);
        assert!(actors.advance().is_empty());
        assert_eq!(actors.poses[7].frame, 1);
        actors.effect(0, 2).unwrap();
        actors.set_bid_voice_suppressed(true);
        for _ in 0..18 {
            assert!(actors.advance().is_empty());
        }
        assert_eq!(
            actors.advance(),
            vec![ActorCue::Bid {
                participant: 0,
                character: 0,
                suppressed: true,
            }]
        );
        assert_eq!(actors.poses[7].frame, 21);
        let gate = std::cell::Cell::new(true);
        openmt2001::auction_panel::action(
            auction::Call::ShowPanel(0x565b9c),
            &mut host_auction,
            &mut omitted,
            0,
            &Some(sender),
            &gate,
        )
        .unwrap();
        assert!(
            !gate.get(),
            "original 4140b0 reopen must reset the bid-voice/AI gate"
        );
        assert_eq!(
            receiver.try_recv().unwrap(),
            crate::auction_bridge::ActorEvent::BidVoiceGate(false)
        );
    }

    #[test]
    #[ignore = "requires original v1.4 auction character assets"]
    fn original_auction_withdraw_notice_uses_third_voice_at_callback() {
        use openmt2001::ai_messages::offers::auction::{self, Command};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(&image, &index, &archive).unwrap();
        let mut actors = Actors::from_original(&image, &assets, &[0, 1]).unwrap();

        // 464769 selects the third character pointer, 4647a5 releases the
        // retained handle, then 4647bc tests the panel's +858 sound gate.
        // Match instruction forms and layout only; registers are free.
        let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
        // mov r32, [index * 4 + table]
        let select = image.at(0x46477d, 7).unwrap();
        assert_eq!(select[0], 0x8b);
        assert_eq!(select[1] & 0xc7, 0x04);
        assert_eq!(select[2] & 0xc7, 0x85);
        assert_eq!(word(&select[3..]), 0x53c2a0);
        // mov r8, [panel + 0x858]; test r8, r8; jnz +0x32
        let gate = image.at(0x4647bc, 10).unwrap();
        let flag = (gate[1] >> 3) & 7;
        assert_eq!(gate[0], 0x8a);
        assert_eq!(gate[1] & 0xc0, 0x80);
        assert_eq!(word(&gate[2..6]), 0x858);
        assert_eq!(gate[6], 0x84);
        assert_eq!(gate[7], 0xc0 | (flag << 3) | flag);
        assert_eq!(gate[8], 0x75);
        assert_eq!(gate[9], 0x32);
        // Four byte-immediate pushes set up the sound call.
        let arguments = image.at(0x4647c6, 8).unwrap();
        assert!(arguments.iter().step_by(2).all(|&opcode| opcode == 0x6a));
        let call = image.at(0x4647da, 5).unwrap();
        assert_eq!(call[0], 0xe8);
        assert_eq!(
            (0x4647dfu32).wrapping_add_signed(i32::from_le_bytes(call[1..5].try_into().unwrap())),
            0x4ad760
        );

        let mut state = [0u8; 128];
        state[8] = 1;
        state[20] = 1;
        state[0x50..0x54].copy_from_slice(&u32::MAX.to_le_bytes());
        state[0x60..0x64].copy_from_slice(&u32::MAX.to_le_bytes());
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut host_auction = Some(openmt2001::auction_panel::Auction::default());
        let mut omitted = std::collections::BTreeSet::new();
        auction::apply(
            Command {
                action: 2,
                participant: 0,
                amount: 0,
            },
            &mut state,
            2,
            true,
            |call, _| {
                openmt2001::auction_panel::action(
                    call,
                    &mut host_auction,
                    &mut omitted,
                    0,
                    &Some(sender.clone()),
                    &std::cell::Cell::new(false),
                )
                .map(|_| ())
            },
        )
        .unwrap();
        assert_eq!(
            receiver.try_iter().collect::<Vec<_>>(),
            vec![crate::auction_bridge::ActorEvent::WithdrawNotice(0)]
        );
        assert_eq!(
            actors.withdraw(0).unwrap(),
            ActorCue::Withdraw {
                participant: 0,
                character: 0,
                suppressed: false,
            }
        );
        actors.set_bid_voice_suppressed(true);
        assert_eq!(
            actors.withdraw(0).unwrap(),
            ActorCue::Withdraw {
                participant: 0,
                character: 0,
                suppressed: true,
            }
        );
        assert_eq!(
            actors.poses[7].frame, 1,
            "withdrawal has no actor-animation delay"
        );
        assert!(!omitted.contains(&0x464769));
    }
    #[test]
    #[ignore = "requires original result character meshes and texture pages"]
    fn original_result_actor_resources() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load_result(&image, &index, &archive).unwrap();
        for (winner, loser) in [(0, 1), (9, 8), (10, 10)] {
            let poses = assets.result_layout((winner, loser)).unwrap();
            assert_eq!(poses.len(), if loser == 10 { 1 } else { 2 });
            let draws = assets.draws(&poses).unwrap();
            assert!(draws.iter().any(|draw| !draw.vertices.is_empty()));
        }
    }
    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "requires original result meshes, camera track and GPU"]
    fn capture_original_result_actors_on_flyby() {
        let output =
            std::env::var("OPENMT2001_RESULT_ACTOR_CAPTURE").expect("capture output directory");
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let actors = Assets::load_result(&image, &index, &archive).unwrap();
        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let track = std::fs::read(installer.join("Standard/Cut_scenes/win_cam.tm")).unwrap();
        let flyby = openmt2001::flyby::Flyby::parse(&track).unwrap();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        std::fs::create_dir_all(&output).unwrap();
        for (winner, loser) in [(0, 1), (9, 8)] {
            let draws = actors
                .draws(&actors.result_layout((winner, loser)).unwrap())
                .unwrap();
            for fraction in [1, 2, 3] {
                let frame = (flyby.frame_count() * fraction / 4).clamp(1, flyby.frame_count() - 1);
                let sample = flyby.sample(frame).unwrap();
                let [near, far] = openmt2001::camera::city_clip(sample.eye[1]).unwrap();
                let projection = openmt2001::camera::projection(
                    sample.vertical_fov,
                    near,
                    far,
                    crate::frame_target::LOGICAL_SIZE[0] as i32,
                    crate::frame_target::LOGICAL_SIZE[1] as i32,
                    [0., 1., 0., 1.],
                )
                .unwrap();
                let view = openmt2001::camera::view_with_up(sample.eye, sample.target, sample.up);
                let matrix = (glam::Mat4::from_cols_array(&projection)
                    * glam::Mat4::from_cols_array(&view))
                .to_cols_array();
                let prepared = renderer
                    .prepare(
                        &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
                        matrix,
                        None,
                    )
                    .unwrap();
                let path = std::path::Path::new(&output)
                    .join(format!("result-actors-{winner}-{loser}-{fraction}.png"));
                crate::capture_test::capture_standalone(
                    &renderer,
                    &prepared,
                    &path.to_string_lossy(),
                );
            }
        }
    }
    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "requires original result meshes, SUNCOLS, flyby and GPU"]
    fn capture_original_result_actor_highlight() {
        let output =
            std::path::PathBuf::from(std::env::var("OPENMT2001_RESULT_ACTOR_CAPTURE").unwrap());
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let actors = Assets::load_result(&image, &index, &archive).unwrap();
        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let track = std::fs::read(installer.join("Standard/Cut_scenes/win_cam.tm")).unwrap();
        let flyby = openmt2001::flyby::Flyby::parse(&track).unwrap();
        // A fixed original daylight sample isolates the camera highlight;
        // this test does not claim the result is always entered at hour 12.
        let suncols = std::fs::read(installer.join("Standard/SUNCOLS.tga")).unwrap();
        let light = openmt2001::lighting::SunColors::parse(&suncols)
            .unwrap()
            .sample(12, 0)
            .unwrap();
        let poses = actors.result_layout((0, 1)).unwrap();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        std::fs::create_dir_all(&output).unwrap();
        let frame = (flyby.frame_count() / 4).clamp(1, flyby.frame_count() - 1);
        let sample = flyby.sample(frame).unwrap();
        let baseline = actors.draws(&poses).unwrap();
        let lit = actors.draws_result(&poses, &light, sample.eye).unwrap();
        assert!(
            baseline
                .iter()
                .zip(&lit)
                .any(|(a, b)| a.specular != b.specular),
            "native result camera light made no actor vertex changes"
        );
        let [near, far] = openmt2001::camera::city_clip(sample.eye[1]).unwrap();
        let projection = openmt2001::camera::projection(
            sample.vertical_fov,
            near,
            far,
            crate::frame_target::LOGICAL_SIZE[0] as i32,
            crate::frame_target::LOGICAL_SIZE[1] as i32,
            [0., 1., 0., 1.],
        )
        .unwrap();
        let view = openmt2001::camera::view_with_up(sample.eye, sample.target, sample.up);
        let matrix = (glam::Mat4::from_cols_array(&projection)
            * glam::Mat4::from_cols_array(&view))
        .to_cols_array();
        for (name, draws) in [("before", baseline), ("camera-lit", lit)] {
            let prepared = renderer
                .prepare(
                    &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
                    matrix,
                    None,
                )
                .unwrap();
            let path = output.join(format!("result-actor-light-{name}.png"));
            crate::capture_test::capture_standalone(&renderer, &prepared, &path.to_string_lossy());
        }
    }
    #[test]
    #[ignore = "requires original auction scene observations"]
    fn original_auction_poses_and_camera() {
        let data = std::fs::read(openmt2001::fixtures::path("NATIVE_AUCTION_SCENE")).unwrap();
        struct Reader<'a>(&'a [u8]);
        impl Reader<'_> {
            fn word(&mut self) -> u32 {
                let (a, b) = self.0.split_at(4);
                self.0 = b;
                u32::from_le_bytes(a.try_into().unwrap())
            }
            fn rows(&mut self) -> Vec<(u32, [u32; 4], u16)> {
                (0..self.word())
                    .map(|_| {
                        let model = self.word();
                        let pose = std::array::from_fn(|_| self.word());
                        let (a, b) = self.0.split_at(2);
                        self.0 = b;
                        (model, pose, u16::from_le_bytes(a.try_into().unwrap()))
                    })
                    .collect()
            }
        }
        assert_eq!(&data[..8], b"MTAUSC01");
        let mut r = Reader(&data[8..]);
        let count = r.word();
        let static_rows = r.rows();
        let compare = |actual: &Pose, expected: &(u32, [u32; 4], u16)| {
            let model = if actual.model < 4 {
                0x6883c0 + actual.model as u32 * 16
            } else {
                0x685bf8 + (actual.model as u32 - 4) * 16
            };
            assert_eq!(model, expected.0);
            assert_eq!(
                [
                    actual.position[0].to_bits(),
                    actual.position[1].to_bits(),
                    actual.position[2].to_bits(),
                    actual.yaw.to_bits()
                ],
                expected.1
            );
            assert_eq!(actual.flags, expected.2);
        };
        for _ in 0..count {
            let characters = (0..r.word()).map(|_| r.word()).collect::<Vec<_>>();
            let dynamic = r.rows();
            let layout = initial_layout(&characters).unwrap();
            assert_eq!(layout.len(), static_rows.len() + dynamic.len());
            for (a, b) in layout.iter().zip(static_rows.iter().chain(&dynamic)) {
                compare(a, b);
            }
            let actors = Actors {
                poses: layout,
                rows: Vec::new(),
                bid_voice_suppressed: false,
            };
            for (actor, row) in dynamic.iter().enumerate() {
                for component in 0..3 {
                    assert_eq!(
                        actors
                            .script_actor_position(actor as i32, component)
                            .unwrap(),
                        f64::from(f32::from_bits(row.1[component]))
                    );
                }
            }
        }
        let camera = initial_camera();
        for value in camera.eye.into_iter().chain(camera.target) {
            assert_eq!(value.to_bits(), r.word());
        }
        assert!(r.0.is_empty());
        println!("Original60 auction layouts, static records and camera bitwise matched");
    }

    #[test]
    #[ignore = "requires original auction meshes and texture pages"]
    fn original_auction_scene_resources() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(&image, &index, &archive).unwrap();
        // Every character must resolve its native idle,bid,winning endpoint.
        for character in 0..10 {
            let mut layout = initial_layout(&[character]).unwrap();
            for address in [0x53c584, 0x53c5d4, 0x53c624] {
                let end = u16::from_le_bytes(
                    image
                        .at(address + character * 4, 2)
                        .unwrap()
                        .try_into()
                        .unwrap(),
                );
                layout[7].frame = usize::from(end) - 1;
                let draws = assets.draws(&layout).unwrap();
                assert!(
                    draws
                        .iter()
                        .all(|draw| draw.vertices.iter().flatten().all(|v| v.is_finite()))
                );
            }
        }
        #[cfg(feature = "capture")]
        if let Ok(path) = std::env::var("OPENMT2001_AUCTION_SCENE_CAPTURE") {
            let draws = assets
                .draws(&initial_layout(&[0, 2, 8, 9]).unwrap())
                .unwrap();
            let sample = initial_camera();
            let [near, far] = openmt2001::camera::city_clip(sample.eye[1]).unwrap();
            let projection = openmt2001::camera::projection(
                sample.vertical_fov,
                near,
                far,
                crate::frame_target::LOGICAL_SIZE[0] as i32,
                crate::frame_target::LOGICAL_SIZE[1] as i32,
                [0., 1., 0., 1.],
            )
            .unwrap();
            let view = openmt2001::camera::view_with_up(sample.eye, sample.target, sample.up);
            let matrix = (glam::Mat4::from_cols_array(&projection)
                * glam::Mat4::from_cols_array(&view))
            .to_cols_array();
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer =
                pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
            let prepared = renderer
                .prepare(
                    &draws.iter().map(OwnedDraw::borrowed).collect::<Vec<_>>(),
                    matrix,
                    None,
                )
                .unwrap();
            crate::capture_test::capture_standalone(&renderer, &prepared, &path);
        }
    }
}
