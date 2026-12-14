//! Original resident submission eligibility, retained animation frames and poses.
use openmt2001::{camera, game_data::presentation::PickingBoxFaces, picking::QueryProjection};

/// 004e0be4 -> 004e3380 shared object matrix. The mixed pitch/yaw/roll
/// branch preserves its asymmetric native arithmetic; the yaw-only path
/// retains the original resident float-store order.
pub(crate) fn object_matrix(auxiliary: &[u8; 284]) -> Result<[[f32; 3]; 4], String> {
    let f = |at: usize| f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap());
    if !(1..10).all(|i| f(i * 4).is_finite()) {
        return Err("non-finite resident pose".into());
    }
    if f(0x10) != 0. || f(0x18) != 0. {
        // 004e3380 first forms the native yaw/roll rows, then mixes its
        // second and third rows by pitch. Its yaw/roll row-2 Y term has the
        // same negative sign as row-2 X; keep that native asymmetry.
        let angle = |at| {
            let radians = (f64::from(f(at)) * f64::from(0.017453292_f32)) as f32;
            let (sine, cosine) = f64::from(radians).sin_cos();
            (f64::from(sine as f32), f64::from(cosine as f32))
        };
        let (sp, cp) = angle(0x10);
        let (sy, cy) = angle(0x14);
        let (sr, cr) = angle(0x18);
        let first = [cy * cr, -cy * sr, sy];
        let second = [sr, cr, 0.];
        let third = [-sy * cr, -sy * sr, cy];
        let mixed_second = std::array::from_fn::<_, 3, _>(|i| cp * second[i] - sp * third[i]);
        let mixed_third = std::array::from_fn::<_, 3, _>(|i| sp * second[i] + cp * third[i]);
        let scale = [f(0x1c), f(0x20), f(0x24)];
        return Ok([
            first.map(|v| (v * f64::from(scale[0])) as f32),
            mixed_second.map(|v| (v * f64::from(scale[1])) as f32),
            mixed_third.map(|v| (v * f64::from(scale[2])) as f32),
            [f(4), f(8), f(12)],
        ]);
    }
    let radians = f64::from((f64::from(f(0x14)) * f64::from(0.017453292_f32)) as f32);
    let (sine, cosine) = radians.sin_cos();
    let sine = f64::from(sine as f32);
    Ok([
        [
            (cosine * f64::from(f(0x1c))) as f32,
            0.,
            (sine * f64::from(f(0x1c))) as f32,
        ],
        [0., f(0x20), 0.],
        [
            (-sine * f64::from(f(0x24))) as f32,
            0.,
            (cosine * f64::from(f(0x24))) as f32,
        ],
        [f(4), f(8), f(12)],
    ])
}

pub(crate) fn transform(
    auxiliary: &[u8; 284],
) -> Result<openmt2001::people::PeopleTransform, String> {
    Ok(transform_from_matrix(object_matrix(auxiliary)?))
}

pub fn transform_from_matrix(mut matrix: [[f32; 3]; 4]) -> openmt2001::people::PeopleTransform {
    // Original 004f2350 tests the unflipped diagonal only.
    let translation_only = (0..3).all(|i| matrix[i][i].to_bits() == 1_f32.to_bits());
    matrix[2] = matrix[2].map(|v| -v);
    openmt2001::people::PeopleTransform {
        matrix,
        translation_only,
    }
}

pub(crate) fn object_view(view: [f32; 12], object: [[f32; 3]; 4]) -> [f32; 12] {
    let mut result = camera::translated_scene_view(view, object[3]);
    // Original 004e2fc0, including the first product pair's grouping.
    for row in 0..3 {
        for column in 0..3 {
            result[row * 3 + column] = ((f64::from(object[row][0]) * f64::from(view[column])
                + f64::from(object[row][1]) * f64::from(view[3 + column]))
                + f64::from(object[row][2]) * f64::from(view[6 + column]))
                as f32;
        }
    }
    result
}

/// 004e3770 sunlight in object coordinates, before the local-Z flip applied
/// by Palette::shade_static. Every component is stored before scaling by127.
pub fn sunlight(matrix: [[f32; 3]; 4], sun: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        (f64::from(sun[2]) * f64::from(matrix[i][2])
            + (f64::from(sun[1]) * f64::from(matrix[i][1])
                + f64::from(sun[0]) * f64::from(matrix[i][0]))) as f32
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub(crate) distances: DrawingDistances,
}

/// Shared visibility and LOD calculation; each submission layer supplies its
/// own distance setup before entering 004e0d00/004e0b50.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawingDistances {
    pub lod_distance: f32,
    pub far_distance: f32,
}
impl Policy {
    /// 004c1920 default, mapped by00452470 and resident policy004524d0.
    pub fn from_detail(detail: u32, draw_distance_scale: f32) -> Result<Self, String> {
        let factor = Self::distance_factor(detail)?;
        // Each policy argument is stored as f32 before004e0b20 FTOL.
        let threshold =
            |scale: f64, offset: f64| ((f64::from(factor) * scale + offset) as f32).trunc();
        Ok(Self {
            distances: DrawingDistances {
                lod_distance: threshold(100., 50.),
                far_distance: camera::scale_draw_distance(
                    threshold(300., 80.),
                    draw_distance_scale,
                ),
            },
        })
    }

    /// Shared 452470 percentage mapping, also read by the category-detail
    /// distance pass. Values above 50 use the original expanded second half.
    pub fn distance_factor(detail: u32) -> Result<f32, String> {
        if detail > 100 {
            return Err("unsupported resident detail percentage".into());
        }
        let initial = f64::from(detail) * f64::from(0.01_f32);
        let mut factor = initial as f32;
        if initial > 0.5 {
            factor = ((f64::from(factor) - 0.5) * 2. + 0.5) as f32;
        }
        Ok(factor)
    }
}

impl DrawingDistances {
    /// 004e0d00 enable gate and004e0b50 visibility/LOD. The caller supplies the
    /// normal model's original definition, flags and current CPU view.
    pub fn initial_pose(
        &self,
        auxiliary: &[u8; 284],
        definition: &[u8; 116],
        mesh_flags: u32,
        view: [f32; 12],
        projection: &QueryProjection,
    ) -> Result<Option<usize>, String> {
        if auxiliary[0xb8] & 1 == 0 {
            return Ok(None);
        }
        self.pose_with_matrix(
            auxiliary,
            definition,
            mesh_flags,
            view,
            projection,
            object_matrix(auxiliary)?,
        )
    }

    /// 4e0b50 also accepts a producer-supplied matrix when auxiliary flag
    /// bit3 is clear. Mesh flag 8 gates the separate descriptor position,
    /// before the supplied matrix is used for frustum and LOD selection.
    pub fn pose_with_matrix(
        &self,
        auxiliary: &[u8; 284],
        definition: &[u8; 116],
        mesh_flags: u32,
        view: [f32; 12],
        projection: &QueryProjection,
        matrix: [[f32; 3]; 4],
    ) -> Result<Option<usize>, String> {
        if auxiliary[0xb8] & 1 == 0 {
            return Ok(None);
        }
        if !matrix
            .iter()
            .flatten()
            .chain(view.iter())
            .all(|v| v.is_finite())
        {
            return Err("non-finite moving-object pose".into());
        }
        if mesh_flags & 8 != 0 {
            // 4e0b96 reads XYZ at +4, not the producer matrix translation.
            let [x, y, z] = std::array::from_fn(|axis| {
                let at = 4 + axis * 4;
                f64::from(f32::from_le_bytes(
                    auxiliary[at..at + 4].try_into().unwrap(),
                ))
            });
            if ![x, y, z].iter().all(|value| value.is_finite()) {
                return Err("non-finite moving-object position".into());
            }
            // Early depth gate has its own addition order, distinct from4e39c0.
            let depth = (((z * f64::from(view[8]) + y * f64::from(view[5]))
                + f64::from(view[2]) * x)
                + f64::from(view[11])) as f32;
            if depth.is_sign_negative() || !(depth - self.far_distance).is_sign_negative() {
                return Ok(None);
            }
        }
        self.visible_with_matrix(definition, view, projection, matrix)
    }

    /// 4e0b50 frustum and LOD test after the early depth gate, which that
    /// function applies only to models with mesh flag 8.
    pub fn visible_with_matrix(
        &self,
        definition: &[u8; 116],
        view: [f32; 12],
        projection: &QueryProjection,
        matrix: [[f32; 3]; 4],
    ) -> Result<Option<usize>, String> {
        if !matrix
            .iter()
            .flatten()
            .chain(view.iter())
            .all(|v| v.is_finite())
        {
            return Err("non-finite moving-object pose".into());
        }
        let object_view = object_view(view, matrix);
        let d = |at: usize| f32::from_le_bytes(definition[at..at + 4].try_into().unwrap());
        let bounds = std::array::from_fn(|i| {
            camera::transform_scene_point(object_view, [d(i * 12), d(i * 12 + 4), d(i * 12 + 8)])
        });
        let center = camera::transform_scene_point(object_view, [d(96), d(100), d(104)]);
        Ok(projection
            .visible(&bounds, center, d(112))
            .then_some(usize::from(center[2] > self.lod_distance)))
    }
}

/// The same camera and detail policy used for the resident render submission.
#[derive(Clone, Copy)]
pub struct MarkerView {
    pub camera: openmt2001::flyby::CameraSample,
    pub detail: u32,
    pub distance_scale: f32,
    pub world_size: [f32; 2],
}

/// Retained resident identity and selected original model/frame for submission.
#[derive(Debug)]
pub struct DrawRequest {
    pub auxiliary_slot: usize,
    pub model_row: usize,
    pub lod: bool,
    pub frame: i16,
    pub transform: openmt2001::people::PeopleTransform,
}

/// Resolve the live auxiliary pool against its retained model registry. This
/// prepares requests only; textured GPU submission remains a separate stage.
pub fn initial_requests(
    session: &openmt2001::session::Session<'_>,
    camera: openmt2001::flyby::CameraSample,
    detail: u32,
    size: [u32; 2],
) -> Result<Vec<DrawRequest>, String> {
    let policy = Policy::from_detail(detail, 1.)?.distances;
    let view = camera::scene_view_with_up(camera.eye, camera.target, camera.up);
    let [near, _] = camera::city_clip(camera.eye[1])?;
    if near >= policy.far_distance {
        return Ok(Vec::new());
    }
    let projection = QueryProjection::new(
        size[0] as f32,
        size[1] as f32,
        camera.vertical_fov,
        near,
        policy.far_distance,
    )?;
    let pool = &session.world.creation.auxiliary;
    let mut requests = Vec::new();
    for (slot, auxiliary) in pool.slots()[..pool.used()].iter().enumerate() {
        if auxiliary[0xb8] & 1 == 0 {
            continue;
        }
        let handle = u32::from_le_bytes(auxiliary[..4].try_into().unwrap());
        let row = session
            .resident_models
            .iter()
            .position(|model| model.reference == handle)
            .ok_or("resident auxiliary model is outside retained registry")?;
        let Some(lod) = policy.initial_pose(
            auxiliary,
            &session.resident_models[row].definition,
            8,
            view,
            &projection,
        )?
        else {
            continue;
        };
        let frame = i16::from_le_bytes(auxiliary[0x2c..0x2e].try_into().unwrap());
        let source = session
            .people
            .geometry_source(row, lod != 0)
            .ok_or("missing selected resident geometry")?;
        if usize::try_from(frame).map_or(true, |frame| frame >= source.frames) {
            return Err("resident frame leaves retained model".into());
        }
        requests.push(DrawRequest {
            auxiliary_slot: slot,
            model_row: row,
            lod: lod != 0,
            frame,
            transform: transform(auxiliary)?,
        });
    }
    Ok(requests)
}

/// Original 00460390 eligibility and 004603e0 appearance selection. The
/// palette callback reads the same character colours used by shopping markers.
fn shopping_bag(
    resident: &openmt2001::resident::Resident,
    buildings: &[[u8; 0x394]],
    businesses: &[[u8; 0x220]],
    players: &openmt2001::player_manager::Manager,
    palette: impl FnOnce(u32) -> Result<u32, String>,
) -> Result<Option<(usize, u32)>, String> {
    let node = resident.as_bytes();
    if node[0x54] == 0xff {
        return Ok(None);
    }
    let building = i16::from_le_bytes(node[0x56..0x58].try_into().unwrap());
    Ok(
        crate::people_markers::shopping_color(building, buildings, businesses, players, palette)?
            .map(|color| (usize::from(resident.model_variant() >> 2), color)),
    )
}

/// Retained local triangle batch for one original model material.
struct Part {
    page: usize,
    vertices: Vec<[f32; 8]>,
    normals: Vec<[f32; 3]>,
}
struct Resident {
    auxiliary: [u8; 284],
    definition: [u8; 116],
    name: [u32; 2],
    row: usize,
    bag: Option<(usize, u32)>,
}
struct Model {
    parts: Vec<(openmt2001::people::PreparedPart, usize)>,
    uvs: Vec<[f32; 2]>,
}
type FramePartsCache = std::collections::HashMap<(usize, bool, i16), std::sync::Arc<[Part]>>;

/// Original immutable texture pages, material assignments and family normals.
/// Their lifetime is one retained session; actor poses are never cached here,
/// while static decoded `(row, lod, frame)` mesh triangles are cached on demand
/// so 25 Hz resident queries avoid rebuilding and reallocating every frame mesh.
pub struct Resources {
    surfaces: Vec<openmt2001::render_scene::OwnedDraw>,
    models: Vec<Model>,
    owner_colors: Option<[u32; 10]>,
    box_faces: PickingBoxFaces,
    frame_parts: std::sync::Mutex<FramePartsCache>,
}
impl Resources {
    pub fn new(
        session: &openmt2001::session::Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        use openmt2001::{render::SurfaceMode, render_scene::OwnedDraw, scene_assets};
        let textures = scene_assets::people_textures(image, index, archive, 1280)?;
        let (pages, regions) = scene_assets::scenery_pages(&textures)?;
        let mut surfaces: Vec<OwnedDraw> = pages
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
        // Keep bags after all body pages in the GPU submission order. Their
        // explicit descriptor colour bypasses the body's sunlight palette.
        let body_pages = surfaces.len();
        surfaces.extend(surfaces.clone().into_iter().map(|mut surface| {
            surface.mode = SurfaceMode::StaticOpaque;
            surface
        }));
        let mut models = Vec::with_capacity(72);
        for row in 0..40 {
            for lod in [false, true] {
                if row >= 32 && lod {
                    continue;
                }
                let source = if row < 32 {
                    session.people.source(row, lod)
                } else {
                    session.people.bag_source(row - 32)
                };
                let Some(source) = source else {
                    models.push(Model {
                        parts: Vec::new(),
                        uvs: Vec::new(),
                    });
                    continue;
                };
                let material_regions = source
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
                            .ok_or_else(|| format!("unresolved people texture {key}"))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let uvs = scene_assets::scenery_mesh_uvs(
                    source,
                    &material_regions.iter().map(|r| r.uv).collect::<Vec<_>>(),
                )?;
                let prepared = if row < 32 {
                    session.people.prepare(row, lod)?
                } else {
                    openmt2001::people::prepare_mesh(source, source)?
                };
                let parts = prepared
                    .parts
                    .into_iter()
                    .map(|part| {
                        let material = usize::from(u16::from_le_bytes(
                            part.material_header[4..6].try_into().unwrap(),
                        ));
                        let page = material_regions
                            .get(material)
                            .ok_or("people part material leaves registry")?
                            .page;
                        Ok((part, page + if row < 32 { 0 } else { body_pages }))
                    })
                    .collect::<Result<_, String>>()?;
                models.push(Model { parts, uvs });
            }
        }
        let owner_colors = image
            .game_data()?
            .get(openmt2001::game_data::presentation::OWNER_COLORS)
            .ok()
            .map(|colors| colors.primary);
        let box_faces = *image
            .game_data()?
            .get(openmt2001::game_data::presentation::PICKING_BOX_FACES)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            surfaces,
            models,
            owner_colors,
            box_faces,
            frame_parts: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
    }
}
/// Host-owned immutable initialized records/materials; Lua and simulation stay
/// on their worker. Camera movement only changes the submitted GPU batches.
pub struct Layer {
    residents: Vec<Resident>,
    models: std::collections::BTreeMap<(usize, bool, i16), std::sync::Arc<[Part]>>,
    suncolors: openmt2001::lighting::SunColors,
    initial_time: (u32, u32),
    surfaces: Vec<openmt2001::render_scene::OwnedDraw>,
    range: std::ops::Range<usize>,
    box_faces: PickingBoxFaces,
    /// Logic tick (`world.clock.timing[0]`) this snapshot was taken at.
    tick: u32,
    /// Previous snapshot's poses, kept only while Smooth Animations is on.
    motion: Option<Motion>,
}

/// Position and rotation (degrees) of one resident at a snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    position: [f32; 3],
    rotation: [f32; 3],
}
impl Pose {
    fn of(auxiliary: &[u8; 284]) -> Self {
        let f = |at: usize| f32::from_le_bytes(auxiliary[at..at + 4].try_into().unwrap());
        Self {
            position: std::array::from_fn(|axis| f(4 + axis * 4)),
            rotation: std::array::from_fn(|axis| f(0x10 + axis * 4)),
        }
    }
}
/// Visual-only blend between the previous and current snapshot (see
/// `smooth_motion`). The simulation snapshot itself is never modified.
struct Motion {
    /// Previous pose per resident, aligned with `Layer::residents`; `None`
    /// snaps (new, hidden, teleported or re-modelled residents).
    prior: Vec<Option<Pose>>,
    /// Fraction from the previous to the current snapshot, `0..=1`.
    blend: f32,
}
impl crate::smooth_motion::Blended for Layer {
    fn tick(&self) -> u32 {
        Layer::tick(self)
    }
    fn retain_motion(&mut self, previous: &Self) {
        Layer::retain_motion(self, previous);
    }
    fn set_blend(&mut self, alpha: f32) -> bool {
        Layer::set_blend(self, alpha)
    }
    fn clear_motion(&mut self) -> bool {
        Layer::clear_motion(self)
    }
}

impl Layer {
    /// Keep the existing material slots while replacing all actor poses/frames.
    pub fn replace_attachment(&mut self, previous: &Self) -> Result<(), String> {
        if self.surfaces.len() != previous.range.len() {
            return Err("resident material registry changed within a session".into());
        }
        self.range = previous.range.clone();
        self.surfaces.clear();
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn descriptor_input_fixture(id: u32, kind: u16) -> Self {
        let mut auxiliary = [0; 284];
        for at in [0x1c, 0x20, 0x24] {
            auxiliary[at..at + 4].copy_from_slice(&1f32.to_le_bytes());
        }
        auxiliary[0x30..0x32].copy_from_slice(&kind.to_le_bytes());
        auxiliary[0x38..0x3c].copy_from_slice(&id.to_le_bytes());
        auxiliary[0xb8] = 1;
        let vertices: Vec<_> = [[-1f32, 0., -1.], [1., 4., 1.]]
            .into_iter()
            .flatten()
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&384u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177u16.to_le_bytes());
        tga[16..18].copy_from_slice(&[32, 8]);
        let markers = 18 + (177 - 97) * 384 * 4;
        tga[markers] = 64;
        tga[markers + 4] = 192;
        Self {
            residents: vec![Resident {
                auxiliary,
                definition: openmt2001::mesh::model_definition(&vertices).unwrap(),
                name: [1, 2],
                row: 0,
                bag: None,
            }],
            models: Default::default(),
            suncolors: openmt2001::lighting::SunColors::parse(&tga).unwrap(),
            initial_time: (0, 0),
            surfaces: vec![],
            range: 0..0,
            box_faces: PickingBoxFaces::authored(),
            tick: 0,
            motion: None,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn differs_from(&self, previous: &Self) -> bool {
        self.residents.len() != previous.residents.len()
            || self
                .residents
                .iter()
                .zip(&previous.residents)
                .any(|(a, b)| a.auxiliary != b.auxiliary)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn first_position(&self) -> [f32; 3] {
        let auxiliary = &self.residents[0].auxiliary;
        std::array::from_fn(|i| {
            f32::from_le_bytes(auxiliary[4 + i * 4..8 + i * 4].try_into().unwrap())
        })
    }

    pub fn new(
        session: &openmt2001::session::Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        suncols: &[u8],
    ) -> Result<Self, String> {
        let resources = Resources::new(session, image, index, archive)?;
        Self::from_resources(session, suncols, &resources)
    }

    pub fn from_resources(
        session: &openmt2001::session::Session<'_>,
        suncols: &[u8],
        resources: &Resources,
    ) -> Result<Self, String> {
        let suncolors = openmt2001::lighting::SunColors::parse(suncols)?;
        // Initial-draw snapshots keep their existing explicit phase-zero-counter
        // contract. Retained scene reframes sample the actual scene time below.
        let initial_time = (session.world.clock.hour(), 0);
        suncolors.sample(initial_time.0, initial_time.1)?;
        let surfaces = resources.surfaces.clone();
        let pool = &session.world.creation.auxiliary;
        let residents: Vec<Resident> = pool.slots()[..pool.used()]
            .iter()
            .map(|auxiliary| {
                if auxiliary[0x3c..0x40] != [255; 4] {
                    return Err("resident layer requires normal lighting color".into());
                }
                let handle = u32::from_le_bytes(auxiliary[..4].try_into().unwrap());
                let row = session
                    .resident_models
                    .iter()
                    .position(|model| model.reference == handle)
                    .ok_or("resident model outside retained registry")?;
                Ok(Resident {
                    auxiliary: *auxiliary,
                    definition: session.resident_models[row].definition,
                    name: {
                        let index =
                            u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
                        let node = session
                            .world
                            .ledgers
                            .residents
                            .nodes
                            .get(index)
                            .ok_or("resident descriptor outside live pool")?
                            .as_bytes();
                        [4, 8].map(|at| u32::from_le_bytes(node[at..at + 4].try_into().unwrap()))
                    },
                    row,
                    bag: if auxiliary[0xb8] & 1 == 0 || resources.owner_colors.is_none() {
                        None
                    } else {
                        // The secondary pass uses +38, not the pool ordinal.
                        let index =
                            u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()) as usize;
                        let resident = session
                            .world
                            .ledgers
                            .residents
                            .nodes
                            .get(index)
                            .ok_or("shopping bag resident outside pool")?;
                        shopping_bag(
                            resident,
                            &session.world.buildings,
                            &session.world.ledgers.businesses,
                            &session.roster.manager,
                            |character| {
                                resources
                                    .owner_colors
                                    .as_ref()
                                    .and_then(|p| p.get(character as usize))
                                    .copied()
                                    .ok_or_else(|| {
                                        "shopping bag character colour unavailable".into()
                                    })
                            },
                        )?
                    },
                })
            })
            .collect::<Result<_, String>>()?;
        let mut models = std::collections::BTreeMap::new();
        let mut frame_cache = resources
            .frame_parts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let empty_parts: std::sync::Arc<[Part]> = std::sync::Arc::from(Vec::new());
        for row in 0..40 {
            let frames: std::collections::BTreeSet<i16> = residents
                .iter()
                .filter(|resident| {
                    if row < 32 {
                        resident.row == row
                    } else {
                        resident.bag.is_some_and(|(family, _)| family + 32 == row)
                    }
                })
                .map(|resident| {
                    i16::from_le_bytes(resident.auxiliary[0x2c..0x2e].try_into().unwrap())
                })
                .collect();
            if frames.is_empty() {
                continue;
            }
            for lod in [false, true] {
                if row >= 32 && lod {
                    continue;
                }
                let model = &resources.models[if row < 32 {
                    row * 2 + usize::from(lod)
                } else {
                    64 + row - 32
                }];
                if model.parts.is_empty() {
                    for &frame in &frames {
                        models.insert((row, lod, frame), std::sync::Arc::clone(&empty_parts));
                    }
                    continue;
                }
                let mut source = None;
                for &frame in &frames {
                    let key = (row, lod, frame);
                    if let Some(cached) = frame_cache.get(&key) {
                        models.insert(key, std::sync::Arc::clone(cached));
                        continue;
                    }
                    let source = match source {
                        Some(s) => s,
                        None => {
                            let s = if row < 32 {
                                session.people.geometry_source(row, lod)
                            } else {
                                session.people.bag_source(row - 32)
                            }
                            .ok_or("missing people geometry")?;
                            source = Some(s);
                            s
                        }
                    };
                    let positions = source.positions(
                        usize::try_from(frame).map_err(|_| "negative resident animation frame")?,
                    ).map_err(|error| {
                        let matching = residents.iter().enumerate().filter(|(_, resident)|
                            resident.row == row && i16::from_le_bytes(
                                resident.auxiliary[0x2c..0x2e].try_into().unwrap()) == frame);
                        let count = matching.clone().count();
                        let slots = matching.take(8).map(|(slot, resident)| {
                            let bytes = &resident.auxiliary;
                            (slot, u32::from_le_bytes(bytes[..4].try_into().unwrap()),
                             u16::from_le_bytes(bytes[0x2e..0x30].try_into().unwrap()),
                             u32::from_le_bytes(bytes[0xb8..0xbc].try_into().unwrap()))
                        }).collect::<Vec<_>>();
                        format!("resident model row {row}, lod {lod}, variant {:?}, geometry {:?}, ticks {:?}, matching slots {count}, first8(slot,model,controller,flags) {slots:?}: {error}",
                            session.people.path(row, lod), session.people.path(row & !3, lod),
                            session.world.clock.timing)
                    })?;
                    let mut parts = Vec::with_capacity(model.parts.len());
                    for (part, page) in &model.parts {
                        let vertex_count = part.triangles.len() * 3;
                        let mut output = Part {
                            page: *page,
                            vertices: Vec::with_capacity(vertex_count),
                            normals: Vec::with_capacity(vertex_count),
                        };
                        for triangle in &part.triangles {
                            for &vertex in triangle {
                                let vertex = vertex as usize;
                                let p = positions[part.source_vertices[vertex]];
                                let uv = model.uvs[part.source_vertices[vertex]];
                                let rgb = [1.; 3];
                                output
                                    .vertices
                                    .push([p[0], p[1], p[2], rgb[0], rgb[1], rgb[2], uv[0], uv[1]]);
                                output.normals.push(part.normals[vertex]);
                            }
                        }
                        parts.push(output);
                    }
                    let parts: std::sync::Arc<[Part]> = std::sync::Arc::from(parts);
                    frame_cache.insert(key, std::sync::Arc::clone(&parts));
                    models.insert(key, parts);
                }
            }
        }
        drop(frame_cache);
        Ok(Self {
            residents,
            models,
            suncolors,
            initial_time,
            surfaces,
            range: 0..0,
            box_faces: resources.box_faces,
            tick: session.world.clock.timing[0],
            motion: None,
        })
    }

    /// Keep `previous`'s poses so frames between two 25 Hz snapshots can blend
    /// from them to this snapshot (Smooth Animations). Residents are matched by
    /// descriptor and model; a resident that is new, was or is hidden, changed
    /// model or moved further than it can walk in the elapsed ticks snaps
    /// instead of gliding. Replaces any earlier motion; `set_blend` activates it.
    pub fn retain_motion(&mut self, previous: &Self) {
        let span = self.tick.wrapping_sub(previous.tick) as i32;
        if span <= 0 || span as u32 > crate::smooth_motion::MAX_CONTINUOUS_SPAN {
            self.motion = None;
            return;
        }
        let identity = |auxiliary: &[u8; 284]| {
            (
                u16::from_le_bytes(auxiliary[0x30..0x32].try_into().unwrap()),
                u32::from_le_bytes(auxiliary[0x38..0x3c].try_into().unwrap()),
            )
        };
        let before: std::collections::HashMap<_, _> = previous
            .residents
            .iter()
            .map(|resident| (identity(&resident.auxiliary), resident))
            .collect();
        let prior: Vec<Option<Pose>> = self
            .residents
            .iter()
            .map(|resident| {
                let earlier = before.get(&identity(&resident.auxiliary))?;
                let (old, new) = (Pose::of(&earlier.auxiliary), Pose::of(&resident.auxiliary));
                let visible = earlier.auxiliary[0xb8] & 1 != 0 && resident.auxiliary[0xb8] & 1 != 0;
                (visible
                    && earlier.row == resident.row
                    && old
                        .position
                        .iter()
                        .chain(&old.rotation)
                        .all(|v| v.is_finite())
                    && crate::smooth_motion::is_continuous_step(
                        old.position,
                        new.position,
                        span as u32,
                        crate::smooth_motion::RESIDENT_STEP_PER_TICK,
                    ))
                .then_some(old)
            })
            .collect();
        // With nothing to blend, keep no motion so no frame is rebuilt for it.
        self.motion = prior
            .iter()
            .any(Option::is_some)
            .then_some(Motion { prior, blend: 1. });
    }

    /// Logic tick this snapshot was taken at.
    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// Drop retained motion (Smooth Animations turned off). Returns whether the
    /// draws showed a blend that must now be rebuilt as the exact snapshot.
    pub fn clear_motion(&mut self) -> bool {
        self.motion.take().is_some_and(|motion| motion.blend < 1.)
    }

    /// Fraction of the way from the retained previous poses to this snapshot.
    /// Returns whether a blend is active and its value changed, i.e. whether the
    /// resident draws must be rebuilt. `1.0` is the exact snapshot.
    pub fn set_blend(&mut self, alpha: f32) -> bool {
        let Some(motion) = &mut self.motion else {
            return false;
        };
        let alpha = alpha.clamp(0., 1.);
        let changed = motion.blend.to_bits() != alpha.to_bits();
        motion.blend = alpha;
        changed
    }

    /// The pose to draw, pick and mark resident `index` with: the snapshot
    /// itself, or its blend with the previous snapshot while one is active.
    fn pose(&self, index: usize) -> std::borrow::Cow<'_, [u8; 284]> {
        let resident = &self.residents[index];
        let Some(Motion { prior, blend }) = &self.motion else {
            return std::borrow::Cow::Borrowed(&resident.auxiliary);
        };
        let Some(Some(old)) = prior.get(index) else {
            return std::borrow::Cow::Borrowed(&resident.auxiliary);
        };
        if *blend >= 1. {
            return std::borrow::Cow::Borrowed(&resident.auxiliary);
        }
        let new = Pose::of(&resident.auxiliary);
        let mut auxiliary = resident.auxiliary;
        for axis in 0..3 {
            let position =
                crate::smooth_motion::lerp(old.position[axis], new.position[axis], *blend);
            auxiliary[4 + axis * 4..8 + axis * 4].copy_from_slice(&position.to_le_bytes());
            let rotation =
                crate::smooth_motion::lerp_angle(old.rotation[axis], new.rotation[axis], *blend);
            auxiliary[0x10 + axis * 4..0x14 + axis * 4].copy_from_slice(&rotation.to_le_bytes());
        }
        std::borrow::Cow::Owned(auxiliary)
    }

    fn fill(
        &self,
        draws: &mut [openmt2001::render_scene::OwnedDraw],
        requests: &[DrawRequest],
        time: (u32, u32),
    ) -> Result<Vec<openmt2001::render_scene::DescriptorSpan>, String> {
        let mut spans = Vec::new();
        let light = self.suncolors.sample(time.0, time.1)?;
        let palette = openmt2001::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        let color = |value: u32| [16, 8, 0].map(|shift| ((value >> shift) & 255) as f32 / 255.);
        for draw in draws.iter_mut() {
            draw.vertices.clear();
            draw.specular.as_mut().unwrap().clear();
        }
        for request in requests {
            let resident = self
                .residents
                .get(request.auxiliary_slot)
                .ok_or("resident request leaves snapshot")?;
            let light = sunlight(
                object_matrix(&self.pose(request.auxiliary_slot))?,
                light.direction,
            );
            for part in self
                .models
                .get(&(request.model_row, request.lod, request.frame))
                .ok_or("resident frame absent from snapshot geometry")?
                .iter()
            {
                let draw = &mut draws[part.page];
                let start = draw.vertices.len();
                for (vertex, &normal) in part.vertices.iter().zip(&part.normals) {
                    let mut vertex = *vertex;
                    let position = request
                        .transform
                        .position([vertex[0], vertex[1], vertex[2]]);
                    vertex[..3].copy_from_slice(&position);
                    let shades = palette.shade_static(normal, light)?;
                    vertex[3..6].copy_from_slice(&color(shades[0]));
                    draw.vertices.push(vertex);
                    draw.specular.as_mut().unwrap().push(color(shades[1]));
                }
                spans.push(openmt2001::render_scene::DescriptorSpan {
                    descriptor: openmt2001::render_scene::DescriptorId {
                        kind: u16::from_le_bytes(
                            resident.auxiliary[0x30..0x32].try_into().unwrap(),
                        ),
                        id: u32::from_le_bytes(resident.auxiliary[0x38..0x3c].try_into().unwrap())
                            as usize,
                    },
                    draw: part.page,
                    vertices: start..draw.vertices.len(),
                    base_colour: u32::from_le_bytes(
                        resident.auxiliary[0x40..0x44].try_into().unwrap(),
                    ),
                });
            }
        }
        // Original 004b5a60 second pass reuses only bodies accepted by the
        // visibility pass, with their pose and exact animation frame (no LOD).
        for request in requests {
            let resident = &self.residents[request.auxiliary_slot];
            let Some((family, tint)) = resident.bag else {
                continue;
            };
            for part in self
                .models
                .get(&(32 + family, false, request.frame))
                .ok_or("shopping bag frame absent from snapshot geometry")?
                .iter()
            {
                let draw = &mut draws[part.page];
                for vertex in &part.vertices {
                    let mut vertex = *vertex;
                    let position = request
                        .transform
                        .position([vertex[0], vertex[1], vertex[2]]);
                    vertex[..3].copy_from_slice(&position);
                    vertex[3..6].copy_from_slice(&color(tint));
                    draw.vertices.push(vertex);
                    draw.specular.as_mut().unwrap().push([0.; 3]);
                }
            }
        }
        Ok(spans)
    }

    /// Reserve maximum geometry before the first GPU upload. Reframe must run
    /// immediately after upload and before drawing; placeholder triangles never
    /// represent the scene's visible resident set.
    pub fn attach(&mut self, scene: &mut openmt2001::render_scene::Scene) {
        let mut capacity = vec![0; self.surfaces.len()];
        for resident in &self.residents {
            let frame = i16::from_le_bytes(resident.auxiliary[0x2c..0x2e].try_into().unwrap());
            if let Some((family, _)) = resident.bag {
                for part in self.models[&(32 + family, false, frame)].iter() {
                    capacity[part.page] += part.vertices.len();
                }
            }
            for lod in [false, true] {
                for part in self.models[&(resident.row, lod, frame)].iter() {
                    capacity[part.page] += part.vertices.len();
                }
            }
        }
        for (draw, count) in self.surfaces.iter_mut().zip(capacity) {
            draw.vertices.resize(count, [0.; 8]);
            draw.specular.as_mut().unwrap().resize(count, [0.; 3]);
        }
        self.range = scene.draws.len()..scene.draws.len() + self.surfaces.len();
        scene.draws.append(&mut self.surfaces);
    }

    /// 500220 walks the person pool alone (4c2ba0, left Shift), retaining
    /// descriptor +38 as the live resident identity. Visibility/LOD uses the
    /// renderer's 4e0b50 policy; picking uses its normal-model transformed box
    /// (5000f0), including when the submitted mesh is the distant LOD.
    pub fn pick(
        &self,
        sample: openmt2001::flyby::CameraSample,
        detail: u32,
        scale: f32,
        world_size: [f32; 2],
        point: [i32; 2],
        left_shift: bool,
    ) -> Result<Option<crate::tooltip::world::Target>, String> {
        if !left_shift {
            return Ok(None);
        }
        let policy = Policy::from_detail(detail, scale)?.distances;
        let [near, _] = camera::city_clip(sample.eye[1])?;
        if near >= policy.far_distance {
            return Ok(None);
        }
        let projection = QueryProjection::new(
            world_size[0],
            world_size[1],
            sample.vertical_fov,
            near,
            policy.far_distance,
        )?;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let mut nearest = f32::from_bits(0x497423f0);
        let mut hit = None;
        for (index, resident) in self.residents.iter().enumerate() {
            let pose = self.pose(index);
            if policy
                .initial_pose(&pose, &resident.definition, 8, view, &projection)?
                .is_none()
            {
                continue;
            }
            let object_view = object_view(view, object_matrix(&pose)?);
            let d = |at| f32::from_le_bytes(resident.definition[at..at + 4].try_into().unwrap());
            let bounds = std::array::from_fn(|i| {
                camera::transform_scene_point(
                    object_view,
                    [d(i * 12), d(i * 12 + 4), d(i * 12 + 8)],
                )
            });
            let center = camera::transform_scene_point(object_view, [d(96), d(100), d(104)]);
            if projection.query(
                &self.box_faces,
                &bounds,
                center,
                d(112),
                point,
                &mut nearest,
            )? {
                hit = Some(crate::tooltip::world::Target::Descriptor {
                    kind: u16::from_le_bytes(resident.auxiliary[0x30..0x32].try_into().unwrap()),
                    id: u32::from_le_bytes(resident.auxiliary[0x38..0x3c].try_into().unwrap())
                        as usize,
                });
            }
        }
        Ok(hit)
    }

    /// 0x4b4f40 uses the visible resident's normal model bounds and current
    /// descriptor matrix. Marker orientation inherits rotation, but not scale.
    pub fn markers(
        &self,
        frame: MarkerView,
        descriptor: openmt2001::render_scene::DescriptorId,
        selected: bool,
        tick: impl Into<f64>,
    ) -> Result<Vec<openmt2001::picking::Marker>, String> {
        let Some((index, resident)) = self.residents.iter().enumerate().find(|(_, resident)| {
            u16::from_le_bytes(resident.auxiliary[0x30..0x32].try_into().unwrap())
                == descriptor.kind
                && u32::from_le_bytes(resident.auxiliary[0x38..0x3c].try_into().unwrap()) as usize
                    == descriptor.id
        }) else {
            return Ok(vec![]);
        };
        let pose = self.pose(index);
        let policy = Policy::from_detail(frame.detail, frame.distance_scale)?.distances;
        let [near, _] = camera::city_clip(frame.camera.eye[1])?;
        if near >= policy.far_distance {
            return Ok(vec![]);
        }
        let projection = QueryProjection::new(
            frame.world_size[0],
            frame.world_size[1],
            frame.camera.vertical_fov,
            near,
            policy.far_distance,
        )?;
        let view =
            camera::scene_view_with_up(frame.camera.eye, frame.camera.target, frame.camera.up);
        if policy
            .initial_pose(&pose, &resident.definition, 8, view, &projection)?
            .is_none()
        {
            return Ok(vec![]);
        }
        let f = |bytes: &[u8], at| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let bounds = std::array::from_fn(|i| {
            [
                f(&resident.definition, i * 12),
                f(&resident.definition, i * 12 + 4),
                f(&resident.definition, i * 12 + 8),
            ]
        });
        let matrix = object_matrix(&pose)?;
        let matrix = std::array::from_fn(|i| matrix[i / 3][i % 3]);
        let mut markers = openmt2001::picking::block_markers_at(
            &bounds,
            [0.; 3],
            if selected { 0xff00fe00 } else { 0x9f5f5ffe },
            selected,
            tick.into(),
        )?;
        for marker in &mut markers {
            marker.position = camera::transform_scene_point(matrix, marker.position);
            for (axis, angle) in marker.rotation.iter_mut().enumerate() {
                *angle += f(&pose[..], 0x10 + axis * 4);
            }
        }
        Ok(markers.into())
    }

    /// 43e0a0's kinds 1/2 use resident +4/+8 language rows (first/last name).
    pub fn caption(
        &self,
        id: usize,
        language: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(resident) = self.residents.iter().find(|resident| {
            u32::from_le_bytes(resident.auxiliary[0x38..0x3c].try_into().unwrap()) as usize == id
        }) else {
            return Ok(None);
        };
        let mut text = language.row(resident.name[0])?.to_vec();
        text.extend(
            openmt2001::prompt_format::map_text(b" ", language.row(0)?)
                .ok_or("resident name character map incomplete")?,
        );
        text.extend_from_slice(language.row(resident.name[1])?);
        Ok(Some(text))
    }

    pub fn reframe(
        &self,
        scene: &mut openmt2001::render_scene::Scene,
        sample: openmt2001::flyby::CameraSample,
        detail: u32,
    ) -> Result<std::ops::Range<usize>, String> {
        let policy = Policy::from_detail(detail, scene.draw_distance_scale())?.distances;
        let time = scene
            .daylight_time()
            .ok_or("resident layer needs original scene daylight")?;
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let [near, _] = camera::city_clip(sample.eye[1])?;
        if near >= policy.far_distance {
            self.fill(&mut scene.draws[self.range.clone()], &[], time)?;
            scene
                .descriptor_spans
                .retain(|s| !matches!(s.descriptor.kind, 1 | 2));
            return Ok(self.range.clone());
        }
        let projection = QueryProjection::new(
            scene.world_size[0],
            scene.world_size[1],
            sample.vertical_fov,
            near,
            policy.far_distance,
        )?;
        let mut requests = Vec::new();
        for (slot, resident) in self.residents.iter().enumerate() {
            let pose = self.pose(slot);
            let Some(lod) =
                policy.initial_pose(&pose, &resident.definition, 8, view, &projection)?
            else {
                continue;
            };
            requests.push(DrawRequest {
                auxiliary_slot: slot,
                model_row: resident.row,
                lod: lod != 0,
                frame: i16::from_le_bytes(resident.auxiliary[0x2c..0x2e].try_into().unwrap()),
                transform: transform(&pose)?,
            });
        }
        let draws = scene
            .draws
            .get_mut(self.range.clone())
            .ok_or("resident layer is not attached")?;
        let spans = self.fill(draws, &requests, time)?;
        scene
            .descriptor_spans
            .retain(|s| !matches!(s.descriptor.kind, 1 | 2));
        scene
            .descriptor_spans
            .extend(spans.into_iter().map(|mut s| {
                s.draw += self.range.start;
                s
            }));
        Ok(self.range.clone())
    }
}

/// Textured initial pose using retained original pages, geometry and lighting.
pub fn initial_draws(
    session: &openmt2001::session::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
    index: &openmt2001::archive::ArchiveIndex,
    archive: &[u8],
    suncols: &[u8],
    requests: &[DrawRequest],
) -> Result<Vec<openmt2001::render_scene::OwnedDraw>, String> {
    let mut layer = Layer::new(session, image, index, archive, suncols)?;
    let mut draws = std::mem::take(&mut layer.surfaces);
    layer.fill(&mut draws, requests, layer.initial_time)?;
    draws.retain(|draw| !draw.vertices.is_empty());
    Ok(draws)
}

#[cfg(any(test, feature = "test-support"))]
mod marker_test_fixture {
    use super::*;
    pub(super) fn pick_resident(id: u32, kind: u16, position: [f32; 3]) -> Resident {
        let mut auxiliary = [0; 284];
        for (i, value) in position.into_iter().enumerate() {
            auxiliary[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        for at in [0x1c, 0x20, 0x24] {
            auxiliary[at..at + 4].copy_from_slice(&1_f32.to_le_bytes());
        }
        auxiliary[0x30..0x32].copy_from_slice(&kind.to_le_bytes());
        auxiliary[0x38..0x3c].copy_from_slice(&id.to_le_bytes());
        auxiliary[0xb8] = 1;
        let vertices: Vec<_> = [[-1_f32, 0., -1.], [1., 4., 1.]]
            .into_iter()
            .flatten()
            .flat_map(f32::to_le_bytes)
            .collect();
        Resident {
            auxiliary,
            definition: openmt2001::mesh::model_definition(&vertices).unwrap(),
            name: [1, 2],
            row: 0,
            bag: None,
        }
    }

    pub(super) fn pick_layer(residents: Vec<Resident>) -> Layer {
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&384_u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177_u16.to_le_bytes());
        tga[16..18].copy_from_slice(&[32, 8]);
        let markers = 18 + (177 - 97) * 384 * 4;
        tga[markers] = 64;
        tga[markers + 4] = 192;
        Layer {
            residents,
            models: Default::default(),
            suncolors: openmt2001::lighting::SunColors::parse(&tga).unwrap(),
            initial_time: (0, 0),
            surfaces: vec![],
            range: 0..0,
            box_faces: PickingBoxFaces::authored(),
            tick: 0,
            motion: None,
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn marker_test_layer(position: [f32; 3]) -> Layer {
    marker_test_fixture::pick_layer(vec![
        marker_test_fixture::pick_resident(29, 1, position),
        marker_test_fixture::pick_resident(71, 2, [6., 0., 0.]),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::marker_test_fixture::{pick_layer, pick_resident};

    fn pick_camera() -> openmt2001::flyby::CameraSample {
        openmt2001::flyby::CameraSample {
            eye: [0., 2., -20.],
            target: [0., 2., 0.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        }
    }

    #[test]
    fn resident_marker_geometry_inherits_current_pose_and_visibility() {
        let mut resident = pick_resident(37, 2, [3., 0., 2.]);
        resident.auxiliary[0x14..0x18].copy_from_slice(&90_f32.to_le_bytes());
        resident.auxiliary[0x1c..0x20].copy_from_slice(&2_f32.to_le_bytes());
        let mut layer = pick_layer(vec![resident]);
        let frame = MarkerView {
            camera: pick_camera(),
            detail: 50,
            distance_scale: 1.,
            world_size: [1024., 768.],
        };
        let id = openmt2001::render_scene::DescriptorId { kind: 2, id: 37 };
        let markers = layer.markers(frame, id, true, 15).unwrap();
        assert_eq!(markers.len(), 8);
        // Authored box: yaw exchanges X/Z; actor X scale affects anchors,
        // while bracket size remains derived from the local model box.
        for marker in &markers {
            assert!((marker.position[0] - 3.).abs() <= 1.00001);
            assert!((marker.position[2] - 2.).abs() <= 2.00001);
            assert_eq!(marker.scale, [2. * 0.333_333_34; 3]);
        }
        assert!((markers[0].position[0] - 4.).abs() < 0.00001);
        assert!(markers[0].position[2].abs() < 0.00001);
        assert_eq!(markers[0].rotation, [0., 180., 0.]);
        assert!(
            layer
                .markers(
                    frame,
                    openmt2001::render_scene::DescriptorId { kind: 1, ..id },
                    true,
                    15
                )
                .unwrap()
                .is_empty()
        );
        layer.residents[0].auxiliary[0xb8] = 0;
        assert!(layer.markers(frame, id, true, 15).unwrap().is_empty());
    }

    fn walker(id: u32, position: [f32; 3], yaw: f32) -> Resident {
        let mut resident = pick_resident(id, 2, position);
        resident.auxiliary[0x14..0x18].copy_from_slice(&yaw.to_le_bytes());
        resident
    }

    /// Two snapshots of the same walker one logic tick apart.
    fn walking_pair(from: [f32; 3], to: [f32; 3]) -> (Layer, Layer) {
        let mut previous = pick_layer(vec![walker(7, from, 80.)]);
        previous.tick = 1000;
        let mut current = pick_layer(vec![walker(7, to, 100.)]);
        current.tick = 1001;
        current.retain_motion(&previous);
        (previous, current)
    }

    fn drawn_position(layer: &Layer, index: usize) -> [f32; 3] {
        Pose::of(&layer.pose(index)).position
    }

    #[test]
    fn smooth_walk_interpolates_position_and_heading_between_snapshots() {
        let (_, mut current) = walking_pair([0., 0., 0.], [1., 0., 2.]);
        assert!(current.set_blend(0.));
        assert_eq!(drawn_position(&current, 0), [0., 0., 0.]);
        assert!(current.set_blend(0.25));
        let drawn = current.pose(0);
        let pose = Pose::of(&drawn);
        assert_eq!(pose.position, [0.25, 0., 0.5]);
        assert!((pose.rotation[1] - 85.).abs() < 1e-4);
        assert!(current.set_blend(0.5));
        assert_eq!(drawn_position(&current, 0), [0.5, 0., 1.]);
        // Alpha 1 is the published snapshot, byte for byte.
        assert!(current.set_blend(1.));
        assert_eq!(*current.pose(0), current.residents[0].auxiliary);
        assert!(matches!(current.pose(0), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn smooth_turn_takes_the_short_way_round() {
        let mut previous = pick_layer(vec![walker(7, [0.; 3], 350.)]);
        previous.tick = 10;
        let mut current = pick_layer(vec![walker(7, [0.5, 0., 0.], 10.)]);
        current.tick = 11;
        current.retain_motion(&previous);
        current.set_blend(0.5);
        let yaw = Pose::of(&current.pose(0)).rotation[1];
        assert!((yaw - 360.).abs() < 1e-3, "yaw {yaw}");
    }

    #[test]
    fn smooth_blend_changes_only_when_alpha_moves_so_a_pause_rebuilds_nothing() {
        let (_, mut current) = walking_pair([0.; 3], [1., 0., 0.]);
        assert!(current.set_blend(0.4));
        assert!(!current.set_blend(0.4));
        assert!(!current.set_blend(0.4));
        assert!(current.set_blend(0.6));
        // Out-of-range alpha clamps to the endpoints.
        assert!(current.set_blend(7.));
        assert_eq!(*current.pose(0), current.residents[0].auxiliary);
        assert!(current.set_blend(-3.));
        assert_eq!(drawn_position(&current, 0), [0.; 3]);
    }

    /// The snapshot of tick `tick`: the walker has covered one unit per tick.
    fn walker_at_tick(tick: u32) -> Layer {
        let mut layer = pick_layer(vec![walker(7, [(tick - 1000) as f32, 0., 0.], 80.)]);
        layer.tick = tick;
        layer
    }

    #[test]
    fn retained_refresh_mid_interval_continues_the_drawn_pose_without_snapping() {
        use crate::smooth_motion::{Smooth, blend_frame, carry_motion};
        use std::time::{Duration, Instant};
        let base = Instant::now();
        let at = |millis| base + Duration::from_millis(millis);
        let mut clock = Smooth::default();
        clock.set_enabled(true);
        clock.observe(1000, base);
        let mut shown = walker_at_tick(1000);
        // Residents replies arrive on the 40 ms comb: ticks 1001, 1002, 1003.
        for tick in 1001..=1003 {
            let mut next = walker_at_tick(tick);
            carry_motion(
                &mut next,
                Some(&shown),
                &mut clock,
                at(40 * u64::from(tick - 1000)),
            );
            shown = next;
        }
        // 20 ms into tick 1003's interval the walker is half way from 2 to 3.
        blend_frame(Some(&mut shown), &mut clock, true, at(140));
        assert!((drawn_position(&shown, 0)[0] - 2.5).abs() < 1e-5);
        blend_frame(Some(&mut shown), &mut clock, true, at(159));
        let last_drawn = drawn_position(&shown, 0)[0];
        assert!((last_drawn - 2.975).abs() < 1e-4, "{last_drawn}");

        // A retained refresh lands at the next boundary with a freshly built
        // layer of tick 1004. Shown as the bare snapshot it would snap to 4.
        let mut refreshed = walker_at_tick(1004);
        assert_eq!(drawn_position(&refreshed, 0)[0], 4.);
        carry_motion(&mut refreshed, Some(&shown), &mut clock, at(160));
        // Instead it continues from where the previous interval ended...
        let first = drawn_position(&refreshed, 0)[0];
        assert!((first - 3.).abs() < 1e-5, "{first}");
        assert!((first - last_drawn).abs() < 0.05);
        // ...and glides on to the snapshot, never stepping back.
        let mut previous = first;
        for millis in [170, 180, 190, 199] {
            blend_frame(Some(&mut refreshed), &mut clock, true, at(millis));
            let drawn = drawn_position(&refreshed, 0)[0];
            assert!(drawn > previous, "{previous} -> {drawn}");
            previous = drawn;
        }
        blend_frame(Some(&mut refreshed), &mut clock, true, at(200));
        assert_eq!(drawn_position(&refreshed, 0)[0], 4.);

        // With the mode off nothing is carried: the refresh is the exact snapshot.
        let mut off = Smooth::default();
        let mut plain = walker_at_tick(1004);
        carry_motion(&mut plain, Some(&shown), &mut off, at(160));
        assert!(plain.motion.is_none());
        assert_eq!(*plain.pose(0), plain.residents[0].auxiliary);
    }

    #[test]
    fn smooth_teleports_hiding_new_and_remodelled_residents_snap() {
        // Further than a walker can move in one tick (a respawn or building exit).
        let (_, mut far) = walking_pair([0.; 3], [40., 0., 0.]);
        assert!(!far.set_blend(0.5));
        assert_eq!(drawn_position(&far, 0), [40., 0., 0.]);
        // The same displacement is allowed once enough ticks have elapsed.
        let mut previous = pick_layer(vec![walker(7, [0.; 3], 80.)]);
        previous.tick = 1000;
        let mut later = pick_layer(vec![walker(7, [10., 0., 0.], 80.)]);
        later.tick = 1004;
        later.retain_motion(&previous);
        later.set_blend(0.5);
        assert_eq!(drawn_position(&later, 0), [5., 0., 0.]);

        // Hidden before or after, brand new, or a different model: snap.
        for hide in [true, false] {
            let mut before = walker(7, [0.; 3], 80.);
            let mut after = walker(7, [1., 0., 0.], 80.);
            if hide {
                before.auxiliary[0xb8] = 0;
            } else {
                after.auxiliary[0xb8] = 0;
            }
            let mut previous = pick_layer(vec![before]);
            previous.tick = 1;
            let mut current = pick_layer(vec![after]);
            current.tick = 2;
            current.retain_motion(&previous);
            current.set_blend(0.5);
            assert_eq!(drawn_position(&current, 0), [1., 0., 0.]);
        }
        let mut previous = pick_layer(vec![walker(7, [0.; 3], 80.)]);
        previous.tick = 1;
        let mut current = pick_layer(vec![walker(8, [1., 0., 0.], 80.), {
            let mut other = walker(7, [1., 0., 0.], 80.);
            other.row = 3;
            other
        }]);
        current.tick = 2;
        current.retain_motion(&previous);
        current.set_blend(0.5);
        assert_eq!(drawn_position(&current, 0), [1., 0., 0.]);
        assert_eq!(drawn_position(&current, 1), [1., 0., 0.]);
    }

    #[test]
    fn smooth_matches_residents_by_identity_not_by_order() {
        let mut previous = pick_layer(vec![
            walker(1, [0., 0., 0.], 0.),
            walker(2, [10., 0., 0.], 0.),
        ]);
        previous.tick = 5;
        let mut current = pick_layer(vec![
            walker(2, [11., 0., 0.], 0.),
            walker(1, [1., 0., 0.], 0.),
        ]);
        current.tick = 6;
        current.retain_motion(&previous);
        current.set_blend(0.5);
        assert_eq!(drawn_position(&current, 0), [10.5, 0., 0.]);
        assert_eq!(drawn_position(&current, 1), [0.5, 0., 0.]);
    }

    #[test]
    fn smooth_needs_a_forward_plausible_tick_gap_and_is_otherwise_exact() {
        let make = |from_tick: u32, to_tick: u32| {
            let mut previous = pick_layer(vec![walker(7, [0.; 3], 80.)]);
            previous.tick = from_tick;
            let mut current = pick_layer(vec![walker(7, [1., 0., 0.], 80.)]);
            current.tick = to_tick;
            current.retain_motion(&previous);
            current
        };
        for (from, to) in [(10, 10), (10, 9), (10, 10 + 65)] {
            let mut current = make(from, to);
            assert!(current.motion.is_none(), "{from}->{to}");
            assert!(!current.set_blend(0.5));
            assert_eq!(*current.pose(0), current.residents[0].auxiliary);
        }
        assert!(make(10, 11).motion.is_some());
        assert!(make(u32::MAX, 0).motion.is_some());
        // A layer with no retained motion (mode off) is always the snapshot.
        let mut plain = pick_layer(vec![walker(7, [3., 0., 0.], 80.)]);
        assert!(!plain.set_blend(0.5));
        assert!(matches!(plain.pose(0), std::borrow::Cow::Borrowed(_)));
        // Turning the mode off drops the blend and reports a rebuild.
        let mut live = make(10, 11);
        live.set_blend(0.5);
        assert!(live.clear_motion());
        assert!(live.motion.is_none());
        assert!(!live.clear_motion());
    }

    #[test]
    fn smooth_markers_and_picking_follow_the_blended_pose() {
        let mut previous = pick_layer(vec![walker(7, [0., 0., 5.], 0.)]);
        previous.tick = 1000;
        let mut current = pick_layer(vec![walker(7, [2., 0., 5.], 0.)]);
        current.tick = 1001;
        current.retain_motion(&previous);
        let frame = MarkerView {
            camera: pick_camera(),
            detail: 50,
            distance_scale: 1.,
            world_size: [1024., 768.],
        };
        let id = openmt2001::render_scene::DescriptorId { kind: 2, id: 7 };
        let anchor = |layer: &Layer| layer.markers(frame, id, false, 15).unwrap()[0].position[0];
        current.set_blend(1.);
        let at_snapshot = anchor(&current);
        current.set_blend(0.);
        let at_previous = anchor(&current);
        current.set_blend(0.5);
        let halfway = anchor(&current);
        assert!((at_snapshot - at_previous - 2.).abs() < 1e-4);
        assert!((halfway - (at_previous + at_snapshot) / 2.).abs() < 1e-4);
        // The pick box moves with the drawn pose too.
        let pick = |layer: &Layer, point| {
            layer
                .pick(pick_camera(), 50, 1., [1024., 768.], point, true)
                .unwrap()
        };
        current.set_blend(0.);
        let centre = [512, 384];
        assert!(pick(&current, centre).is_some());
        current.set_blend(1.);
        assert!(pick(&current, centre).is_none());
    }

    #[test]
    fn smooth_marker_pulse_is_continuous_and_whole_ticks_match_the_original_steps() {
        let layer = pick_layer(vec![walker(7, [0., 0., 5.], 0.)]);
        let frame = MarkerView {
            camera: pick_camera(),
            detail: 50,
            distance_scale: 1.,
            world_size: [1024., 768.],
        };
        let id = openmt2001::render_scene::DescriptorId { kind: 2, id: 7 };
        let expansion = |tick: f64| layer.markers(frame, id, true, tick).unwrap()[0].position[0];
        // Whole ticks: bit-identical to the u32 path.
        for tick in 0..40u32 {
            assert_eq!(
                expansion(f64::from(tick)).to_bits(),
                layer.markers(frame, id, true, tick).unwrap()[0].position[0].to_bits()
            );
        }
        // Between ticks the corner expansion lies between its neighbours.
        let (low, high) = (expansion(20.), expansion(21.));
        let mid = expansion(20.5);
        assert!(mid > low.min(high) && mid < low.max(high));
    }

    #[test]
    fn citizen_pick_requires_shift_and_keeps_nearest_live_identity() {
        use crate::tooltip::world::Target;
        let layer = pick_layer(vec![
            pick_resident(71, 2, [0., 0., 10.]),
            pick_resident(29, 1, [0., 0., 0.]),
        ]);
        let pick = |shift, point| {
            layer
                .pick(pick_camera(), 50, 1., [1024., 768.], point, shift)
                .unwrap()
        };
        assert_eq!(pick(false, [512, 384]), None);
        assert_eq!(
            pick(true, [512, 384]),
            Some(Target::Descriptor { kind: 1, id: 29 })
        );
        assert_eq!(pick(true, [0, 0]), None);
        // Reversing pool order still chooses nearest, not the final record.
        let layer = pick_layer(layer.residents.into_iter().rev().collect());
        assert_eq!(
            layer
                .pick(pick_camera(), 50, 1., [1024., 768.], [512, 384], true)
                .unwrap(),
            Some(Target::Descriptor { kind: 1, id: 29 })
        );
    }

    #[test]
    fn citizen_pick_uses_renderer_enable_frustum_distance_and_lod_guards() {
        let mut disabled = pick_resident(1, 1, [0., 0., 0.]);
        disabled.auxiliary[0xb8] = 0;
        for resident in [
            disabled,
            pick_resident(2, 1, [0., 0., -40.]),
            pick_resident(3, 1, [100., 0., 0.]),
            pick_resident(4, 1, [0., 0., 500.]),
        ] {
            let layer = pick_layer(vec![resident]);
            assert_eq!(
                layer
                    .pick(pick_camera(), 0, 1., [1024., 768.], [512, 384], true)
                    .unwrap(),
                None
            );
        }
        let layer = pick_layer(vec![pick_resident(5, 2, [0., 0., 40.])]);
        assert_eq!(
            layer
                .pick(pick_camera(), 0, 1., [1024., 768.], [512, 384], true)
                .unwrap(),
            Some(crate::tooltip::world::Target::Descriptor { kind: 2, id: 5 }),
            "distant LOD retains its normal-model pick box"
        );
    }

    #[test]
    fn citizen_pick_does_not_share_nearest_depth_with_buildings() {
        let sample = pick_camera();
        let view = camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        let projection = QueryProjection::new(1024., 768., 45., 1., 3000.).unwrap();
        let building = crate::selection::pick_objects(
            &projection,
            &PickingBoxFaces::authored(),
            view,
            &[openmt2001::render_scene::InspectionObject::from_definition(
                9,
                &pick_resident(0, 1, [0.; 3]).definition,
                openmt2001::street_furniture::Pose {
                    position: [0., 0., -10.],
                    yaw: 0.,
                },
            )],
            [512, 384],
            &mut 1_000_000.,
        )
        .unwrap();
        assert_eq!(building, Some(0));
        let layer = pick_layer(vec![pick_resident(19, 1, [0.; 3])]);
        assert_eq!(
            layer
                .pick(sample, 50, 1., [1024., 768.], [512, 384], true)
                .unwrap(),
            Some(crate::tooltip::world::Target::Descriptor { kind: 1, id: 19 }),
            "4c2ba0 switches pools even with a nearer building"
        );
    }

    #[test]
    fn citizen_caption_joins_live_name_language_rows() {
        let layer = pick_layer(vec![pick_resident(42, 2, [0.; 3])]);
        let language = openmt2001::packed_language::PackedLanguage::test_rows(vec![
            (0..224).map(|i| i as u8).collect(),
            b"Ada".iter().map(|b| b - 32).collect(),
            b"Lovelace".iter().map(|b| b - 32).collect(),
        ]);
        let text = layer.caption(42, &language).unwrap().unwrap();
        assert_eq!(
            text.iter().map(|b| b + 32).collect::<Vec<_>>(),
            b"Ada Lovelace"
        );
        assert_eq!(layer.caption(0, &language).unwrap(), None);
    }

    #[test]
    fn draw_distance_scale_preserves_original_and_lod() {
        for detail in 0..=100 {
            let factor = Policy::distance_factor(detail).unwrap();
            let lod = ((f64::from(factor) * 100. + 50.) as f32).trunc();
            let far = ((f64::from(factor) * 300. + 80.) as f32).trunc();
            for scale in [1., 1.5, 2.] {
                let actual = Policy::from_detail(detail, scale).unwrap().distances;
                assert_eq!(
                    actual.lod_distance.to_bits(),
                    lod.to_bits(),
                    "LOD at {detail}/{scale}"
                );
                let expected_far = if scale == 1. { far } else { far * scale };
                assert_eq!(
                    actual.far_distance.to_bits(),
                    expected_far.to_bits(),
                    "far at {detail}/{scale}"
                );
            }
        }
    }
    fn shopper(age: u32, slot: u16, destination: u8) -> openmt2001::resident::Resident {
        let mut bytes = [0; 0x14a];
        bytes[..4].copy_from_slice(&age.to_le_bytes());
        bytes[0x148..].copy_from_slice(&slot.to_le_bytes());
        bytes[0x54] = destination;
        openmt2001::resident::Resident::from_bytes(bytes)
    }

    fn owners() -> openmt2001::player_manager::Manager {
        openmt2001::player_manager::Manager {
            bytes: [0; 0x28],
            players: [7_u32, 2]
                .into_iter()
                .map(|character| {
                    let mut bytes = vec![0; 0x154];
                    bytes[0x150..0x154].copy_from_slice(&character.to_le_bytes());
                    openmt2001::player_manager::Player {
                        reference: 0,
                        bytes,
                        auxiliaries: vec![],
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn shopping_bag_requires_destination_and_linked_owner() {
        let players = owners();
        let no_palette = |_| panic!("ineligible or neutral shop must not read player colours");
        assert_eq!(
            shopping_bag(&shopper(2, 4, 0xff), &[], &[], &players, no_palette).unwrap(),
            None
        );
        let mut buildings = [[0; 0x394]];
        let mut businesses = [[0; 0x220]];
        buildings[0][0x1c..0x20].copy_from_slice(&(-1_i32).to_le_bytes());
        assert_eq!(
            shopping_bag(&shopper(2, 4, 0), &buildings, &[], &players, no_palette).unwrap(),
            None
        );
        buildings[0][0x1c..0x20].copy_from_slice(&0_i32.to_le_bytes());
        businesses[0][10] = 0xff;
        assert_eq!(
            shopping_bag(
                &shopper(2, 4, 0),
                &buildings,
                &businesses,
                &players,
                no_palette
            )
            .unwrap(),
            None
        );
        businesses[0][10] = 0;
        assert_eq!(
            shopping_bag(
                &shopper(2, 4, 0),
                &buildings,
                &businesses,
                &players,
                no_palette
            )
            .unwrap(),
            Some((2, 0xff888888))
        );
    }

    #[test]
    fn shopping_bag_uses_appearance_and_owner_character() {
        let players = owners();
        let buildings = [[0; 0x394]];
        let mut businesses = [[0; 0x220]];
        for (owner, color) in [(1, 0xff123456), (2, 0xffabcdef)] {
            businesses[0][10] = owner;
            for (age, slot, family) in [
                (0, 4, 0),
                (1, 4, 1),
                (2, 4, 2),
                (3, 4, 3),
                (0, 0, 4),
                (1, 0, 5),
                (2, 0, 6),
                (3, 0, 7),
                (4, 4, 2),
                (4, 0, 6),
            ] {
                let actual = shopping_bag(
                    &shopper(age, slot, 0),
                    &buildings,
                    &businesses,
                    &players,
                    |character| {
                        Ok(match character {
                            7 => 0xff123456,
                            2 => 0xffabcdef,
                            _ => panic!("wrong owner character"),
                        })
                    },
                )
                .unwrap();
                assert_eq!(actual, Some((family, color)));
            }
        }
        businesses[0][10] = 3;
        assert!(
            shopping_bag(
                &shopper(2, 4, 0),
                &buildings,
                &businesses,
                &players,
                |_| Ok(0)
            )
            .is_err()
        );
    }

    #[test]
    fn resident_and_bag_passes_keep_specular_off_and_reuse_frame_pose_and_tint() {
        use openmt2001::{render::SurfaceMode, render_scene::OwnedDraw};
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&384_u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177_u16.to_le_bytes());
        tga[16..18].copy_from_slice(&[32, 8]);
        let markers = 18 + (177 - 97) * 384 * 4;
        tga[markers] = 64;
        tga[markers + 4] = 192;
        let diffuse_row = 18 + (177 - 33) * 384 * 4;
        tga[diffuse_row..diffuse_row + 384 * 4].fill(0x80);
        let suncolors = openmt2001::lighting::SunColors::parse(&tga).unwrap();
        let light = suncolors.sample(0, 0).unwrap();
        let normal = [light.direction[0], light.direction[1], -light.direction[2]];
        let part = |page| {
            vec![Part {
                page,
                vertices: vec![[1., 2., 3., 1., 1., 1., 0.25, 0.75]; 3],
                normals: vec![normal; 3],
            }]
        };
        let mut auxiliary = [0; 284];
        for at in [0x1c, 0x20, 0x24] {
            auxiliary[at..at + 4].copy_from_slice(&1_f32.to_le_bytes());
        }
        let layer = Layer {
            residents: vec![Resident {
                auxiliary,
                definition: [0; 116],
                name: [0; 2],
                row: 2,
                bag: Some((2, 0xff123456)),
            }],
            models: [
                ((2, true, 9), std::sync::Arc::from(part(0))),
                ((34, false, 9), std::sync::Arc::from(part(1))),
            ]
            .into(),
            suncolors,
            initial_time: (0, 0),
            surfaces: vec![],
            range: 0..2,
            box_faces: PickingBoxFaces::authored(),
            tick: 0,
            motion: None,
        };
        let mut draws = (0..2)
            .map(|_| OwnedDraw::texture_page(SurfaceMode::StaticOpaque, 1, 1, vec![255; 4].into()))
            .collect::<Vec<_>>();
        let request = DrawRequest {
            auxiliary_slot: 0,
            model_row: 2,
            lod: true,
            frame: 9,
            transform: openmt2001::people::PeopleTransform {
                matrix: [[1., 0., 0.], [0., 1., 0.], [0., 0., -1.], [10., 20., 30.]],
                translation_only: true,
            },
        };
        let spans = layer.fill(&mut draws, &[request], (0, 0)).unwrap();
        assert_eq!(spans.len(), 1, "shopping bag is a separate descriptor");
        assert_eq!(spans[0].draw, 0);
        assert_eq!(spans[0].vertices, 0..3);
        assert_eq!(draws[0].vertices.len(), 3);
        assert_eq!(draws[1].vertices.len(), 3);
        // 004b39d2 submits residents through 004b5a60 before 004b3a37
        // enables specular for road vehicles. A normal facing the sun still
        // gets no highlight in either resident pass.
        assert!(draws[0].vertices[0][3..6].iter().all(|&c| c > 0.));
        assert!(draws.iter().all(|draw| {
            draw.specular
                .as_ref()
                .unwrap()
                .iter()
                .all(|&color| color == [0.; 3])
        }));
        let palette = openmt2001::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        assert_ne!(
            palette
                .shade_specular(normal, light.direction, normal)
                .unwrap()[1],
            0xff000000
        );
        assert_eq!(draws[1].vertices[0][..3], [11., 22., 27.]);
        assert_eq!(
            draws[1].vertices[0][3..6],
            [0x12, 0x34, 0x56].map(|v| v as f32 / 255.)
        );
        assert_eq!(draws[1].vertices[0][6..], [0.25, 0.75]);
        layer.fill(&mut draws, &[], (0, 0)).unwrap();
        assert!(draws.iter().all(|draw| draw.vertices.is_empty()));
    }

    #[test]
    fn resident_drawing_distances_are_unchanged() {
        for (detail, expected) in [(0, [50., 80.]), (50, [100., 230.]), (100, [200., 530.])] {
            let distances = Policy::from_detail(detail, 1.).unwrap().distances;
            assert_eq!([distances.lod_distance, distances.far_distance], expected);
        }
    }

    #[test]
    fn matches_v14_mixed_object_matrix() {
        // Three mixed cases from six isolated 004e0be4 observations,
        // pinned v1.4/FPCW 0x037f.
        // This catches the original non-orthonormal mixed-angle arithmetic.
        let cases: [([f32; 3], [f32; 3], [f32; 9]); 3] = [
            (
                [30., 60., 10.],
                [1., 1., 1.],
                [
                    0.49240384,
                    -0.08682408,
                    0.86602545,
                    0.576818,
                    0.92806035,
                    -0.25,
                    -0.65178174,
                    0.36216775,
                    0.43301266,
                ],
            ),
            (
                [-17.5, 123.25, 42.75],
                [1., 1., 1.],
                [
                    -0.40262404,
                    0.37218183,
                    0.8362862,
                    0.46271923,
                    0.52963364,
                    -0.16487494,
                    -0.78980047,
                    -0.762_213_2,
                    -0.52291656,
                ],
            ),
            (
                [30., 60., 10.],
                [1., 2., 3.],
                [
                    0.49240384,
                    -0.08682408,
                    0.86602545,
                    1.153636,
                    1.8561207,
                    -0.5,
                    -1.9553453,
                    1.0865033,
                    1.299038,
                ],
            ),
        ];
        for (angles, scales, expected) in cases {
            let mut auxiliary = [0_u8; 284];
            for (i, value) in [10_f32, 20., 30.].into_iter().enumerate() {
                auxiliary[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
            }
            for (i, value) in angles.into_iter().chain(scales).enumerate() {
                auxiliary[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&value.to_le_bytes());
            }
            let actual = object_matrix(&auxiliary).unwrap();
            for (index, (got, want)) in actual[..3].iter().flatten().zip(expected).enumerate() {
                assert!(
                    (got - want).abs() <= 2e-6,
                    "matrix {index}: {got} != {want}"
                );
            }
            assert_eq!(actual[3], [10., 20., 30.]);
        }
    }
    #[test]
    #[ignore = "requires original resident pose fixture"]
    fn matches_native_moving_resident_pose() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_PEOPLE_POSE")).unwrap();
        assert_eq!(&bytes[..8], b"MTPPOSE1");
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 12 + count * 452);
        for (case, record) in bytes[12..].as_chunks::<452>().0.iter().enumerate() {
            let aux = record[..284].try_into().unwrap();
            let f = |at| f32::from_le_bytes(record[at..at + 4].try_into().unwrap());
            let view = std::array::from_fn(|i| f(284 + 4 * i));
            let sun = std::array::from_fn(|i| f(332 + 4 * i));
            let matrix = object_matrix(aux).unwrap();
            let composed = object_view(view, matrix);
            let light = sunlight(matrix, sun);
            for (group, actual, start) in [
                (
                    "matrix",
                    matrix.into_iter().flatten().collect::<Vec<_>>(),
                    344,
                ),
                ("view", composed.to_vec(), 392),
                ("sun", light.to_vec(), 440),
            ] {
                for (cell, value) in actual.into_iter().enumerate() {
                    let expected = f(start + cell * 4);
                    // Host sin/cos can differ in its last bit from x87 FSIN;
                    // this comparison bounds the resulting actual matrix values.
                    assert!(
                        (value - expected).abs() <= 2e-6_f32.max(expected.abs() * 2e-7),
                        "case {case} {group}[{cell}]: {value} != {expected}"
                    );
                }
            }
        }
    }
    #[test]
    #[ignore = "requires original resident visibility fixture"]
    fn matches_native_resident_visibility() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_PEOPLE_VISIBILITY")).unwrap();
        assert_eq!(&bytes[..8], b"MTPEVIS1");
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 12 + count * 308);
        let mut definition = [0_u8; 116];
        let mut values = Vec::new();
        for i in 0..8 {
            values.extend([
                if i & 1 != 0 { 1_f32 } else { -1. },
                if i & 2 != 0 { 2. } else { 0. },
                if i & 4 != 0 { 1. } else { -1. },
            ]);
        }
        values.extend([0., 1., 0., 3., 3_f32.sqrt()]);
        for (dst, value) in definition.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        for (index, case) in bytes[12..].as_chunks::<308>().0.iter().enumerate() {
            let detail = u32::from_le_bytes(case[..4].try_into().unwrap());
            let policy = Policy::from_detail(detail, 1.).unwrap().distances;
            let f = |at| f32::from_le_bytes(case[at..at + 4].try_into().unwrap());
            assert_eq!([policy.lod_distance, policy.far_distance], [f(16), f(20)]);
            let mut auxiliary: [u8; 284] = case[24..].try_into().unwrap();
            let expected = (auxiliary[0xb8] & 2 != 0)
                .then(|| u32::from_le_bytes(auxiliary[0x34..0x38].try_into().unwrap()) as usize);
            auxiliary[0xb8] = 13;
            let projection =
                QueryProjection::new(640., 480., 45., 1., policy.far_distance).unwrap();
            let actual = policy
                .initial_pose(
                    &auxiliary,
                    &definition,
                    8,
                    [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.],
                    &projection,
                )
                .unwrap();
            assert_eq!(actual, expected, "case {index}");
        }
    }
}
