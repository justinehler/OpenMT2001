//! Shared original scene assembly from byte inputs. Host I/O and presentation stay outside.
use crate::{
    archive::ArchiveIndex,
    board::Board,
    build_file::BuildFile,
    geometry,
    material::{BuildingMaterials, FacadeMaterial},
    pe::PeImage,
    render::{SecondaryTexture, SurfaceMode, TexturedDraw},
    roof,
    scene::{self, SceneBuilding},
    texture::TextureSet,
    water::multitexture::{self, Pass, Phases, Route, RouteFacts},
};
use glam::{Mat4, Vec3};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

/// 004c0200 loads this ground mesh; 004b8d20 swaps its pages by era.
const ROADS_MESH: &str = "gamedata2/roads/roads.tm";

mod park_railings;
mod static_cache;
mod station_details;

pub use static_cache::{StaticAssemblyCache, StaticAssemblyStats};

/// Original zero-rotation auxiliary pose used by initialized buildings.
/// 4f24d0 negates the matrix's local-Z row before submitting vertices.
#[derive(Clone, Copy, Debug)]
struct BuildingPose {
    translation: [f32; 3],
    scale: [f32; 3],
}
impl BuildingPose {
    fn from_record(record: &[u8]) -> Result<Self, String> {
        let value = |at| f32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        if [0x64, 0x68, 0x6c].map(value).iter().any(|v| *v != 0.) {
            return Err("runtime building has unsupported auxiliary rotation".into());
        }
        // 444ff0 builds the completed building's +0x110 model matrix with
        // unit scale. Tag-4 saves serialize only the first 0x40 bytes, so
        // their reconstructed auxiliary +0x70 fields are zero; static map
        // buildings also reach status 4 with those fields untouched. The
        // pending-world growth stages 1..3 do use +0x70 as their live scale.
        let status = u32::from_le_bytes(record[0x14..0x18].try_into().unwrap());
        let scale = if status == 4 {
            [1.; 3]
        } else {
            std::array::from_fn(|i| value(0x70 + i * 4))
        };
        let pose = Self {
            translation: std::array::from_fn(|i| value(0x58 + i * 4)),
            scale,
        };
        if !pose
            .translation
            .into_iter()
            .chain(pose.scale)
            .all(f32::is_finite)
        {
            return Err("runtime building has nonfinite auxiliary pose".into());
        }
        Ok(pose)
    }
    // 4f2390 calls 4e3770 before multiplying the light vector by127.
    // shade_static performs the remaining local-Z sign and127 operations.
    fn sunlight(self, sun: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| (f64::from(sun[i]) * f64::from(self.scale[i])) as f32)
    }
    fn position(self, position: [f32; 3]) -> Result<[f32; 3], String> {
        let mut result = [0.; 3];
        for i in 0..3 {
            let mut value = crate::x87::Sum::from_f32(position[i])?;
            value.mul_f32(if i == 2 {
                -self.scale[i]
            } else {
                self.scale[i]
            })?;
            value.add_f32(self.translation[i])?;
            result[i] = value.to_f32();
        }
        Ok(result)
    }
}

#[derive(Clone, Copy)]
pub struct OriginalAssets<'a> {
    pub executable: &'a [u8],
    pub directory: &'a [u8],
    pub archive: &'a [u8],
}

pub enum Source<'a> {
    Model {
        index: usize,
        height: u8,
        variation: u32,
    },
    /// One already-selected, world-placed building with original materials.
    /// The caller owns and can cache the resulting draws separately from the city.
    Preview(SceneBuilding),
    Map(&'a str),
    Save(&'a [u8]),
    /// Borrow initialized live building records. No save container is synthesized.
    RuntimeBuildings {
        records: &'a [[u8; 0x394]],
        category_base: u32,
    },
}

pub struct Request<'a> {
    pub build_file: &'a [u8],
    pub source: Source<'a>,
    pub original: Option<OriginalAssets<'a>>,
    pub suncols: Option<&'a [u8]>,
    pub phase: Option<u32>,
    pub camera: Option<crate::flyby::CameraSample>,
    pub width: u32,
    pub height: u32,
    /// Retain the complete sky for camera animation; capture leaves this false.
    pub animated: bool,
}

/// Retained descriptor geometry for model visibility and synthetic picking tests.
#[derive(Clone, Debug)]
pub struct InspectionObject {
    pub kind: u16,
    pub bounds: [[f32; 3]; 8],
    pub center: [f32; 3],
    pub radius: f32,
}
impl InspectionObject {
    pub fn from_definition(
        kind: u16,
        definition: &[u8; 116],
        pose: crate::street_furniture::Pose,
    ) -> Self {
        let float = |at| f32::from_le_bytes(definition[at..at + 4].try_into().unwrap());
        let transform = pose.transform();
        // Definitions already negate model Z; the draw transform consumes raw XYZ.
        let position = |[x, y, z]: [f32; 3]| transform.position([x, y, -z]);
        Self {
            kind,
            bounds: std::array::from_fn(|i| {
                position(std::array::from_fn(|axis| float(i * 12 + axis * 4)))
            }),
            center: position([float(96), float(100), float(104)]),
            radius: float(112),
        }
    }
}

pub use crate::hover_colour::DescriptorId;

/// Snapshot counts right after base city assembly (before appearance passes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseCityWatermark {
    pub draws: usize,
    pub vertex_count: usize,
    pub diagnostics: usize,
    pub lighting: usize,
}

/// Vertices submitted with one descriptor's +0x3c colour (4f1c20).
#[derive(Clone, Debug)]
pub struct DescriptorSpan {
    pub descriptor: DescriptorId,
    pub draw: usize,
    pub vertices: std::ops::Range<usize>,
    pub base_colour: u32,
}

/// Owned surfaces retain decoded textures once per source image.
#[derive(Clone)]
pub struct Scene {
    pub draws: Vec<OwnedDraw>,
    pub descriptor_spans: Vec<DescriptorSpan>,
    pub camera: [f32; 16],
    /// Logical viewport used by world projection and culling; independent of UI and attachments.
    pub world_size: [f32; 2],
    pub fog: Option<crate::render::EyeFog>,
    pub building_count: usize,
    /// Fixed utility/marina profiles, independent of the script building pool.
    pub city_structures: Vec<SceneBuilding>,
    /// Upper model Y per category, before the scene object's Y translation.
    pub category_model_heights: BTreeMap<usize, f32>,
    pub inspection_buildings: Vec<InspectionBuilding>,
    /// Original one-based category owner slots; absent for unsaved map previews.
    pub saved_category_owners: Option<[u8; 52]>,
    /// Snapshot catalog, including original availability; absent for map previews.
    pub saved_business_catalog: Option<crate::business_pool::BusinessCatalog>,
    pub saved_commodity_rows: Option<[[u8; 0x1c]; 32]>,
    /// Exact saved player prefixes for read-only frontend reports.
    pub saved_players: Vec<[u8; 0x1b8]>,
    pub vertex_count: usize,
    pub diagnostics: Vec<String>,
    animation: Option<Animation>,
    runtime_patches: Option<RuntimePatches>,
    ground_colors: [u32; 2],
    street_furniture: Vec<(crate::street_furniture::Kind, usize)>,
    street_furniture_era: u32,
    street_furniture_detail: u8,
    halos: Option<crate::light_halos::Layer>,
    station_details: Vec<usize>,
    /// Every draw that samples each of roads.tm's two texture pages, in the
    /// mesh's part order, for the era road textures. The bridges and banks
    /// that name the same road textures hit the original's texture cache, so
    /// they share these pages and change with them.
    road_pages: Vec<Vec<usize>>,
    /// Era whose road textures the road draws hold (00545658); none while
    /// they still hold roads.tm's built-in pages.
    road_era: Option<u32>,
}

/// Original model-space inputs for the portions of shared material batches
/// emitted by initialized buildings. A construction tick changes only its
/// auxiliary pose; retaining these inputs avoids rebuilding all city scenery.
#[derive(Clone)]
struct RuntimePatches {
    spans: Vec<RuntimeSpan>,
    sunlight: [f32; 3],
    palette: Option<crate::lighting::Palette>,
}

#[derive(Clone)]
struct RuntimeSpan {
    slot: usize,
    key: (usize, usize),
    draw: usize,
    start: usize,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}

/// Model-space bounds retained in original category insertion order.
#[derive(Clone)]
pub struct InspectionBuilding {
    pub category: usize,
    /// Position in the block linked list (0x445f50), independent of pool slot.
    pub category_position: usize,
    pub saved_slot: Option<usize>,
    /// Live pool identity for freshly initialized records, distinct from a save.
    pub runtime_slot: Option<usize>,
    pub lot: [u8; 4],
    pub height: u8,
    pub kind: u8,
    pub quality: u8,
    pub saved_business: Option<SavedBusinessInspection>,
    /// Snapshot of a validated live retail or landscape ledger, distinct from a save input.
    pub initialized_business: Option<SavedBusinessInspection>,
    pub initialized_apartment: Option<InitializedApartmentInspection>,
    /// Saved building+2d owner resolved through ordered players and player+150.
    pub saved_owner_character: Option<u32>,
    /// First original category-relative entrance (building+224); absent is unresolved.
    pub camera_entrance: Option<[f32; 3]>,
    pub bounds: [[f32; 3]; 8],
    pub center: [f32; 3],
    pub radius: f32,
    pub translation: [f32; 3],
}

/// Read-only snapshot from a validated live apartment/business link.
#[derive(Clone)]
pub struct InitializedApartmentInspection {
    pub slot: usize,
    pub name_text_id: u32,
    pub record: [u8; 0x220],
    /// Linked business+0xa proprietor, resolved through player+0x150.
    pub owner_character: Option<u32>,
}

#[derive(Clone)]
pub struct SavedBusinessInspection {
    pub slot: usize,
    /// Exact business bytes for original panel adapters; the containing field
    /// distinguishes a saved record from an initialized live record.
    pub record: [u8; 0x220],
    /// Linked business proprietor, distinct from building+0x2d land ownership.
    pub owner_character: Option<u32>,
    pub business_type: u32,
    pub name_text_id: u32,
    pub account: crate::economy::BusinessAccount,
}

impl InspectionBuilding {
    pub fn business(&self) -> Option<&SavedBusinessInspection> {
        self.initialized_business
            .as_ref()
            .or(self.saved_business.as_ref())
    }
}

#[derive(Clone)]
pub struct OwnedDraw {
    active_vertices: Option<usize>,
    pub view_projection: Option<[f32; 16]>,
    pub vertices: Vec<[f32; 8]>,
    pub specular: Option<Vec<[f32; 3]>>,
    pub diffuse_alpha: Option<Vec<u8>>,
    /// Optional 1-based per-vertex light-key table indices (`0` uses direct
    /// vertex diffuse/specular colours).
    pub light_keys: Option<Vec<u32>>,
    pub mode: SurfaceMode,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub mipmaps: bool,
    pub secondary: Option<OwnedSecondary>,
}

#[derive(Clone)]
pub struct OwnedSecondary {
    pub uv: Vec<[f32; 2]>,
    pub diffuse_alpha: u8,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub mipmaps: bool,
}

impl OwnedDraw {
    /// How many leading vertices are submitted (`None`: all of them).
    #[doc(hidden)]
    pub fn active_vertex_count(&self) -> Option<usize> {
        self.active_vertices
    }

    pub(crate) fn set_visible(&mut self, visible: bool) -> bool {
        let count = if visible { self.vertices.len() } else { 0 };
        let changed = self.active_vertices != Some(count);
        self.active_vertices = Some(count);
        changed
    }

    /// Retained standalone material surface; callers fill verified geometry.
    pub fn texture_page(mode: SurfaceMode, width: u32, height: u32, rgba: Arc<[u8]>) -> Self {
        Self {
            active_vertices: None,
            view_projection: None,
            vertices: Vec::new(),
            specular: Some(Vec::new()),
            diffuse_alpha: None,
            light_keys: None,
            mode,
            width,
            height,
            rgba,
            mipmaps: true,
            secondary: None,
        }
    }

    pub fn borrowed(&self) -> TexturedDraw<'_> {
        let count = self.active_vertices.unwrap_or(self.vertices.len());
        // Optional channels may be absent, but a present channel must cover
        // every submitted vertex (as required by render::expand_vertices).
        // Reject malformed geometry rather than inventing colors or UVs.
        let invalid = count > self.vertices.len()
            || self.specular.as_ref().is_some_and(|v| v.len() < count)
            || self.diffuse_alpha.as_ref().is_some_and(|v| v.len() < count)
            || self.light_keys.as_ref().is_some_and(|k| k.len() < count)
            || self.secondary.as_ref().is_some_and(|s| s.uv.len() < count);
        let count = if invalid {
            static LOGGED_INVALID_DRAW: std::sync::Once = std::sync::Once::new();
            LOGGED_INVALID_DRAW.call_once(|| {
                eprintln!(
                    "Discarding malformed {:?} draw: active {count}, vertices {}, specular {:?}, diffuse alpha {:?}, light keys {:?}, secondary UV {:?}",
                    self.mode,
                    self.vertices.len(),
                    self.specular.as_ref().map(Vec::len),
                    self.diffuse_alpha.as_ref().map(Vec::len),
                    self.light_keys.as_ref().map(Vec::len),
                    self.secondary.as_ref().map(|s| s.uv.len()),
                );
            });
            0
        } else {
            count
        };
        TexturedDraw {
            view_projection: self.view_projection,
            vertices: &self.vertices[..count],
            specular: self.specular.as_ref().map(|v| &v[..count]),
            diffuse_alpha: self.diffuse_alpha.as_ref().map(|v| &v[..count]),
            light_keys: self.light_keys.as_ref().map(|k| &k[..count]),
            mode: self.mode,
            width: self.width,
            height: self.height,
            rgba: &self.rgba,
            mipmaps: self.mipmaps,
            secondary: self.secondary.as_ref().map(|s| SecondaryTexture {
                uv: &s.uv[..count],
                diffuse_alpha: s.diffuse_alpha,
                width: s.width,
                height: s.height,
                rgba: &s.rgba,
                mipmaps: s.mipmaps,
            }),
        }
    }
}

pub fn assemble(request: Request<'_>) -> Result<Scene, String> {
    assemble_with_style(request, None)
}

/// The host's original board.prm palette; omitted by PE-default geometry fixtures.
pub fn assemble_with_style(
    request: Request<'_>,
    style: Option<&crate::board_style::Style>,
) -> Result<Scene, String> {
    assemble_with_style_internal(request, style, None, None)
}

/// Same scene, but every PE image the assembler opens reuses the caller's
/// already extracted game-data store (the one `PeImage::with_game_data` gives
/// the rest of the host) instead of extracting the executable's data again for
/// each of the half dozen consumers. The store must come from the same
/// executable as `request.original`; output is identical to
/// `assemble_with_style`.
pub fn assemble_with_style_data(
    request: Request<'_>,
    style: Option<&crate::board_style::Style>,
    game_data: Option<&crate::game_data::GameDataStore>,
) -> Result<Scene, String> {
    assemble_with_style_internal(request, style, game_data, None)
}

/// Same scene as `assemble_with_style_data`, reusing static invariant assembly
/// caches (setup/board, `FontPanels` celestial atlas, sky/star tables, static
/// halo assets, and scenery meshes) across city rebuilds.
pub fn assemble_with_static_cache(
    request: Request<'_>,
    style: Option<&crate::board_style::Style>,
    game_data: Option<&crate::game_data::GameDataStore>,
    cache: Option<&mut StaticAssemblyCache>,
) -> Result<Scene, String> {
    assemble_with_style_internal(request, style, game_data, cache)
}

fn open_image<'a>(
    bytes: &'a [u8],
    game_data: Option<&'a crate::game_data::GameDataStore>,
) -> Result<PeImage<'a>, String> {
    match game_data {
        Some(data) => PeImage::with_game_data(bytes, data),
        None => PeImage::parse(bytes),
    }
}

pub fn assemble_with_style_cached(
    request: Request<'_>,
    style: Option<&crate::board_style::Style>,
) -> Result<Scene, String> {
    // #712: archived materials need no loose-file conversion cache.
    assemble_with_style_internal(request, style, None, None)
}

enum TextureFamily<'a> {
    Borrowed(TextureSet<'a>),
    Cached(Arc<[static_cache::CachedTextureRecord]>),
    CachedSingle(Option<static_cache::CachedSceneryTexture>),
}

enum TexPixels<'a> {
    Borrowed(&'a [u8]),
    Owned(Arc<[u8]>),
}

impl<'a> TexPixels<'a> {
    fn into_arc(self, own_image: &mut impl FnMut(&[u8]) -> Arc<[u8]>) -> Arc<[u8]> {
        match self {
            Self::Borrowed(bytes) => own_image(bytes),
            Self::Owned(arc) => arc,
        }
    }
}

struct TextureInfo<'a> {
    width: u32,
    height: u32,
    header_flags: u32,
    dedicated_mipmaps: bool,
    pixels: TexPixels<'a>,
}

impl<'a> TextureFamily<'a> {
    fn len(&self) -> usize {
        match self {
            Self::Borrowed(set) => set.textures.len(),
            Self::Cached(records) => records.len(),
            Self::CachedSingle(record) => usize::from(record.is_some()),
        }
    }

    fn get(&self, index: usize) -> Option<TextureInfo<'a>> {
        match self {
            Self::Borrowed(set) => set.textures.get(index).map(|t| TextureInfo {
                width: t.width,
                height: t.height,
                header_flags: t.header[0],
                dedicated_mipmaps: dedicated_scenery_mipmaps(t),
                pixels: TexPixels::Borrowed(t.texels),
            }),
            Self::Cached(records) => records.get(index).map(|t| TextureInfo {
                width: t.width,
                height: t.height,
                header_flags: t.header[0],
                dedicated_mipmaps: t.header[0] & 2 != 0
                    && t.width == t.height
                    && t.width.is_power_of_two(),
                pixels: TexPixels::Owned(Arc::clone(&t.rgba)),
            }),
            Self::CachedSingle(record) => (index == 0)
                .then(|| {
                    record.as_ref().map(|t| TextureInfo {
                        width: t.width,
                        height: t.height,
                        header_flags: t.header_flags,
                        dedicated_mipmaps: t.dedicated_mipmaps,
                        pixels: TexPixels::Owned(Arc::clone(&t.rgba)),
                    })
                })
                .flatten(),
        }
    }
}

enum SceneryPages {
    Owned(Vec<crate::scene_assets::SceneryPage>),
    Cached(Arc<static_cache::CachedScenery>),
}

impl SceneryPages {
    fn get(&self, index: usize) -> (u32, u32, TexPixels<'_>) {
        match self {
            Self::Owned(pages) => {
                let page = &pages[index];
                (page.side, page.flags, TexPixels::Borrowed(&page.rgba))
            }
            Self::Cached(scenery) => {
                let page = &scenery.scenery_pages[index];
                (
                    page.side,
                    page.flags,
                    TexPixels::Owned(Arc::clone(&page.rgba)),
                )
            }
        }
    }
}

fn assemble_with_style_internal(
    request: Request<'_>,
    style: Option<&crate::board_style::Style>,
    game_data: Option<&crate::game_data::GameDataStore>,
    mut static_cache: Option<&mut StaticAssemblyCache>,
) -> Result<Scene, String> {
    if request.width == 0
        || request.height == 0
        || request.width > i32::MAX as u32
        || request.height > i32::MAX as u32
    {
        return Err("scene viewport must fit positive i32 dimensions".into());
    }
    if let Some(sample) = request.camera {
        validate_camera(sample)?;
    }
    if request.suncols.is_some() && request.original.is_none() {
        return Err("scene lighting requires original assets".into());
    }
    let mut diagnostics = Vec::new();
    let scene_mode = !matches!(&request.source, Source::Model { .. } | Source::Preview(_));
    let preview_mode = matches!(&request.source, Source::Preview(_));
    let file = BuildFile::parse(request.build_file)?;
    let executable = request.original.map(|a| a.executable);
    let archive = request.original.map(|a| a.archive);
    let directory = request.original.map(|a| a.directory);
    if (scene_mode || preview_mode) && request.original.is_none() {
        return Err("city and building preview require original assets".into());
    }
    let cached_context = if scene_mode {
        if let (Some(cache), Some(orig)) = (static_cache.as_deref_mut(), request.original) {
            let digests = static_cache::AssemblyDigests::compute(
                orig.executable,
                orig.directory,
                request.build_file,
            );
            let setup = cache.setup_board(
                &digests,
                orig.executable,
                orig.directory,
                orig.archive,
                &file,
                style,
                game_data,
            )?;
            Some((digests, setup))
        } else {
            None
        }
    } else {
        None
    };
    let materials_owned = if cached_context.is_some() {
        None
    } else {
        executable
            .map(|bytes| BuildingMaterials::from_image(&open_image(bytes, game_data)?))
            .transpose()?
    };
    let materials: Option<&BuildingMaterials> = cached_context
        .as_ref()
        .map(|(_, setup)| setup.materials.as_ref())
        .or(materials_owned.as_ref());
    let mut sets: Vec<TextureFamily<'_>> = Vec::new();
    let mut scenery_pages = SceneryPages::Owned(Vec::new());
    let mut scenery_families = BTreeMap::new();
    let mut water_families = Vec::new();
    let mut water_meshes = Vec::new();
    let mut saved_phase = None;
    let mut street_furniture_era = 0;
    let mut furniture_families = BTreeMap::new();
    let mut halo_instances = Vec::new();
    let mut signal_posts = (Vec::new(), Vec::new());
    let mut signal_batches = BTreeMap::new();
    let mut furniture_batches = BTreeMap::new();
    let mut station_detail_families = std::collections::BTreeSet::new();
    let mut road_families = Vec::new();
    let mut saved_category_owners = None;
    let mut saved_business_catalog = None;
    let mut saved_commodity_rows = None;
    let mut saved_players = Vec::new();
    if let Some((_, setup)) = &cached_context {
        for base in &setup.base_textures {
            sets.push(TextureFamily::Cached(Arc::clone(base)));
        }
    } else if let (Some(archive), Some(directory)) = (&archive, &directory) {
        let index =
            ArchiveIndex::parse(directory, archive.len() as u64).map_err(|e| e.to_string())?;
        for path in [
            "gamedata2/buildtextures/textures.gtd",
            "gamedata2/rooftextures/textures.gtd",
            "gamedata2/BuildingTextures/textures.gtd",
        ] {
            let entry = index
                .find(path)
                .ok_or("missing original texture collection")?;
            sets.push(TextureFamily::Borrowed(
                TextureSet::parse(
                    &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                )
                .map_err(|e| e.to_string())?,
            ));
        }
    }
    let mut inputs = Vec::new();
    let mut saved_slots = Vec::new();
    let mut camera_entrances = Vec::new();
    let mut runtime_entrances = Vec::new();
    let mut runtime_slots = Vec::new();
    let mut runtime_poses = Vec::new();
    let mut saved_businesses = Vec::new();
    let mut saved_owner_characters = Vec::new();
    let mut cached_buildings: Option<Vec<Arc<static_cache::CachedBuildingMesh>>> = None;
    let mut cached_building_count = 0usize;
    if scene_mode {
        let uncached_board = if cached_context.is_some() {
            None
        } else {
            let mut board = Board::from_v14(&open_image(executable.unwrap(), game_data)?)?;
            if let Some(style) = style {
                style.apply_board(&mut board)?;
            }
            Some(board)
        };
        let board: &Board = cached_context
            .as_ref()
            .map(|(_, setup)| setup.styled_board.as_ref())
            .or(uncached_board.as_ref())
            .unwrap();
        let use_building_cache = cached_context.is_some() && static_cache.is_some();
        if let (Some((digests, setup)), Some(cache)) =
            (&cached_context, static_cache.as_deref_mut())
        {
            cache.prepare_building_mesh_cache(digests, &setup.index, archive.unwrap(), style);
        }
        let mut cached_railing_len: Option<usize> = None;
        let resolve_saved_mesh = |saved: &crate::save::SavedBuilding<'_>,
                                  cache: &mut StaticAssemblyCache,
                                  cached_railing_len: &mut Option<usize>|
         -> Result<Arc<static_cache::CachedBuildingMesh>, String> {
            let (digests, setup) = cached_context.as_ref().unwrap();
            let kind_u32 = u32::from_le_bytes(saved.bytes[0x24..0x28].try_into().unwrap());
            let quality = saved.bytes[0x2c];
            if kind_u32 > 2 || quality > 2 {
                return Err("unsupported saved building kind or quality".into());
            }
            let center = saved.center();
            if !center.into_iter().all(f32::is_finite) {
                return Err("non-finite saved building center".into());
            }
            let key = static_cache::BuildingMeshKey {
                block_id: saved.category,
                lot_endpoints: saved.lot_endpoints(),
                height: saved.height(),
                kind: kind_u32 as u8,
                quality,
                variation: u32::from_le_bytes(saved.bytes[0x20..0x24].try_into().unwrap()),
                center_bits: [center[0].to_bits(), center[1].to_bits()],
                has_materials: materials.is_some(),
            };
            if let Some(hit) = cache.get_building_mesh(&key) {
                return Ok(hit);
            }
            let building = SceneBuilding::from_saved(saved, board, &file)?;
            let arch = archive.unwrap();
            let dir_digest = digests.directory;
            let idx = &setup.index;
            let mesh = Arc::new(static_cache::build_cached_building_mesh(
                &building,
                board,
                materials,
                true,
                || {
                    if let Some(len) = *cached_railing_len {
                        return Ok(Some(len));
                    }
                    let textures = cache.railing_textures(dir_digest, idx, arch)?;
                    let len = textures.len();
                    *cached_railing_len = Some(len);
                    Ok(Some(len))
                },
            )?);
            cache.insert_building_mesh(key, Arc::clone(&mesh));
            Ok(mesh)
        };

        if use_building_cache {
            let cache = static_cache.as_deref_mut().unwrap();
            let mut meshes: Vec<Arc<static_cache::CachedBuildingMesh>> = Vec::new();
            match request.source {
                Source::Save(data) => {
                    let save = crate::save::SaveFile::parse(data)?;
                    let clock = save.clock()?;
                    saved_phase = Some(request.phase.unwrap_or(clock.calendar[0]));
                    street_furniture_era = clock.calendar[2];
                    save.validate_compatibility(&open_image(executable.unwrap(), game_data)?)?;
                    let players = save.players()?;
                    let player_count = players.len();
                    saved_players = players.iter().map(|p| *p.bytes).collect();
                    let mut owners = [0; 52];
                    for (category, owner) in owners.iter_mut().enumerate() {
                        *owner = save.category_owner(category)?;
                        if usize::from(*owner) > player_count {
                            return Err("saved category owner leaves player roster".into());
                        }
                    }
                    saved_category_owners = Some(owners);
                    let economy = save.economy()?;
                    let commodities = save
                        .sections
                        .iter()
                        .find(|s| s.tag == 0x200000)
                        .ok_or("missing saved commodity catalog")?
                        .payload;
                    if commodities.len() != 32 * 0x1c {
                        return Err("saved commodity catalog length".into());
                    }
                    saved_commodity_rows = Some(std::array::from_fn(|i| {
                        commodities[i * 0x1c..(i + 1) * 0x1c].try_into().unwrap()
                    }));
                    let businesses = economy.businesses().collect::<Vec<_>>();
                    let business_info = save
                        .sections
                        .iter()
                        .find(|s| s.tag == 0x40000)
                        .ok_or("missing saved business catalog")?
                        .payload;
                    if business_info.len() != 45 * 0x74 {
                        return Err("saved business catalog length".into());
                    }
                    let rows: Vec<[u8; 0x74]> = business_info.as_chunks::<0x74>().0.to_vec();
                    saved_business_catalog =
                        Some(crate::business_pool::BusinessCatalog::from_rows(
                            rows.try_into()
                                .map_err(|_| "saved business catalog length")?,
                        ));
                    for saved in &save.buildings()? {
                        saved_slots.push(saved.slot);
                        let owner = saved.bytes[0x2d];
                        let character = if owner == 0 {
                            None
                        } else {
                            let player = players
                                .get(usize::from(owner) - 1)
                                .ok_or("saved building owner leaves player roster")?;
                            let character =
                                u32::from_le_bytes(player.bytes[0x14c..0x150].try_into().unwrap());
                            if character >= 10 {
                                return Err("saved owner character leaves original palette".into());
                            }
                            Some(character)
                        };
                        saved_owner_characters.push(character);
                        let index = i32::from_le_bytes(saved.bytes[0x1c..0x20].try_into().unwrap());
                        let business = if index == -1 {
                            None
                        } else {
                            let slot = usize::try_from(index)
                                .map_err(|_| "negative saved business index")?;
                            let business =
                                businesses.get(slot).ok_or("saved business leaves pool")?;
                            if usize::from(business.building_index()) != saved.slot {
                                return Err("saved business/building linkage disagrees".into());
                            }
                            let proprietor = business.bytes[0xa];
                            let owner_character = if proprietor == 0 {
                                None
                            } else {
                                let player = players
                                    .get(usize::from(proprietor) - 1)
                                    .ok_or("saved business owner leaves player roster")?;
                                let character = u32::from_le_bytes(
                                    player.bytes[0x14c..0x150].try_into().unwrap(),
                                );
                                if character >= 10 {
                                    return Err(
                                        "saved business owner character leaves palette".into()
                                    );
                                }
                                Some(character)
                            };
                            Some(SavedBusinessInspection {
                                slot,
                                record: *business.bytes,
                                owner_character,
                                business_type: business.business_type(),
                                name_text_id: match business.business_type() {
                                    u32::MAX => 0x35e,
                                    kind @ 0..45 => {
                                        let at = kind as usize * 0x74 + 4;
                                        u32::from_le_bytes(
                                            business_info[at..at + 4].try_into().unwrap(),
                                        )
                                    }
                                    _ => {
                                        return Err("saved business type leaves catalog".into());
                                    }
                                },
                                account: crate::economy::BusinessAccount::from_saved(business),
                            })
                        };
                        saved_businesses.push(business);
                        let mesh = resolve_saved_mesh(saved, cache, &mut cached_railing_len)?;
                        camera_entrances.push(mesh.first_entrance);
                        meshes.push(mesh);
                    }
                }
                Source::RuntimeBuildings {
                    records,
                    category_base,
                } => {
                    if !crate::building_pool::valid_storage(records) || category_base == 0 {
                        return Err("runtime scene requires initialized600-building arena".into());
                    }
                    saved_phase = request.phase;
                    for (slot, record) in crate::building_pool::indexed(records)
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r[0x3f] != 0)
                    {
                        let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
                        if word(0) as usize != slot || word(0x170) == 0 {
                            return Err("runtime scene building identity/model binding".into());
                        }
                        let category_offset = word(0x40)
                            .checked_sub(category_base)
                            .ok_or("runtime scene category precedes arena")?;
                        if !category_offset.is_multiple_of(0x17c) || category_offset / 0x17c >= 52 {
                            return Err("runtime scene category reference".into());
                        }
                        let category = (category_offset / 0x17c) as usize;
                        let entrance_count = word(0x220);
                        if entrance_count > 8 {
                            return Err("runtime scene entrance count".into());
                        }
                        let entrance = if entrance_count == 0 {
                            None
                        } else {
                            let p: [f32; 3] =
                                std::array::from_fn(|i| f32::from_bits(word(0x224 + i * 4)));
                            if !p.into_iter().all(f32::is_finite) {
                                return Err("runtime scene nonfinite entrance".into());
                            }
                            Some(p)
                        };
                        runtime_entrances.push(entrance);
                        runtime_slots.push(slot);
                        runtime_poses.push(BuildingPose::from_record(record)?);
                        let saved = crate::save::SavedBuilding {
                            slot,
                            category,
                            bytes: record[..0x40].try_into().unwrap(),
                        };
                        let mesh = resolve_saved_mesh(&saved, cache, &mut cached_railing_len)?;
                        camera_entrances.push(entrance);
                        meshes.push(mesh);
                    }
                }
                Source::Map(text) => {
                    saved_phase = request.phase;
                    let (digests, setup) = cached_context.as_ref().unwrap();
                    let arch = archive.unwrap();
                    let dir_digest = digests.directory;
                    let idx = &setup.index;
                    for spec in scene::parse_static_map(text)? {
                        let building = SceneBuilding::resolve(spec, board, &file)?;
                        let [x, y, w, d] = building.spec.lot;
                        let key = static_cache::BuildingMeshKey {
                            block_id: building.block_id,
                            lot_endpoints: [x, y, x + w - 1, y + d - 1],
                            height: building.spec.height,
                            kind: building.spec.kind,
                            quality: building.spec.quality,
                            variation: building.spec.variation,
                            center_bits: [
                                building.center[0].to_bits(),
                                building.center[1].to_bits(),
                            ],
                            has_materials: materials.is_some(),
                        };
                        let mesh = if let Some(hit) = cache.get_building_mesh(&key) {
                            hit
                        } else {
                            let built = Arc::new(static_cache::build_cached_building_mesh(
                                &building,
                                board,
                                materials,
                                true,
                                || {
                                    if let Some(len) = cached_railing_len {
                                        return Ok(Some(len));
                                    }
                                    let textures = cache.railing_textures(dir_digest, idx, arch)?;
                                    let len = textures.len();
                                    cached_railing_len = Some(len);
                                    Ok(Some(len))
                                },
                            )?);
                            cache.insert_building_mesh(key, Arc::clone(&built));
                            built
                        };
                        camera_entrances.push(mesh.first_entrance);
                        meshes.push(mesh);
                    }
                }
                Source::Model { .. } | Source::Preview(_) => unreachable!(),
            }
            cached_building_count = meshes.len();
            let (digests, setup) = cached_context.as_ref().unwrap();
            let arch = archive.unwrap();
            let dir_digest = digests.directory;
            let idx = &setup.index;
            let struct_meshes = if let Some(hit) = cache.get_city_structure_meshes() {
                hit
            } else {
                let mut built = Vec::with_capacity(setup.city_structures.len());
                for structure in setup.city_structures.iter() {
                    built.push(Arc::new(static_cache::build_cached_building_mesh(
                        structure,
                        board,
                        materials,
                        false,
                        || {
                            if let Some(len) = cached_railing_len {
                                return Ok(Some(len));
                            }
                            let textures = cache.railing_textures(dir_digest, idx, arch)?;
                            let len = textures.len();
                            cached_railing_len = Some(len);
                            Ok(Some(len))
                        },
                    )?));
                }
                let arc: Arc<[Arc<static_cache::CachedBuildingMesh>]> = Arc::from(built);
                cache.set_city_structure_meshes(Arc::clone(&arc));
                arc
            };
            meshes.extend(struct_meshes.iter().cloned());
            cached_buildings = Some(meshes);
        } else {
            let buildings = match request.source {
                Source::Save(data) => {
                    let save = crate::save::SaveFile::parse(data)?;
                    let clock = save.clock()?;
                    saved_phase = Some(request.phase.unwrap_or(clock.calendar[0]));
                    street_furniture_era = clock.calendar[2];
                    save.validate_compatibility(&open_image(executable.unwrap(), game_data)?)?;
                    let players = save.players()?;
                    let player_count = players.len();
                    saved_players = players.iter().map(|p| *p.bytes).collect();
                    let mut owners = [0; 52];
                    for (category, owner) in owners.iter_mut().enumerate() {
                        *owner = save.category_owner(category)?;
                        if usize::from(*owner) > player_count {
                            return Err("saved category owner leaves player roster".into());
                        }
                    }
                    saved_category_owners = Some(owners);
                    let economy = save.economy()?;
                    let commodities = save
                        .sections
                        .iter()
                        .find(|s| s.tag == 0x200000)
                        .ok_or("missing saved commodity catalog")?
                        .payload;
                    if commodities.len() != 32 * 0x1c {
                        return Err("saved commodity catalog length".into());
                    }
                    saved_commodity_rows = Some(std::array::from_fn(|i| {
                        commodities[i * 0x1c..(i + 1) * 0x1c].try_into().unwrap()
                    }));
                    let businesses = economy.businesses().collect::<Vec<_>>();
                    let business_info = save
                        .sections
                        .iter()
                        .find(|s| s.tag == 0x40000)
                        .ok_or("missing saved business catalog")?
                        .payload;
                    if business_info.len() != 45 * 0x74 {
                        return Err("saved business catalog length".into());
                    }
                    let rows: Vec<[u8; 0x74]> = business_info.as_chunks::<0x74>().0.to_vec();
                    saved_business_catalog =
                        Some(crate::business_pool::BusinessCatalog::from_rows(
                            rows.try_into()
                                .map_err(|_| "saved business catalog length")?,
                        ));
                    save.buildings()?
                        .iter()
                        .map(|saved| {
                            saved_slots.push(saved.slot);
                            //4454a0 uses building ownership, not the business proprietor.
                            //48c799 saves runtime player+4, so runtime+150 is saved+14c.
                            let owner = saved.bytes[0x2d];
                            let character = if owner == 0 {
                                None
                            } else {
                                let player = players
                                    .get(usize::from(owner) - 1)
                                    .ok_or("saved building owner leaves player roster")?;
                                let character = u32::from_le_bytes(
                                    player.bytes[0x14c..0x150].try_into().unwrap(),
                                );
                                if character >= 10 {
                                    return Err(
                                        "saved owner character leaves original palette".into()
                                    );
                                }
                                Some(character)
                            };
                            saved_owner_characters.push(character);
                            // Same saved building+1c linkage used by housing::Topology;
                            // business+8 independently resolves back to this building.
                            let index =
                                i32::from_le_bytes(saved.bytes[0x1c..0x20].try_into().unwrap());
                            let business = if index == -1 {
                                None
                            } else {
                                let slot = usize::try_from(index)
                                    .map_err(|_| "negative saved business index")?;
                                let business =
                                    businesses.get(slot).ok_or("saved business leaves pool")?;
                                if usize::from(business.building_index()) != saved.slot {
                                    return Err("saved business/building linkage disagrees".into());
                                }
                                let proprietor = business.bytes[0xa];
                                let owner_character = if proprietor == 0 {
                                    None
                                } else {
                                    let player = players
                                        .get(usize::from(proprietor) - 1)
                                        .ok_or("saved business owner leaves player roster")?;
                                    let character = u32::from_le_bytes(
                                        player.bytes[0x14c..0x150].try_into().unwrap(),
                                    );
                                    if character >= 10 {
                                        return Err(
                                            "saved business owner character leaves palette".into(),
                                        );
                                    }
                                    Some(character)
                                };
                                Some(SavedBusinessInspection {
                                    slot,
                                    record: *business.bytes,
                                    owner_character,
                                    business_type: business.business_type(),
                                    // Original004616d0 uses the full name at row+4.
                                    name_text_id: {
                                        match business.business_type() {
                                            u32::MAX => 0x35e,
                                            kind @ 0..45 => {
                                                let at = kind as usize * 0x74 + 4;
                                                u32::from_le_bytes(
                                                    business_info[at..at + 4].try_into().unwrap(),
                                                )
                                            }
                                            _ => {
                                                return Err(
                                                    "saved business type leaves catalog".into()
                                                );
                                            }
                                        }
                                    },
                                    account: crate::economy::BusinessAccount::from_saved(business),
                                })
                            };
                            saved_businesses.push(business);
                            SceneBuilding::from_saved(saved, board, &file)
                        })
                        .collect::<Result<Vec<_>, _>>()?
                }
                Source::RuntimeBuildings {
                    records,
                    category_base,
                } => {
                    if !crate::building_pool::valid_storage(records) || category_base == 0 {
                        return Err("runtime scene requires initialized600-building arena".into());
                    }
                    saved_phase = request.phase;
                    crate::building_pool::indexed(records)
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r[0x3f] != 0)
                        .map(|(slot, record)| {
                            let word =
                                |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
                            if word(0) as usize != slot || word(0x170) == 0 {
                                return Err("runtime scene building identity/model binding".into());
                            }
                            let category_offset = word(0x40)
                                .checked_sub(category_base)
                                .ok_or("runtime scene category precedes arena")?;
                            if !category_offset.is_multiple_of(0x17c)
                                || category_offset / 0x17c >= 52
                            {
                                return Err("runtime scene category reference".into());
                            }
                            let category = (category_offset / 0x17c) as usize;
                            let entrance_count = word(0x220);
                            if entrance_count > 8 {
                                return Err("runtime scene entrance count".into());
                            }
                            let entrance = if entrance_count == 0 {
                                None
                            } else {
                                let p: [f32; 3] =
                                    std::array::from_fn(|i| f32::from_bits(word(0x224 + i * 4)));
                                if !p.into_iter().all(f32::is_finite) {
                                    return Err("runtime scene nonfinite entrance".into());
                                }
                                Some(p)
                            };
                            runtime_entrances.push(entrance);
                            runtime_slots.push(slot);
                            runtime_poses.push(BuildingPose::from_record(record)?);
                            // The native saved prefix is exactly the first0x40 live bytes.
                            // Reuse its field decoder without encoding a save or claiming saved provenance.
                            SceneBuilding::from_saved(
                                &crate::save::SavedBuilding {
                                    slot,
                                    category,
                                    bytes: record[..0x40].try_into().unwrap(),
                                },
                                board,
                                &file,
                            )
                        })
                        .collect::<Result<Vec<_>, String>>()?
                }
                Source::Map(text) => {
                    saved_phase = request.phase;
                    scene::parse_static_map(text)?
                        .into_iter()
                        .map(|spec| SceneBuilding::resolve(spec, board, &file))
                        .collect::<Result<Vec<_>, _>>()?
                }
                Source::Model { .. } | Source::Preview(_) => unreachable!(),
            };
            for (ordinal, mut building) in buildings.into_iter().enumerate() {
                let category = board
                    .blocks
                    .iter()
                    .find(|b| b.id == building.block_id)
                    .ok_or("building camera category missing")?;
                camera_entrances.push(if let Some(entrance) = runtime_entrances.get(ordinal) {
                    *entrance
                } else {
                    building
                        .entrance_positions(category.center)?
                        .first()
                        .copied()
                });
                inputs.push((
                    std::mem::take(&mut building.layers),
                    building.spec.variation,
                    Some(building),
                ));
            }
        }
    } else {
        match request.source {
            Source::Model {
                index,
                height,
                variation,
            } => {
                inputs.push((file.profile(index, height)?, variation, None));
            }
            Source::Preview(mut building) => {
                saved_phase = request.phase;
                camera_entrances.push(None);
                inputs.push((
                    std::mem::take(&mut building.layers),
                    building.spec.variation,
                    Some(building),
                ));
            }
            _ => unreachable!(),
        }
    }
    let suncolors = request
        .suncols
        .map(crate::lighting::SunColors::parse)
        .transpose()?;
    let light = if let Some(colors) = &suncolors {
        let phase = saved_phase.ok_or("lighting requires a scene phase")?;
        if phase >= 24 {
            return Err("lighting phase must be in 0..24".into());
        }
        Some(colors.sample(phase, 0)?)
    } else {
        None
    };
    let palette = light
        .as_ref()
        .map(|l| crate::lighting::Palette::new(l.diffuse, l.ambient, l.diffuse, 0, l.scale));
    let mut specular_batches = BTreeMap::<(usize, usize), Vec<[f32; 3]>>::new();
    let facade_material = light
        .as_ref()
        .and_then(|l| FacadeMaterial::select(l.diffuse, true, true));
    let mut facade_inputs = BTreeMap::<(usize, usize), Vec<([f32; 3], [f32; 2])>>::new();
    let building_count = if cached_buildings.is_some() {
        cached_building_count
    } else {
        inputs.len()
    };
    let city_structures = if let Some((_, setup)) = &cached_context {
        (*setup.city_structures).clone()
    } else if scene_mode {
        let board = Board::from_v14(&open_image(executable.unwrap(), game_data)?)?;
        crate::city_structures::buildings(&board, &file)?
    } else {
        Vec::new()
    };
    if cached_buildings.is_none() {
        inputs.extend(city_structures.iter().cloned().map(|building| {
            (
                building.layers.clone(),
                building.spec.variation,
                Some(building),
            )
        }));
    }
    // Texture family 0 is diagnostic white, 1 facade, 2 roof.
    let mut batches = BTreeMap::<(usize, usize), Vec<[f32; 8]>>::new();
    let mut descriptor_spans = Vec::<((usize, usize), DescriptorSpan)>::new();
    let mut runtime_spans = Vec::<RuntimeSpan>::new();
    let mut lighting_spans = Vec::<CityLightingSpan>::new();
    let mut fallback_texture = None;
    let mut railing_family = None;
    let mut landscape_family = None;
    let mut landscape_roof_family = None;
    let mut category_model_heights = BTreeMap::<usize, f32>::new();
    let mut inspection_buildings = Vec::new();
    if let Some(meshes) = cached_buildings {
        let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let mut shaded_colors: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for (ordinal, mesh) in meshes.into_iter().enumerate() {
            if mesh.has_landscape && materials.is_some() && landscape_family.is_none() {
                let (digests, setup) = cached_context.as_ref().unwrap();
                let cache = static_cache.as_deref_mut().unwrap();
                let textures =
                    cache.landscape_textures(digests.directory, &setup.index, archive.unwrap())?;
                landscape_family = Some(sets.len() + 1);
                sets.push(TextureFamily::Cached(Arc::clone(&textures)));
                landscape_roof_family = Some(sets.len() + 1);
                sets.push(TextureFamily::Cached(textures));
            }
            if mesh.has_railing && materials.is_some() && railing_family.is_none() {
                let (digests, setup) = cached_context.as_ref().unwrap();
                let cache = static_cache.as_deref_mut().unwrap();
                let textures =
                    cache.railing_textures(digests.directory, &setup.index, archive.unwrap())?;
                railing_family = Some(sets.len() + 1);
                sets.push(TextureFamily::Cached(textures));
            }
            if mesh.needs_fallback && materials.is_some() && fallback_texture.is_none() {
                let (digests, setup) = cached_context.as_ref().unwrap();
                let cache = static_cache.as_deref_mut().unwrap();
                fallback_texture = Some(cache.fallback_texture(
                    digests,
                    executable.unwrap(),
                    &setup.index,
                    archive.unwrap(),
                    1280,
                    game_data,
                )?);
            }
            let runtime_slot = runtime_slots.get(ordinal).copied();
            let pose = runtime_poses.get(ordinal).copied();
            let sun_dir = light
                .as_ref()
                .map(|l| pose.map_or(l.direction, |p| p.sunlight(l.direction)));
            for part in &mesh.parts {
                let key = match part.batch {
                    static_cache::BuildingPartBatch::Diagnostic => (0, 0),
                    static_cache::BuildingPartBatch::Facade(idx) => (1, idx),
                    static_cache::BuildingPartBatch::FacadeFallback => {
                        (1, fallback_texture.unwrap())
                    }
                    static_cache::BuildingPartBatch::LandscapeFacade(idx) => {
                        (landscape_family.unwrap(), idx)
                    }
                    static_cache::BuildingPartBatch::Roof(idx) => (2, idx),
                    static_cache::BuildingPartBatch::LandscapeRoof(idx) => {
                        (landscape_roof_family.unwrap(), idx)
                    }
                    static_cache::BuildingPartBatch::Railing(idx) => (railing_family.unwrap(), idx),
                    static_cache::BuildingPartBatch::Ground(idx) => (2, idx),
                };
                let batch = batches.entry(key).or_default();
                let start = batch.len();
                let count = part.local_positions.len();
                batch.reserve(count);
                if let (Some(palette), Some(sun)) = (&palette, sun_dir) {
                    shaded_colors.clear();
                    shaded_colors.reserve(part.unique_normals.len());
                    for &normal in &part.unique_normals {
                        let [diff, spec] = palette.shade_static(normal, sun)?;
                        shaded_colors.push((unpack(diff), unpack(spec)));
                    }
                    let specular = specular_batches.entry(key).or_default();
                    specular.reserve(count);
                    if let Some(p) = pose {
                        for ((&lp, &[u, v]), &nidx) in part
                            .local_positions
                            .iter()
                            .zip(&part.uvs)
                            .zip(&part.normal_indices)
                        {
                            let [x, y, z] = p.position(lp)?;
                            let (rgb, spec) = shaded_colors[nidx as usize];
                            batch.push([x, y, z, rgb[0], rgb[1], rgb[2], u, v]);
                            specular.push(spec);
                        }
                    } else {
                        let [cx, cz] = mesh.center;
                        for ((&lp, &[u, v]), &nidx) in part
                            .local_positions
                            .iter()
                            .zip(&part.uvs)
                            .zip(&part.normal_indices)
                        {
                            let (rgb, spec) = shaded_colors[nidx as usize];
                            batch.push([
                                lp[0] + cx,
                                lp[1] + 0.5,
                                cz - lp[2],
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                u,
                                v,
                            ]);
                            specular.push(spec);
                        }
                    }
                    if request.animated && count != 0 {
                        lighting_spans.push(CityLightingSpan {
                            key,
                            draw: usize::MAX,
                            start,
                            inputs: CityLightingInputs::Normals(Arc::clone(&part.expanded_normals)),
                            runtime: runtime_slot.map(|slot| (slot, runtime_poses[ordinal])),
                        });
                    }
                } else {
                    let [r, g, b] = part.diagnostic;
                    if let Some(p) = pose {
                        for (&lp, &[u, v]) in part.local_positions.iter().zip(&part.uvs) {
                            let [x, y, z] = p.position(lp)?;
                            batch.push([x, y, z, r, g, b, u, v]);
                        }
                    } else {
                        let [cx, cz] = mesh.center;
                        for (&lp, &[u, v]) in part.local_positions.iter().zip(&part.uvs) {
                            batch.push([lp[0] + cx, lp[1] + 0.5, cz - lp[2], r, g, b, u, v]);
                        }
                    }
                }
                if let Some(sec_uvs) = &part.secondary_uvs {
                    let fi = facade_inputs.entry(key).or_default();
                    fi.reserve(count);
                    for (&lp, &suv) in part.local_positions.iter().zip(sec_uvs) {
                        fi.push((lp, suv));
                    }
                }
                if let Some(slot) = runtime_slot
                    && count != 0
                {
                    runtime_spans.push(RuntimeSpan {
                        slot,
                        key,
                        draw: usize::MAX,
                        start,
                        positions: part.local_positions.clone(),
                        normals: if palette.is_some() {
                            part.expanded_normals.to_vec()
                        } else {
                            Vec::new()
                        },
                    });
                }
            }
            let current = category_model_heights.entry(mesh.block_id).or_insert(10.);
            if mesh.model_height > *current {
                *current = mesh.model_height;
            }
            if ordinal < building_count {
                inspection_buildings.push(InspectionBuilding {
                    category: mesh.block_id,
                    category_position: ordinal,
                    saved_slot: saved_slots.get(ordinal).copied(),
                    runtime_slot: runtime_slots.get(ordinal).copied(),
                    lot: mesh.lot,
                    height: mesh.height,
                    kind: mesh.kind,
                    quality: mesh.quality,
                    saved_business: saved_businesses.get_mut(ordinal).and_then(Option::take),
                    initialized_business: None,
                    initialized_apartment: None,
                    saved_owner_character: saved_owner_characters.get(ordinal).copied().flatten(),
                    camera_entrance: camera_entrances[ordinal],
                    bounds: mesh.bounds,
                    center: mesh.model_center,
                    radius: mesh.radius,
                    translation: [mesh.center[0], 0.5, mesh.center[1]],
                });
            }
        }
    } else {
        for (ordinal, (profile, variation, building)) in inputs.into_iter().enumerate() {
            let kind = building.as_ref().map_or(0, |b| b.spec.kind);
            let landscape = kind == 2;
            let layers = geometry::prepare_building(&profile, kind);
            if landscape && materials.is_some() && landscape_family.is_none() {
                let archive = archive.unwrap();
                if let (Some((digests, setup)), Some(cache)) =
                    (&cached_context, static_cache.as_deref_mut())
                {
                    let textures =
                        cache.landscape_textures(digests.directory, &setup.index, archive)?;
                    landscape_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Cached(Arc::clone(&textures)));
                    landscape_roof_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Cached(textures));
                } else {
                    let index = ArchiveIndex::parse(directory.unwrap(), archive.len() as u64)
                        .map_err(|error| error.to_string())?;
                    let entry = index
                        .find("gamedata2/landscapetextures/textures.gtd")
                        .ok_or("missing landscape texture collection")?;
                    let textures = TextureSet::parse(
                        &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                    )
                    .map_err(|error| error.to_string())?;
                    // Separate facade and roof batches even when they share an image:
                    // only the facade carries secondary UVs and its environment state.
                    landscape_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Borrowed(textures.clone()));
                    landscape_roof_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Borrowed(textures));
                }
            }
            if materials.is_some()
                && railing_family.is_none()
                && layers.iter().any(|layer| {
                    layer.flags == 1
                        && layer.kind & 0x60 == 0
                        && layer.points.windows(2).any(|edge| edge[0].edge > 0)
                })
            {
                let archive = archive.unwrap();
                if let (Some((digests, setup)), Some(cache)) =
                    (&cached_context, static_cache.as_deref_mut())
                {
                    let textures =
                        cache.railing_textures(digests.directory, &setup.index, archive)?;
                    railing_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Cached(textures));
                } else {
                    let index = ArchiveIndex::parse(directory.unwrap(), archive.len() as u64)
                        .map_err(|error| error.to_string())?;
                    let entry = index
                        .find("gamedata2/railingtextures/textures.gtd")
                        .ok_or("missing lower-wall texture collection")?;
                    railing_family = Some(sets.len() + 1);
                    sets.push(TextureFamily::Borrowed(
                        TextureSet::parse(
                            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                        )
                        .map_err(|error| error.to_string())?,
                    ));
                }
            }
            let selection = materials.map(|m| {
                if landscape {
                    crate::material::MaterialSelection::landscape(variation)
                } else {
                    m.select(variation)
                }
            });
            let base = selection.as_ref().and_then(|s| s.facade_base);
            if selection.is_some() && base.is_none() && fallback_texture.is_none() {
                if let (Some((digests, setup)), Some(cache)) =
                    (&cached_context, static_cache.as_deref_mut())
                {
                    fallback_texture = Some(cache.fallback_texture(
                        digests,
                        executable.unwrap(),
                        &setup.index,
                        archive.unwrap(),
                        1280,
                        game_data,
                    )?);
                } else {
                    let image = open_image(executable.unwrap(), game_data)?;
                    let bytes = archive.unwrap();
                    let index = ArchiveIndex::parse(directory.unwrap(), bytes.len() as u64)
                        .map_err(|e| e.to_string())?;
                    fallback_texture = Some(crate::scene_assets::initial_facade_fallback(
                        &image, &index, bytes, 1280,
                    )?);
                }
            }
            let place = |position| -> Result<[f32; 3], String> {
                if let Some(building) = &building {
                    let [x, y, z] = building.local_position(position);
                    if let Some(pose) = runtime_poses.get(ordinal) {
                        return pose.position([x, y, z]);
                    }
                    // 00488fa2 assigns this translation to the scene object.
                    // 00444ff0 forwards it to CPU matrix slots via 004e30a0.
                    // The indirect GPU vertex path is still under review.
                    // 00488faf clears object Y rotation after baking the mesh.
                    // Normal draw 004f1ec0 applies the remaining local-Z flip.
                    Ok([x + building.center[0], y + 0.5, building.center[1] - z])
                } else {
                    Ok(position)
                }
            };
            let winding = |triangle| {
                building
                    .as_ref()
                    .map_or(triangle, |b| b.local_triangle(triangle))
            };
            let mut emit = |positions: &[[f32; 3]],
                            uvs: &[[f32; 2]],
                            secondary_uvs: Option<&[[f32; 2]]>,
                            triangles: &[[u32; 3]],
                            key: (usize, usize),
                            diagnostic: [f32; 3]|
             -> Result<(), String> {
                let part = crate::mesh::RegisteredPart::new(positions, triangles)?;
                let runtime_slot = runtime_slots.get(ordinal).copied();
                let start = batches.get(&key).map_or(0, Vec::len);
                let mut source_positions = Vec::new();
                let mut source_normals = Vec::new();
                let colors = if let (Some(palette), Some(light)) = (&palette, &light) {
                    Some(
                        part.normals
                            .iter()
                            .map(|&normal| {
                                let normal =
                                    building.as_ref().map_or(normal, |b| b.local_normal(normal));
                                palette.shade_static(
                                    normal,
                                    runtime_poses.get(ordinal).map_or(light.direction, |pose| {
                                        pose.sunlight(light.direction)
                                    }),
                                )
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    )
                } else {
                    None
                };
                for triangle in &part.triangles {
                    for index in winding(*triangle) {
                        let index = index as usize;
                        let source = part.source_vertices[index];
                        if runtime_slot.is_some() {
                            let building =
                                building.as_ref().ok_or("runtime span has no building")?;
                            source_positions.push(building.local_position(positions[source]));
                        }
                        if colors.is_some() && (runtime_slot.is_some() || request.animated) {
                            source_normals.push(
                                building.as_ref().map_or(part.normals[index], |b| {
                                    b.local_normal(part.normals[index])
                                }),
                            );
                        }
                        if let Some(uvs) = secondary_uvs {
                            let position = building
                                .as_ref()
                                .map_or(positions[source], |b| b.local_position(positions[source]));
                            facade_inputs
                                .entry(key)
                                .or_default()
                                .push((position, uvs[source]));
                        }
                        let [x, y, z] = place(positions[source])?;
                        let [u, v] = uvs[source];
                        let rgb = |color: u32| {
                            [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
                        };
                        let [r, g, b] = if let Some(colors) = &colors {
                            specular_batches
                                .entry(key)
                                .or_default()
                                .push(rgb(colors[index][1]));
                            rgb(colors[index][0])
                        } else {
                            diagnostic
                        };
                        batches
                            .entry(key)
                            .or_default()
                            .push([x, y, z, r, g, b, u, v]);
                    }
                }
                if request.animated && !source_normals.is_empty() {
                    lighting_spans.push(CityLightingSpan {
                        key,
                        draw: usize::MAX,
                        start,
                        inputs: CityLightingInputs::Normals(Arc::from(source_normals.as_slice())),
                        runtime: runtime_slot.map(|slot| (slot, runtime_poses[ordinal])),
                    });
                }
                if let Some(slot) = runtime_slot
                    && !source_positions.is_empty()
                {
                    runtime_spans.push(RuntimeSpan {
                        slot,
                        key,
                        draw: usize::MAX,
                        start,
                        positions: source_positions,
                        normals: source_normals,
                    });
                }
                Ok(())
            };
            let facade = geometry::facade_vertices_with_seed(
                &layers,
                selection.as_ref().map_or(0, |s| s.random_state),
            );
            let positions: Vec<_> = facade.iter().map(|v| v.position).collect();
            let uvs: Vec<_> = facade.iter().map(|v| v.uv).collect();
            let secondary_uvs: Vec<_> = facade.iter().map(|v| v.secondary_uv).collect();
            let mut facade_parts = BTreeMap::<usize, Vec<[u32; 3]>>::new();
            for (quad, vertices) in facade.as_chunks::<4>().0.iter().enumerate() {
                let triangles = facade_parts
                    .entry(vertices[0].material_offset as usize)
                    .or_default();
                triangles.extend([[0, 1, 3], [0, 3, 2]].map(|t| t.map(|i| i + quad as u32 * 4)));
            }
            for (material, triangles) in facade_parts {
                let key = if landscape && let Some(family) = landscape_family {
                    (family, base.unwrap() + material % 16)
                } else if let Some(base) = base {
                    (1, base + material)
                } else if selection.is_some() {
                    (1, fallback_texture.unwrap())
                } else {
                    (0, 0)
                };
                emit(
                    &positions,
                    &uvs,
                    Some(&secondary_uvs),
                    &triangles,
                    key,
                    if selection.is_some() {
                        [1.; 3]
                    } else {
                        [0.66, 0.53, 0.36]
                    },
                )?;
            }
            let roof = roof::mesh_with_split_materials(&layers, landscape);
            for (triangles, pitched, secondary) in [
                (
                    &roof.triangles[..roof.secondary_triangle_count],
                    false,
                    true,
                ),
                (
                    &roof.triangles[roof.secondary_triangle_count..roof.pitched_triangle_start],
                    false,
                    false,
                ),
                (&roof.triangles[roof.pitched_triangle_start..], true, false),
            ] {
                let key = selection.as_ref().map_or((0, 0), |s| {
                    if landscape && !pitched {
                        (
                            landscape_roof_family.unwrap(),
                            if secondary {
                                crate::gameplay_values::render::LANDSCAPE_SECOND_ROOF
                            } else {
                                s.flat_roof
                            },
                        )
                    } else {
                        (2, if pitched { s.pitched_roof } else { s.flat_roof })
                    }
                });
                emit(
                    &roof.positions,
                    &roof.uvs,
                    None,
                    triangles,
                    key,
                    if selection.is_some() {
                        [1.; 3]
                    } else {
                        [0.38, 0.32, 0.29]
                    },
                )?;
            }
            let lower = geometry::lower_wall_mesh(
                &layers,
                railing_family.map_or(usize::MAX, |family| sets[family - 1].len()),
            );
            for (&material, triangles) in &lower.parts {
                emit(
                    &lower.positions,
                    &lower.uvs,
                    None,
                    triangles,
                    railing_family.map_or((0, 0), |family| (family, material)),
                    [1.; 3],
                )?;
            }
            if let Some(building) = &building {
                let ground = building.ground_mesh();
                emit(
                    &ground.positions,
                    &ground.uvs,
                    None,
                    &ground.triangles,
                    selection.as_ref().map_or((0, 0), |s| (2, s.ground)),
                    [0.7; 3],
                )?;
                let samples = positions
                    .iter()
                    .chain(&roof.positions)
                    .chain(&ground.positions)
                    .chain(&lower.positions)
                    .flat_map(|p| {
                        building
                            .local_position(*p)
                            .into_iter()
                            .flat_map(f32::to_le_bytes)
                    })
                    .collect::<Vec<_>>();
                let definition = crate::mesh::model_definition(&samples)?;
                // Manager+5c definition, upper-Y corner at+58 -> model+b4.
                let height = f32::from_le_bytes(definition[88..92].try_into().unwrap());
                let current = category_model_heights
                    .entry(building.block_id)
                    .or_insert(10.);
                if height > *current {
                    *current = height;
                }
                let value =
                    |i: usize| f32::from_le_bytes(definition[i * 4..i * 4 + 4].try_into().unwrap());
                if ordinal < building_count {
                    inspection_buildings.push(InspectionBuilding {
                        category: building.block_id,
                        category_position: ordinal,
                        saved_slot: saved_slots.get(ordinal).copied(),
                        runtime_slot: runtime_slots.get(ordinal).copied(),
                        lot: building.spec.lot,
                        height: building.spec.height,
                        kind: building.spec.kind,
                        quality: building.spec.quality,
                        saved_business: saved_businesses.get_mut(ordinal).and_then(Option::take),
                        initialized_business: None,
                        initialized_apartment: None,
                        saved_owner_character: saved_owner_characters
                            .get(ordinal)
                            .copied()
                            .flatten(),
                        camera_entrance: camera_entrances[ordinal],
                        bounds: std::array::from_fn(|i| std::array::from_fn(|j| value(i * 3 + j))),
                        center: [value(24), value(25), value(26)],
                        radius: value(28),
                        translation: [building.center[0], 0.5, building.center[1]],
                    });
                }
            }
        }
    }

    if scene_mode {
        if let (Some((digests, setup)), Some(cache)) =
            (&cached_context, static_cache.as_deref_mut())
        {
            static_cache::emit_cached_pavement_quads(
                &setup.block_pavement_quads,
                light.is_some(),
                &mut batches,
                &mut specular_batches,
                &mut descriptor_spans,
            );
            let archive = archive.unwrap();
            let cached = cache.scenery(
                digests,
                executable.unwrap(),
                &setup.index,
                archive,
                &setup.styled_board,
                style,
                1280,
                game_data,
            )?;
            let scenery_family_base = sets.len() + 1;
            for texture in &cached.textures {
                sets.push(TextureFamily::CachedSingle(texture.as_ref().map(|t| {
                    static_cache::CachedSceneryTexture {
                        width: t.width,
                        height: t.height,
                        header_flags: t.header_flags,
                        dedicated_mipmaps: t.dedicated_mipmaps,
                        rgba: Arc::clone(&t.rgba),
                    }
                })));
            }
            scenery_pages = SceneryPages::Cached(Arc::clone(&cached));
            for &(rel_family, page) in &cached.scenery_families {
                scenery_families.insert(scenery_family_base + rel_family, page);
            }
            for &rel_family in &cached.water_families {
                water_families.push(scenery_family_base + rel_family);
            }
            if request.suncols.is_some() {
                let meshes = cached.water_meshes.as_ref().map_err(Clone::clone)?;
                water_meshes.extend(meshes.iter().cloned());
            }
            for &rel_family in &cached.road_families {
                road_families.push(scenery_family_base + rel_family);
            }
            for &((rel_family, sub_key), kind) in &cached.furniture_families {
                furniture_families.insert((scenery_family_base + rel_family, sub_key), kind);
            }
            for ((rel_family, sub_key), entry) in &cached.furniture_batches {
                furniture_batches
                    .insert((scenery_family_base + *rel_family, *sub_key), entry.clone());
            }
            for ((rel_family, sub_key), entry) in &cached.signal_batches {
                signal_batches.insert((scenery_family_base + *rel_family, *sub_key), entry.clone());
            }
            for &(rel_family, sub_key) in &cached.station_detail_families {
                station_detail_families.insert((scenery_family_base + rel_family, sub_key));
            }
            for &((rel_family, sub_key), count, has_spec) in &cached.batch_vertex_counts {
                let key = (scenery_family_base + rel_family, sub_key);
                batches.entry(key).or_default().reserve(count);
                if has_spec && light.is_some() {
                    specular_batches.entry(key).or_default().reserve(count);
                }
            }
            let unpack =
                |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
            let mut unpacked_colors = Vec::new();
            for entry in &cached.entries {
                match entry {
                    static_cache::CachedSceneryEntry::UnlitPart {
                        relative_family,
                        sub_key,
                        positions_uvs,
                        kind,
                    } => {
                        let family = scenery_family_base + *relative_family;
                        let key = (family, *sub_key);
                        let batch = batches.entry(key).or_default();
                        let start = batch.len();
                        match *kind {
                            static_cache::CachedUnlitKind::Water => {
                                for p in positions_uvs {
                                    batch.push([p[0], p[1], p[2], 1., 1., 1., p[3], p[4]]);
                                }
                            }
                            static_cache::CachedUnlitKind::Tinted { tint, descriptor } => {
                                let rgb = unpack(tint);
                                for p in positions_uvs {
                                    batch.push([
                                        p[0], p[1], p[2], rgb[0], rgb[1], rgb[2], p[3], p[4],
                                    ]);
                                }
                                if light.is_some() {
                                    let specular = specular_batches.entry(key).or_default();
                                    specular.resize(specular.len() + positions_uvs.len(), [0.; 3]);
                                }
                                if let Some(descriptor) = descriptor {
                                    let end = batch.len();
                                    descriptor_spans.push((
                                        (family, 0),
                                        DescriptorSpan {
                                            descriptor,
                                            draw: usize::MAX,
                                            vertices: start..end,
                                            base_colour: tint,
                                        },
                                    ));
                                }
                                if request.animated && light.is_some() && !positions_uvs.is_empty()
                                {
                                    lighting_spans.push(CityLightingSpan {
                                        key,
                                        draw: usize::MAX,
                                        start,
                                        runtime: None,
                                        inputs: CityLightingInputs::Constant {
                                            color: tint,
                                            count: positions_uvs.len(),
                                        },
                                    });
                                }
                            }
                        }
                    }
                    static_cache::CachedSceneryEntry::LitInstance {
                        pose,
                        normals,
                        parts,
                    } => {
                        let lit = if let (Some(light), Some(palette)) = (&light, &palette) {
                            let sun = pose.sunlight(light.direction);
                            unpacked_colors.clear();
                            unpacked_colors.reserve(normals.len());
                            for &normal in normals.iter() {
                                let shaded = palette.shade_static(normal, sun)?;
                                unpacked_colors.push((unpack(shaded[0]), unpack(shaded[1])));
                            }
                            true
                        } else {
                            false
                        };
                        for part in parts {
                            let family = scenery_family_base + part.relative_family;
                            let key = (family, part.sub_key);
                            let batch = batches.entry(key).or_default();
                            let start = batch.len();
                            if lit {
                                let specular = specular_batches.entry(key).or_default();
                                for (p, &idx) in part.positions_uvs.iter().zip(&part.normal_indices)
                                {
                                    let (rgb, spec) = unpacked_colors[idx as usize];
                                    batch.push([
                                        p[0], p[1], p[2], rgb[0], rgb[1], rgb[2], p[3], p[4],
                                    ]);
                                    specular.push(spec);
                                }
                                if let Some((descriptor, tint)) = part.descriptor {
                                    let end = batch.len();
                                    descriptor_spans.push((
                                        (family, 0),
                                        DescriptorSpan {
                                            descriptor,
                                            draw: usize::MAX,
                                            vertices: start..end,
                                            base_colour: tint,
                                        },
                                    ));
                                }
                                if request.animated && !part.positions_uvs.is_empty() {
                                    lighting_spans.push(CityLightingSpan {
                                        key,
                                        draw: usize::MAX,
                                        start,
                                        runtime: None,
                                        inputs: if pose.yaw == 0. {
                                            CityLightingInputs::Normals(Arc::clone(
                                                &part.expanded_normals,
                                            ))
                                        } else {
                                            CityLightingInputs::OrientedNormals {
                                                normals: Arc::clone(&part.expanded_normals),
                                                pose: *pose,
                                            }
                                        },
                                    });
                                }
                            } else {
                                for p in &part.positions_uvs {
                                    batch.push([p[0], p[1], p[2], 1., 1., 1., p[3], p[4]]);
                                }
                                if let Some((descriptor, tint)) = part.descriptor {
                                    let end = batch.len();
                                    descriptor_spans.push((
                                        (family, 0),
                                        DescriptorSpan {
                                            descriptor,
                                            draw: usize::MAX,
                                            vertices: start..end,
                                            base_colour: tint,
                                        },
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        } else {
            let image = open_image(executable.unwrap(), game_data)?;
            let mut board = Board::from_v14(&image)?;
            if let Some(style) = style {
                style.apply_board(&mut board)?;
            }
            halo_instances = crate::light_halos::lamps(&board.blocks);
            // Fresh crossings start with mask 5 (0x44ab20); live sessions
            // replace it every road tick through `Scene::set_signal_lanes`.
            signal_posts = (
                crate::traffic_lights::posts(&board)?,
                board.fresh_crossing_lanes(),
            );
            // 0044a0a0 creates this quad; 0044faf0 places the owning scene
            // object at the block center. 004b8760/004b8870 exclude flag 1
            // objects and flag 2 ground. 00689624 is BuildingTextures index 1.
            // The strategic map shares the quad; without it the ground is omitted.
            if let Ok(quad) = image
                .game_data()?
                .get(crate::game_data::presentation::STRATEGIC_GEOMETRY)
            {
                for block in board.blocks.iter().filter(|b| b.flags & 3 == 0) {
                    // Hardware path 004b8760 copies the pavement object's color.
                    let rgb = [16, 8, 0]
                        .map(|shift| ((block.pavement_color >> shift) & 255) as f32 / 255.);
                    let start = batches.get(&(3, 1)).map_or(0, Vec::len);
                    descriptor_spans.push((
                        (3, 1),
                        DescriptorSpan {
                            descriptor: DescriptorId {
                                kind: 4,
                                id: block.id,
                            },
                            draw: usize::MAX,
                            vertices: start..start + 6,
                            base_colour: block.pavement_color,
                        },
                    ));
                    for index in [0usize, 1, 2, 0, 2, 3] {
                        let [x, y, z] = quad.positions[index];
                        let [u, v] = quad.uvs[index];
                        batches.entry((3, 1)).or_default().push([
                            block.center[0] + x,
                            y,
                            block.center[1] - z,
                            rgb[0],
                            rgb[1],
                            rgb[2],
                            u,
                            v,
                        ]);
                        if light.is_some() {
                            specular_batches.entry((3, 1)).or_default().push([0.; 3]);
                        }
                    }
                }
            }
            let archive = archive.unwrap();
            let directory = ArchiveIndex::parse(directory.unwrap(), archive.len() as u64)
                .map_err(|e| e.to_string())?;
            // Station factories reuse industrial textures first registered in
            // group 11, before the City Surround group (4c0240) is loaded.
            let scenery_records =
                crate::scene_assets::static_detail_textures(&image, &directory, archive, 1280)?;
            // #712: 0x4ffb42/0x4ff8a7 archive hits retain texels and alpha flags.
            let (pages, scenery_regions) =
                crate::scene_assets::cached_scenery_pages(&scenery_records)?;
            scenery_pages = SceneryPages::Owned(pages);
            let registered = |name: &str| {
                let key = name.rsplit('\\').next().unwrap();
                scenery_records.iter().position(|record| {
                    record.name.as_ref().is_some_and(|seen| {
                        seen.as_bytes()
                            .get(..key.len())
                            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
                    })
                })
            };
            // 004c0200 loads these ground meshes into 00685b08. 0044fe60
            // wraps them with zero translation/rotation and unit scale, and
            // both normal city render paths draw the resulting 0068ade8 list.
            for mesh_path in [
                ROADS_MESH,
                // 004bdc10 loads 00688b48; 0044faf0 instances it in 00688740.
                "gamedata2/NEW_building stuff/pavement.tm",
                "gamedata2/New_building stuff/airport_ground.tm",
                "gamedata2/New_building stuff/train_stations/pensyl_base.tm",
                "gamedata2/New_building stuff/train_stations/shortline_ground.tm",
                "gamedata2/New_building stuff/train_stations/bandO_ground.tm",
                // 004c0240 loads 0068a988; 0044ff2b..0044ff81 wraps it in
                // 00687748, drawn alongside 0068ade8 by normal 004b3870.
                "gamedata2/New_building stuff/townhall_hospital/split_park_ground.tm",
                // 004c0375..004c046d load the surrounding land and river banks
                // into 006871d0. 0044ff83 wraps them in 006885c0; both normal
                // rendering paths draw that list with the same default transform.
                "gamedata2/New_building stuff/surrounds/land&sea/left_land_beach.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/left_land_hills.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/left_land_mount.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/right_land_hill.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/right_land_beach.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/left_bank.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/right_bank1.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/right_bank2.tm",
                // Further members of the same 006871d0 -> 006885c0 list,
                // loaded at 004c0490..004c0617.
                "gamedata2/New_building stuff/townhall_hospital/split_park_walls.tm",
                "gamedata2/New_building stuff/townhall_hospital/split_towhall_part1.tm",
                "gamedata2/New_building stuff/townhall_hospital/split_towhall_part2.tm",
                "gamedata2/New_building stuff/townhall_hospital/split_towhall_part3.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/eastern_road1.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/eastern_road2.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/eastern_bridge.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/car_bridge.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/foot_bridge.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/suspension_bridge.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/museum.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/marina.tm",
                // Remaining 006885c0 scenery, loaded at 004c063a..004c09f7.
                "gamedata2/New_building stuff/airport_t1.tm",
                "gamedata2/New_building stuff/airport_t2.tm",
                "gamedata2/New_building stuff/airport_t3.tm",
                "gamedata2/New_building stuff/police.tm",
                "gamedata2/New_building stuff/school.tm",
                "gamedata2/New_building stuff/zoo.tm",
                "gamedata2/New_building stuff/university.tm",
                "gamedata2/New_building stuff/townhall_hospital/hospital.tm",
                "gamedata2/New_building stuff/train_stations/reading_rail.tm",
                "gamedata2/New_building stuff/train_stations/spilt_shortline_ground.tm",
                "gamedata2/New_building stuff/train_stations/spilt_shortline_rail.tm",
                "gamedata2/New_building stuff/train_stations/split_band0_rail.tm",
                "gamedata2/New_building stuff/train_stations/split_band0_platform.tm",
                "gamedata2/New_building stuff/train_stations/split_pensyl_rail.tm",
                "gamedata2/New_building stuff/train_stations/split_pensyl_platform.tm",
                "gamedata2/New_building stuff/stadium/stadium.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/museum_bank1.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/museum_bank2.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/pensyl_bank.tm",
                "gamedata2/New_building stuff/surrounds/river_bank/elec_bank.tm",
                "gamedata2/New_building stuff/train_stations/reading_tracks.tm",
                "gamedata2/New_building stuff/train_stations/pensyl_tracks.tm",
                "gamedata2/New_building stuff/train_stations/pensyl_tunnel.tm",
                "gamedata2/New_building stuff/train_stations/shortline_tracks.tm",
                "gamedata2/New_building stuff/train_stations/bando_tracks.tm",
                "gamedata2/New_building stuff/train_stations/bando_pillars.tm",
                "gamedata2/New_building stuff/train_stations/bando_tunnel.tm",
                "gamedata2/New_building stuff/bus_station.tm",
                // 004c5510 submits this first river/sea pair before the
                // animated water pass. It uses the recovered base-water blend.
                "gamedata2/New_building stuff/surrounds/land&sea/river.tm",
                "gamedata2/New_building stuff/surrounds/land&sea/sea.tm",
                crate::street_furniture::EARLY_LAMP,
                crate::street_furniture::LATE_LAMP,
                crate::street_furniture::BENCH,
                crate::street_furniture::SUBWAY,
                crate::street_furniture::PARKING,
                crate::traffic_lights::EARLY_POST,
                crate::traffic_lights::LATE_POST,
                // The park fences and Reading bridge girders (00686198).
                park_railings::PATH,
            ]
            .into_iter()
            .chain(station_details::paths())
            {
                let entry = directory
                    .find(mesh_path)
                    .ok_or_else(|| format!("missing original city mesh {mesh_path}"))?;
                let mesh = crate::mesh::CachedMesh::parse(
                    &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                )?;
                let positions = mesh.positions(0)?;
                // Original004ea510 transforms every indexed UV without clamping.
                // Small excursions sample the registered border; coordinates beyond
                // a page edge use state1's whole-page wrapping (not source wrapping).
                let registrations: Vec<_> = mesh
                    .texture_names
                    .iter()
                    .map(|name| registered(name))
                    .collect();
                let rectangles: Vec<_> = registrations
                    .iter()
                    .map(|entry| entry.map_or([1., 1., 0., 0.], |i| scenery_regions[i].uv))
                    .collect();
                let uvs = crate::scene_assets::scenery_mesh_uvs(&mesh, &rectangles)?;
                let first_family = sets.len() + 1;
                if mesh_path.ends_with("/river.tm") || mesh_path.ends_with("/sea.tm") {
                    water_families.extend(first_family..first_family + mesh.texture_names.len());
                    if request.suncols.is_some() {
                        if mesh.parts.len() != 1 {
                            return Err("unsupported multi-part water mesh".into());
                        }
                        let indices: Vec<_> =
                            mesh.parts[0].vertex_indices().map(|i| i as u16).collect();
                        water_meshes.push((positions.clone(), indices));
                    }
                }
                let folder = mesh_path.rsplit_once('/').unwrap().0;
                for (material, name) in mesh.texture_names.iter().enumerate() {
                    let path = format!("{folder}/{name}");
                    let entry = directory
                        .find(&path)
                        .or_else(|| directory.find(name))
                        .ok_or_else(|| format!("missing city texture {path}"))?;
                    sets.push(TextureFamily::Borrowed(
                        TextureSet::parse(
                            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                        )
                        .map_err(|e| e.to_string())?,
                    ));
                    if let Some(i) = registrations[material] {
                        scenery_families.insert(sets.len(), scenery_regions[i].page);
                    }
                }
                if mesh_path == ROADS_MESH {
                    // Each road texture owns a whole page, which 004b8d20 rewrites.
                    road_families = mesh
                        .parts
                        .iter()
                        .filter(|part| {
                            registrations
                                .get(usize::from(part.texture))
                                .copied()
                                .flatten()
                                .is_none_or(|i| scenery_regions[i].uv == [1., 1., 0., 0.])
                        })
                        .map(|part| first_family + usize::from(part.texture))
                        .collect();
                }
                use crate::street_furniture::{self, Kind, Pose};
                let detail_pose = station_details::pose(mesh_path);
                let kind = match mesh_path {
                    street_furniture::EARLY_LAMP => Some(Kind::EarlyLamp),
                    street_furniture::LATE_LAMP => Some(Kind::LateLamp),
                    street_furniture::BENCH => Some(Kind::Bench),
                    street_furniture::SUBWAY | street_furniture::PARKING => Some(Kind::Entrance),
                    crate::traffic_lights::EARLY_POST => Some(Kind::EarlySignal),
                    crate::traffic_lights::LATE_POST => Some(Kind::LateSignal),
                    _ => None,
                };
                let signal = matches!(kind, Some(Kind::EarlySignal | Kind::LateSignal));
                let distance_culled = kind.is_some_and(Kind::distance_culled);
                if let Some(kind) = kind.filter(|_| !signal && !distance_culled) {
                    for family in first_family..first_family + mesh.texture_names.len() {
                        furniture_families.insert((family, 0), kind);
                    }
                }
                let instances = if matches!(kind, Some(Kind::EarlyLamp | Kind::LateLamp)) {
                    street_furniture::lamps(&board.blocks)
                        .into_iter()
                        .map(|pose| (pose, 0xffffffff))
                        .collect::<Vec<_>>()
                } else if mesh_path == street_furniture::SUBWAY {
                    street_furniture::subways(&board.blocks)
                        .into_iter()
                        .map(|pose| (pose, 0xffffffff))
                        .collect()
                } else if matches!(kind, Some(Kind::EarlySignal | Kind::LateSignal)) {
                    crate::traffic_lights::posts(&board)?
                        .into_iter()
                        .map(|post| (post.mesh_pose(), 0xffffffff))
                        .collect()
                } else if mesh_path == street_furniture::PARKING {
                    street_furniture::parking(&board)?
                        .into_iter()
                        .map(|pose| (pose, 0xffffffff))
                        .collect()
                } else if kind == Some(Kind::Bench) {
                    let entry = directory
                        .find(street_furniture::BENCH_LOCATORS)
                        .ok_or("missing original bench locators")?;
                    let bytes = archive
                        .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                        .ok_or("bench locators outside archive")?;
                    street_furniture::benches(&crate::mesh::CachedMesh::parse(bytes)?)?
                        .into_iter()
                        .map(|pose| (pose, 0xffffffff))
                        .collect()
                } else if mesh_path.ends_with("/pavement.tm") {
                    board
                        .blocks
                        .iter()
                        .filter(|b| b.flags & 1 == 0)
                        .map(|b| {
                            (
                                Pose::identity([b.center[0], 0., b.center[1]]),
                                b.pavement_color,
                            )
                        })
                        .collect()
                } else if let Some(pose) = detail_pose {
                    vec![(pose, 0xffffffff)]
                } else {
                    vec![(Pose::identity([0.; 3]), 0xffffffff)]
                };
                let furniture_definition = (signal || distance_culled)
                    .then(|| mesh.model_definition())
                    .transpose()?;
                for (instance, (pose, tint)) in instances.into_iter().enumerate() {
                    let descriptor = if mesh_path.ends_with("/pavement.tm") {
                        board
                            .blocks
                            .iter()
                            .find(|b| pose.position == [b.center[0], 0., b.center[1]])
                            .map(|b| DescriptorId { kind: 4, id: b.id })
                    } else {
                        None
                    };
                    let transform = pose.transform();
                    let colors = if !water_families.contains(&first_family) {
                        if let (Some(light), Some(palette)) = (&light, &palette) {
                            Some(
                                mesh.normal_bytes
                                    .as_chunks::<12>()
                                    .0
                                    .iter()
                                    .map(|b| {
                                        let normal = std::array::from_fn(|i| {
                                            f32::from_le_bytes(
                                                b[i * 4..i * 4 + 4].try_into().unwrap(),
                                            )
                                        });
                                        palette.shade_static(normal, pose.sunlight(light.direction))
                                    })
                                    .collect::<Result<Vec<_>, _>>()?,
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    for part in &mesh.parts {
                        if usize::from(part.texture) >= mesh.texture_names.len() {
                            return Err("city mesh texture index out of bounds".into());
                        }
                        let family = first_family + usize::from(part.texture);
                        // Retain each distance-gated object's materials separately
                        // so its origin gate does not hide neighboring instances.
                        let key = (
                            family,
                            if signal || distance_culled {
                                instance + 1
                            } else {
                                0
                            },
                        );
                        if distance_culled {
                            let definition = furniture_definition
                                .as_ref()
                                .ok_or("furniture model bounds missing")?;
                            let kind = kind.ok_or("furniture kind missing")?;
                            furniture_families.insert(key, kind);
                            furniture_batches.insert(
                                key,
                                (
                                    kind,
                                    pose.position,
                                    InspectionObject::from_definition(0, definition, pose),
                                ),
                            );
                        }
                        if signal {
                            let definition = furniture_definition
                                .as_ref()
                                .ok_or("signal model bounds missing")?;
                            let signal_kind = kind.ok_or("signal era missing")?;
                            furniture_families.insert(key, signal_kind);
                            signal_batches.insert(
                                key,
                                (
                                    instance,
                                    signal_kind == Kind::LateSignal,
                                    InspectionObject::from_definition(0, definition, pose),
                                ),
                            );
                        }
                        if detail_pose.is_some() {
                            station_detail_families.insert((family, 0));
                        }
                        let start = batches.get(&key).map_or(0, Vec::len);
                        let mut source_normals = Vec::new();
                        for index in part.vertex_indices() {
                            let position = transform.position(positions[index]);
                            let [u, v] = uvs[index];
                            let unpack = |color: u32| {
                                [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
                            };
                            let rgb = if tint != 0xffffffff {
                                // 004f2580's constant-object-color branch bypasses normals.
                                if light.is_some() {
                                    specular_batches.entry(key).or_default().push([0.; 3]);
                                }
                                unpack(tint)
                            } else if let Some(colors) = &colors {
                                if request.animated {
                                    let at = index * 12;
                                    let bytes = mesh
                                        .normal_bytes
                                        .get(at..at + 12)
                                        .ok_or("retained scenery normal missing")?;
                                    source_normals.push(std::array::from_fn(|i| {
                                        f32::from_le_bytes(
                                            bytes[i * 4..i * 4 + 4].try_into().unwrap(),
                                        )
                                    }));
                                }
                                specular_batches
                                    .entry(key)
                                    .or_default()
                                    .push(unpack(colors[index][1]));
                                unpack(colors[index][0])
                            } else {
                                [1.; 3]
                            };
                            batches
                                .entry(key)
                                .or_default()
                                // Shared native object transform: static scenery
                                // uses identity, pavements use block centers, and
                                // furniture also retains its original yaw.
                                .push([
                                    position[0],
                                    position[1],
                                    position[2],
                                    rgb[0],
                                    rgb[1],
                                    rgb[2],
                                    u,
                                    v,
                                ]);
                        }
                        if let Some(descriptor) = descriptor {
                            descriptor_spans.push((
                                (family, 0),
                                DescriptorSpan {
                                    descriptor,
                                    draw: usize::MAX,
                                    vertices: start..batches.get(&(family, 0)).map_or(0, Vec::len),
                                    base_colour: tint,
                                },
                            ));
                        }
                        if request.animated && colors.is_some() {
                            let count = batches.get(&key).map_or(0, Vec::len) - start;
                            if count != 0 {
                                lighting_spans.push(CityLightingSpan {
                                    key,
                                    draw: usize::MAX,
                                    start,
                                    runtime: None,
                                    inputs: if tint != 0xffffffff {
                                        CityLightingInputs::Constant { color: tint, count }
                                    } else if pose.yaw == 0. {
                                        CityLightingInputs::Normals(Arc::from(source_normals))
                                    } else {
                                        CityLightingInputs::OrientedNormals {
                                            normals: Arc::from(source_normals),
                                            pose,
                                        }
                                    },
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    let mut vertex_count: usize = batches.values().map(Vec::len).sum();
    if vertex_count == 0 {
        return Err("scene has no surfaces".into());
    }
    let mut minimum = Vec3::splat(f32::INFINITY);
    let mut maximum = Vec3::splat(f32::NEG_INFINITY);
    for (&(family, _), vertices) in &batches {
        // Frame buildings and block ground; distant landscape still renders.
        if scene_mode
            && family > 3
            && Some(family) != landscape_family
            && Some(family) != landscape_roof_family
            && Some(family) != railing_family
        {
            continue;
        }
        for v in vertices {
            let p = Vec3::new(v[0], v[1], v[2]);
            minimum = minimum.min(p);
            maximum = maximum.max(p);
        }
    }
    let center = (minimum + maximum) * 0.5;
    let width = request.width;
    let height_pixels = request.height;
    // Diagnostic framing: fit every bounding-box corner into the perspective
    // frustum so the reconstructed city remains large enough to inspect.
    let direction = Vec3::new(1.1, 0.8, 1.25).normalize();
    let right = Vec3::Y.cross(direction).normalize();
    let up = direction.cross(right);
    let tangent = (45f32.to_radians() * 0.5).tan();
    let aspect = width as f32 / height_pixels as f32;
    let mut distance = 1f32;
    for x in [minimum.x, maximum.x] {
        for y in [minimum.y, maximum.y] {
            for z in [minimum.z, maximum.z] {
                let corner = Vec3::new(x, y, z) - center;
                let fit = (corner.dot(right).abs() / (tangent * aspect))
                    .max(corner.dot(up).abs() / tangent);
                distance = distance.max(corner.dot(direction) + fit);
            }
        }
    }
    let (camera_position, center) = request
        .camera
        .map(|c| (Vec3::from_array(c.eye), Vec3::from_array(c.target)))
        .unwrap_or((center + direction * distance * 1.05, center));
    let camera_up = request.camera.map_or([0., 1., 0.], |c| c.up);
    let fov = request.camera.map_or(45., |c| c.vertical_fov);
    // Projection uses the explicit camera owner's FOV; normal city owners
    // supply the original53 degrees. Camera-absent overview framing is diagnostic.
    let [near, far] = crate::camera::city_clip(camera_position.y)?;
    let projection = crate::camera::projection(
        fov,
        near,
        far,
        width as i32,
        height_pixels as i32,
        [0., 1., 0., 1.],
    )?;
    let view =
        crate::camera::view_with_up(camera_position.to_array(), center.to_array(), camera_up);
    let scene_view =
        crate::camera::scene_view_with_up(camera_position.to_array(), center.to_array(), camera_up);
    let mut facade_uvs: BTreeMap<_, Vec<_>> = facade_inputs
        .iter()
        .map(|(&key, inputs)| {
            (
                key,
                inputs
                    .iter()
                    .map(|&(position, uv)| {
                        facade_material.map_or(uv, |m| m.coordinates(&scene_view, position, uv))
                    })
                    .collect(),
            )
        })
        .collect();
    let camera = Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&view);
    let mut sky_vertices = Vec::new();
    let mut cloud_vertices = Vec::new();
    let mut star_vertices = Vec::new();
    let mut star_alpha = Vec::new();
    let mut celestial_pages: Vec<Arc<[u8]>> = Vec::new();
    let mut celestial_batches = Vec::new();
    let mut cloud_secondary_uvs = Vec::new();
    let mut cloud_alpha = Vec::new();
    let sky_direction = std::array::from_fn(|i| {
        (f64::from(center.to_array()[i]) - f64::from(camera_position.to_array()[i])) as f32
    });
    let sky_view = crate::camera::view_with_up([0.; 3], sky_direction, camera_up);
    let sky_camera = Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&sky_view);
    let mut fallback_family = None;
    let mut water_batches = Vec::new();
    if let Some(suncols) = request.suncols {
        let daylight = crate::water::Daylight::from_suncols(suncols)?;
        // This is a fresh capture at the selected phase boundary. The original
        // within-phase counter and animation timeline are not persisted here.
        let sun = daylight.sun_direction(saved_phase.unwrap(), 0);
        let upper = crate::sky::upper_view_angle(
            camera_position.to_array(),
            center.to_array(),
            camera_up,
            fov,
        )?;
        let strips = if request.animated {
            16
        } else {
            crate::sky::visible_strips(upper)?
        };
        if strips != 0 {
            let quads = crate::sky::celestial_quads(
                camera_position.to_array(),
                scene_view,
                daylight.phase_angle(saved_phase.unwrap(), 0),
                sun,
                light.as_ref().unwrap().diffuse,
            );
            if let (Some((digests, setup)), Some(cache)) =
                (&cached_context, static_cache.as_deref_mut())
            {
                let atlas = cache.font_panels_atlas(
                    digests,
                    executable.unwrap(),
                    &setup.index,
                    archive.unwrap(),
                    1280,
                    game_data,
                )?;
                celestial_pages = atlas.pages.clone();
                for quad in quads {
                    let billboard = atlas
                        .billboards
                        .get(quad.texture)
                        .ok_or("missing celestial registration")?;
                    let [su, sv, ou, ov] = billboard.uv_rect;
                    let vertices: Vec<_> = [0, 1, 2, 0, 2, 3]
                        .into_iter()
                        .map(|i| {
                            let [x, y, z] = quad.positions[i];
                            let [u, v] = quad.uv[i];
                            [
                                x,
                                y,
                                z,
                                ((quad.color >> 16) & 255) as f32 / 255.,
                                ((quad.color >> 8) & 255) as f32 / 255.,
                                (quad.color & 255) as f32 / 255.,
                                (f64::from(su) * f64::from(u) + f64::from(ou)) as f32,
                                (f64::from(sv) * f64::from(v) + f64::from(ov)) as f32,
                            ]
                        })
                        .collect();
                    celestial_batches.push((vertices, billboard.page));
                }
            } else {
                let archive = archive.unwrap();
                let index = ArchiveIndex::parse(directory.unwrap(), archive.len() as u64)
                    .map_err(|e| e.to_string())?;
                let panels = crate::panels::FontPanels::from_v14(
                    &open_image(executable.unwrap(), game_data)?,
                    &index,
                    archive,
                    1280,
                )?;
                // Include font, cursor and panel neighbors before page-wide mips.
                let atlas_inputs: Vec<_> = panels
                    .textures
                    .iter()
                    .map(|image| crate::atlas::Input {
                        width: image.width,
                        height: image.height,
                        group: 0,
                        padding: 1,
                    })
                    .collect();
                let mut layout = crate::atlas::Layout::default();
                let regions = layout.pack(&atlas_inputs)?;
                let mut raw_pages = Vec::with_capacity(layout.page_count());
                raw_pages.resize_with(layout.page_count(), || vec![0; 256 * 256 * 4]);
                let mut rectangles = vec![[0.; 4]; regions.len()];
                for i in crate::atlas::Layout::packing_order(&atlas_inputs) {
                    let region = regions[i];
                    // #712: FontPanels contains archived TT/GTD records.
                    let loaded = &panels.textures[i];
                    rectangles[i] = crate::texture::write_atlas_region(
                        loaded,
                        &mut raw_pages[region.page],
                        256,
                        region.origin,
                        1,
                    )?;
                }
                celestial_pages = raw_pages.into_iter().map(Arc::from).collect();
                for quad in quads {
                    let texture = panels
                        .billboards
                        .clone()
                        .nth(quad.texture)
                        .ok_or("missing celestial registration")?;
                    let &[su, sv, ou, ov] =
                        rectangles.get(texture).ok_or("missing celestial image")?;
                    let vertices: Vec<_> = [0, 1, 2, 0, 2, 3]
                        .into_iter()
                        .map(|i| {
                            let [x, y, z] = quad.positions[i];
                            let [u, v] = quad.uv[i];
                            [
                                x,
                                y,
                                z,
                                ((quad.color >> 16) & 255) as f32 / 255.,
                                ((quad.color >> 8) & 255) as f32 / 255.,
                                (quad.color & 255) as f32 / 255.,
                                (f64::from(su) * f64::from(u) + f64::from(ou)) as f32,
                                (f64::from(sv) * f64::from(v) + f64::from(ov)) as f32,
                            ]
                        })
                        .collect();
                    celestial_batches.push((vertices, regions[texture].page));
                }
            }
            let tables = static_cache::original_sky_tables();
            let sky = &tables.sky;
            let cloud_uvs = &tables.cloud_uvs;
            let colors = sky.colors(sun);
            let cloud_colors = sky.cloud_colors(sun);
            let strip_indices = &sky.indices[..strips * 384];
            sky_vertices.reserve(strip_indices.len());
            cloud_vertices.reserve(strip_indices.len());
            cloud_secondary_uvs.reserve(strip_indices.len());
            cloud_alpha.reserve(strip_indices.len());
            for &index in strip_indices {
                let i = usize::from(index);
                let [x, y, z] = sky.positions[i];
                let color = colors[i];
                let cloud = cloud_colors[i];
                cloud_alpha.push((cloud >> 24) as u8);
                let [u, v, s, t] = cloud_uvs[i];
                cloud_vertices.push([
                    x,
                    y,
                    z,
                    ((cloud >> 16) & 255) as f32 / 255.,
                    ((cloud >> 8) & 255) as f32 / 255.,
                    (cloud & 255) as f32 / 255.,
                    u,
                    v,
                ]);
                cloud_secondary_uvs.push([s, t]);

                sky_vertices.push([
                    x,
                    y,
                    z,
                    ((color >> 16) & 255) as f32 / 255.,
                    ((color >> 8) & 255) as f32 / 255.,
                    (color & 255) as f32 / 255.,
                    0.,
                    0.,
                ]);
            }
        }
        if strips != 0
            && (request.animated || light.as_ref().is_some_and(|l| l.diffuse & 255 < 127))
        {
            if let (Some((digests, _)), Some(cache)) =
                (&cached_context, static_cache.as_deref_mut())
            {
                let stars = cache.stars(digests, executable.unwrap(), game_data)?;
                star_vertices = stars.vertices.to_vec();
                star_alpha = stars.alpha.to_vec();
            } else {
                let image = open_image(executable.unwrap(), game_data)?;
                for star in crate::sky::stars(&image)? {
                    let [x, y, z] = star.position;
                    star_vertices.push([x, y, z, 1., 1., 1., 0., 0.]);
                    star_alpha.push((star.color >> 24) as u8);
                }
            }
        }
        diagnostics.push(format!(
            "Original sky: upper view angle {upper}, {strips} strips"
        ));

        let mut phase = crate::water::WaterPhase {
            previous_tick: u32::MAX,
            phase: 0.,
        };
        let family = sets.len() + 1;
        let archive = archive.unwrap();
        if let (Some((digests, setup)), Some(cache)) =
            (&cached_context, static_cache.as_deref_mut())
        {
            let textures = cache.water_textures(digests.directory, &setup.index, archive)?;
            sets.push(TextureFamily::Cached(textures));
        } else {
            let index = ArchiveIndex::parse(directory.unwrap(), archive.len() as u64)
                .map_err(|e| e.to_string())?;
            let entry = index
                .find("gamedata2/WaterTextures/textures.gtd")
                .ok_or("missing original water textures")?;
            sets.push(TextureFamily::Borrowed(
                TextureSet::parse(
                    &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                )
                .map_err(|e| e.to_string())?,
            ));
        }
        let batch = batches.entry((family, 0)).or_default();
        for (positions, indices) in &water_meshes {
            let samples = phase.fallback_vertices(positions, camera_position.to_array(), sun, 0);
            for &index in indices {
                let i = usize::from(index);
                let [x, y, z] = positions[i];
                let sample = samples[i];
                let rgb = [16, 8, 0].map(|shift| ((sample.color >> shift) & 255) as f32 / 255.);
                batch.push([x, y, -z, rgb[0], rgb[1], rgb[2], sample.uv[0], sample.uv[1]]);
            }
        }
        vertex_count += batch.len();
        // 004c5370 submits river then sea for each effect pass, after mode 9.
        let mut phases = Phases::fresh();
        for pass in [Pass::First, Pass::Quality] {
            let phase = match pass {
                Pass::First => &mut phases.first,
                Pass::Quality => &mut phases.quality,
            };
            let mut vertices = Vec::new();
            let mut secondary = Vec::new();
            let mut alpha = Vec::new();
            for (positions, indices) in &water_meshes {
                let samples = multitexture::vertices(
                    phase,
                    pass,
                    positions,
                    camera_position.to_array(),
                    sun,
                    0,
                )?;
                for &index in indices {
                    let i = usize::from(index);
                    let [x, y, z] = positions[i];
                    let sample = samples[i];
                    let rgb = [16, 8, 0].map(|shift| ((sample.color >> shift) & 255) as f32 / 255.);
                    vertices.push([x, y, -z, rgb[0], rgb[1], rgb[2], sample.uv[0], sample.uv[1]]);
                    secondary.push(sample.secondary_uv);
                    alpha.push((sample.color >> 24) as u8);
                }
            }
            vertex_count += vertices.len();
            water_batches.push((pass, vertices, secondary, alpha));
        }
        fallback_family = Some(family);
        diagnostics.push(format!(
            "Default water: modes 16/15, selected phase {}, phase-boundary sun {:?}, animation phase0",
            saved_phase.unwrap(),
            sun
        ));
    }
    // #712: every set above is parsed from archive TT/GTD payloads. Native
    // 0x4ffb42/0x4ff8a7 skip conversion and retain the stored flags and texels.
    // Row 0 is the state-7 daylight handle at 00689620 (004b7df8..004b7e21).
    let mut images = BTreeMap::<(usize, usize), Arc<[u8]>>::new();
    let mut own_image = |bytes: &[u8]| {
        images
            .entry((bytes.as_ptr() as usize, bytes.len()))
            .or_insert_with(|| Arc::from(bytes))
            .clone()
    };
    let white: Arc<[u8]> = Arc::from([255u8; 4]);
    let cached_daylight_secondary = sets.get(2).and_then(|set| set.get(0)).map(|t| FacadeImage {
        width: t.width,
        height: t.height,
        rgba: t.pixels.into_arc(&mut own_image),
    });
    let mut keyed_draws: Vec<(Option<(usize, usize)>, OwnedDraw)> =
        Vec::with_capacity(batches.len() + 8);
    if !sky_vertices.is_empty() {
        keyed_draws.push((
            None,
            OwnedDraw {
                light_keys: None,
                active_vertices: None,
                diffuse_alpha: None,
                view_projection: Some(sky_camera.to_cols_array()),
                vertices: sky_vertices,
                specular: None,
                mode: SurfaceMode::Sky,
                width: 1,
                height: 1,
                rgba: Arc::clone(&white),
                mipmaps: false,
                secondary: None,
            },
        ));
    }

    for ((family, index), vertices) in batches {
        let key = (family, index);
        let texture_index =
            if signal_batches.contains_key(&key) || furniture_batches.contains_key(&key) {
                0
            } else {
                index
            };
        let scenery_page = scenery_families.get(&family).map(|&i| scenery_pages.get(i));
        let family_texture = if scenery_page.is_none() && family != 0 {
            Some(
                sets[family - 1]
                    .get(texture_index)
                    .ok_or("material exceeds original texture collection")?,
            )
        } else {
            None
        };
        let (width, height, rgba, page_flags, dedicated_mips, family_header_flags) =
            if let Some((side, flags, pixels)) = scenery_page {
                (
                    side,
                    side,
                    pixels.into_arc(&mut own_image),
                    Some(flags),
                    false,
                    0,
                )
            } else if family == 0 {
                (1, 1, Arc::clone(&white), None, false, 0)
            } else {
                let texture = family_texture.unwrap();
                (
                    texture.width,
                    texture.height,
                    texture.pixels.into_arc(&mut own_image),
                    None,
                    texture.dedicated_mipmaps,
                    texture.header_flags,
                )
            };
        let secondary =
            if family == 1 || Some(family) == landscape_family && facade_uvs.contains_key(&key) {
                facade_material.map(|m| {
                    let uv = facade_uvs.remove(&key).unwrap();
                    if m.texture == 0 && m.camera_coordinates {
                        let texture = cached_daylight_secondary
                            .as_ref()
                            .expect("daylight facade requires cached BuildingTextures row 0");
                        OwnedSecondary {
                            uv,
                            diffuse_alpha: m.diffuse_alpha,
                            width: texture.width,
                            height: texture.height,
                            rgba: Arc::clone(&texture.rgba),
                            mipmaps: true,
                        }
                    } else {
                        let texture = sets[2]
                            .get(m.texture)
                            .expect("facade secondary texture missing");
                        OwnedSecondary {
                            uv,
                            diffuse_alpha: m.diffuse_alpha,
                            width: texture.width,
                            height: texture.height,
                            rgba: texture.pixels.into_arc(&mut own_image),
                            mipmaps: true,
                        }
                    }
                })
            } else {
                None
            };
        let facade_blend = secondary.is_some();
        let specular = specular_batches.remove(&key);
        let has_specular = specular.is_some();
        let mode = if Some(family) == railing_family {
            SurfaceMode::StaticCutout
        } else if fallback_family == Some(family) {
            SurfaceMode::WaterFallback
        } else if water_families.contains(&family) {
            SurfaceMode::WaterBase
        } else if facade_blend {
            SurfaceMode::FacadeBlend
        } else if has_specular {
            // Main facade (building+170) uses state 2 when the original
            // day/night multitexture materials are unavailable (004b7d90).
            // State 1 draws opaque pages first with blending disabled
            // (004f22d0/004f2160); other pages retain its alpha blend.
            if family == 1
                || family == 0
                || page_flags.map_or(family_header_flags, crate::texture::uploaded_page_flags)
                    & 0x8000
                    != 0
            {
                SurfaceMode::StaticOpaque
            } else {
                SurfaceMode::StaticLit
            }
        } else {
            SurfaceMode::Diagnostic
        };
        keyed_draws.push((
            Some(key),
            OwnedDraw {
                light_keys: None,
                active_vertices: (mode == SurfaceMode::WaterFallback).then_some(0),
                diffuse_alpha: None,
                view_projection: None,
                secondary,
                // 004c10f0 registers these square GTD images with dedicated-page flag1.
                mipmaps: (1..=3).contains(&family)
                    || Some(family) == landscape_family
                    || Some(family) == landscape_roof_family
                    || Some(family) == railing_family
                    || fallback_family == Some(family)
                    || page_flags.is_some()
                    || (family > 3 && !water_families.contains(&family) && dedicated_mips),
                specular,
                mode,
                vertices,
                width,
                height,
                rgba,
            },
        ));
    }
    if !cloud_vertices.is_empty() {
        // 004c10f0 registers BuildingTextures in order at689620.
        let first = sets[2].get(28).ok_or("missing primary cloud texture")?;
        let second = sets[2].get(27).ok_or("missing secondary cloud texture")?;
        keyed_draws.push((
            None,
            OwnedDraw {
                light_keys: None,
                active_vertices: None,
                view_projection: Some(sky_camera.to_cols_array()),
                vertices: cloud_vertices,
                specular: None,
                mode: SurfaceMode::Clouds,
                diffuse_alpha: Some(cloud_alpha),
                width: first.width,
                height: first.height,
                rgba: first.pixels.into_arc(&mut own_image),
                mipmaps: true,
                secondary: Some(OwnedSecondary {
                    uv: cloud_secondary_uvs,
                    diffuse_alpha: 127,
                    width: second.width,
                    height: second.height,
                    rgba: second.pixels.into_arc(&mut own_image),
                    mipmaps: true,
                }),
            },
        ));
    }
    if !star_vertices.is_empty() {
        keyed_draws.push((
            None,
            OwnedDraw {
                light_keys: None,
                active_vertices: None,
                diffuse_alpha: Some(star_alpha),
                view_projection: Some(sky_camera.to_cols_array()),
                vertices: star_vertices,
                specular: None,
                mode: SurfaceMode::Stars,
                width: 1,
                height: 1,
                rgba: Arc::clone(&white),
                mipmaps: false,
                secondary: None,
            },
        ));
    }
    for (vertices, page) in celestial_batches {
        keyed_draws.push((
            None,
            OwnedDraw {
                light_keys: None,
                active_vertices: None,
                view_projection: Some(projection),
                vertices,
                specular: None,
                diffuse_alpha: None,
                mode: SurfaceMode::Celestial,
                width: 256,
                height: 256,
                rgba: Arc::clone(&celestial_pages[page]),
                mipmaps: true,
                secondary: None,
            },
        ));
    }
    for (pass, vertices, uv, alpha) in water_batches {
        let (first_family, first_index, second_family, second_index, mode) = match pass {
            // Native 00685ba8 is WaterTextures[0]; 00689690/0068968c
            // are BuildingTextures[28]/[27], also used by the cloud material.
            Pass::First => (
                fallback_family.unwrap() - 1,
                0,
                fallback_family.unwrap() - 1,
                0,
                SurfaceMode::WaterFirst,
            ),
            Pass::Quality => (2, 28, 2, 27, SurfaceMode::WaterQuality),
        };
        let first = sets[first_family]
            .get(first_index)
            .ok_or("missing water first texture")?;
        let second = sets[second_family]
            .get(second_index)
            .ok_or("missing water secondary texture")?;
        keyed_draws.push((
            None,
            OwnedDraw {
                light_keys: None,
                active_vertices: None,
                view_projection: None,
                vertices,
                specular: None,
                diffuse_alpha: Some(alpha),
                mode,
                width: first.width,
                height: first.height,
                rgba: first.pixels.into_arc(&mut own_image),
                mipmaps: true,
                secondary: Some(OwnedSecondary {
                    uv,
                    diffuse_alpha: 255,
                    width: second.width,
                    height: second.height,
                    rgba: second.pixels.into_arc(&mut own_image),
                    mipmaps: true,
                }),
            },
        ));
    }
    // Normal view004b3870 submits sky, then water, then city scenery.
    keyed_draws.sort_by_key(|(_, draw)| match draw.mode {
        SurfaceMode::Sky => 0,
        SurfaceMode::Clouds => 1,
        SurfaceMode::Stars => 2,
        SurfaceMode::Celestial => 3,
        SurfaceMode::WaterBase => 4,
        SurfaceMode::WaterFallback | SurfaceMode::WaterFirst => 5,
        SurfaceMode::WaterQuality => 6,
        SurfaceMode::Diagnostic | SurfaceMode::StaticOpaque => 7,
        SurfaceMode::StaticLit | SurfaceMode::StaticCutout | SurfaceMode::LandlordMedallion => 8,
        SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque => 9,
        SurfaceMode::TreeFoliage => 10,
        SurfaceMode::ResultParticles
        | SurfaceMode::ResultFireworks
        | SurfaceMode::LightHalos
        | SurfaceMode::LightPoolVolume
        | SurfaceMode::LightPoolGlow
        | SurfaceMode::ChimneySmoke => 10,
        SurfaceMode::Overlay | SurfaceMode::UiDepth => 10,
    });
    let draw_by_key: HashMap<(usize, usize), usize> = keyed_draws
        .iter()
        .enumerate()
        .filter_map(|(i, (key, _))| key.map(|key| (key, i)))
        .collect();
    // Reproduce the original FOGTABLE + WFOG device path. Camera pose remains
    // diagnostic; colors/distances come from the original SUNCOLS update.
    let fog = light.as_ref().map(|l| {
        let [start, end] = l.fog.distances();
        crate::render::EyeFog {
            color: l.fog.color,
            start,
            end,
        }
    });
    let animation = if request.animated {
        let facades: Vec<_> = keyed_draws
            .iter()
            .enumerate()
            .filter_map(|(draw_index, (key, draw))| {
                if draw.mode != SurfaceMode::FacadeBlend {
                    return None;
                }
                (*key)
                    .and_then(|key| facade_inputs.remove(&key))
                    .map(|inputs| (draw_index, inputs))
            })
            .collect();
        // Both are real BuildingTextures owners, with the same representations
        // as initial submission: cached row 0, loader-converted row 26.
        let facade_images = if facades.is_empty() {
            None
        } else {
            let day = cached_daylight_secondary.ok_or("retained day facade image missing")?;
            let night = sets
                .get(2)
                .and_then(|set| set.get(26))
                .ok_or("retained night facade image missing")?;
            let night = FacadeImage {
                width: night.width,
                height: night.height,
                rgba: night.pixels.into_arc(&mut own_image),
            };
            Some([day, night])
        };
        for span in &mut lighting_spans {
            span.draw = *draw_by_key
                .get(&span.key)
                .ok_or("retained lighting draw missing")?;
        }
        let sky = if let Some(bytes) = request.suncols {
            let daylight = crate::water::Daylight::from_suncols(bytes)?;
            let phase = saved_phase.unwrap();
            Some((
                daylight.sun_direction(phase, 0),
                daylight.phase_angle(phase, 0),
                light.as_ref().unwrap().diffuse,
            ))
        } else {
            None
        };
        let clouds = keyed_draws
            .iter()
            .enumerate()
            .find(|(_, (_, draw))| draw.mode == SurfaceMode::Clouds)
            .map(|(index, (_, draw))| {
                let secondary = draw.secondary.as_ref().unwrap();
                let coordinates = draw
                    .vertices
                    .iter()
                    .zip(secondary.uv.iter())
                    .map(|(vertex, uv)| [vertex[6], vertex[7], uv[0], uv[1]])
                    .collect();
                (index, crate::sky::CloudMotion::default(), coordinates)
            });
        Some(Animation {
            effects_enabled: true,
            draw_distance_scale: 1.,
            original_fog: fog,
            fog_enabled: true,
            width,
            height: height_pixels,
            facades,
            facade_material,
            facade_uv_stamp: None,
            facade_images,
            lighting: lighting_spans,
            light_table: LightKeyTable::new(),
            water_meshes,
            multitexture: Phases::fresh(),
            camera: camera_position.to_array(),
            environment_tick: 0,
            water: crate::water::WaterPhase {
                previous_tick: u32::MAX,
                phase: 0.,
            },
            sky,
            suncolors: suncolors.map(Arc::new),
            daylight_time: saved_phase.map(|phase| (phase, 0)),
            clouds,
        })
    } else {
        None
    };
    let ground_colors = match (&palette, &light) {
        (Some(palette), Some(light)) => palette.shade_static([0., 1., 0.], light.direction)?,
        _ => [0xffffffff, 0xff000000],
    };
    let runtime_patches = if runtime_spans.is_empty() {
        None
    } else {
        for span in &mut runtime_spans {
            span.draw = *draw_by_key
                .get(&span.key)
                .ok_or("runtime material draw missing")?;
        }
        Some(RuntimePatches {
            spans: runtime_spans,
            sunlight: light.as_ref().map_or([0.; 3], |sample| sample.direction),
            palette: palette.clone(),
        })
    };
    let street_furniture = furniture_families
        .into_iter()
        .map(|(key, kind)| {
            let index = *draw_by_key
                .get(&key)
                .ok_or("street furniture draw missing")?;
            Ok((kind, index))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let signal_meshes = signal_batches
        .into_iter()
        .map(|(key, (post, late, bounds))| {
            let draw = *draw_by_key
                .get(&key)
                .ok_or("signal material draw missing")?;
            Ok(crate::light_halos::SignalMesh {
                draw,
                post,
                late,
                bounds,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let furniture_meshes = furniture_batches
        .into_iter()
        .map(|(key, (kind, origin, bounds))| {
            let draw = *draw_by_key
                .get(&key)
                .ok_or("furniture material draw missing")?;
            Ok(crate::light_halos::FurnitureMesh {
                draw,
                kind,
                origin,
                bounds,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let station_details = station_detail_families
        .into_iter()
        .map(|key| {
            draw_by_key
                .get(&key)
                .copied()
                .ok_or_else(|| "station detail draw missing".to_owned())
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut road_pages = road_page_families(&road_families, &scenery_families)
        .into_iter()
        .map(|families| {
            families
                .into_iter()
                .filter_map(|family| draw_by_key.get(&(family, 0)).copied())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    road_pages.retain(|draws| !draws.is_empty());
    let descriptor_spans = descriptor_spans
        .into_iter()
        .map(|(key, mut span)| {
            span.draw = *draw_by_key
                .get(&key)
                .ok_or("descriptor material draw missing")?;
            Ok(span)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let draws: Vec<OwnedDraw> = keyed_draws.into_iter().map(|(_, draw)| draw).collect();
    let mut scene = Scene {
        draws,
        descriptor_spans,
        camera: camera.to_cols_array(),
        fog,
        building_count,
        city_structures,
        category_model_heights,
        inspection_buildings,
        saved_category_owners,
        saved_business_catalog,
        saved_commodity_rows,
        saved_players,
        vertex_count,
        diagnostics,
        animation,
        runtime_patches,
        ground_colors,
        street_furniture,
        street_furniture_era,
        street_furniture_detail: 2,
        world_size: [width as f32, height_pixels as f32],
        halos: None,
        station_details,
        road_pages,
        road_era: None,
    };
    if scene_mode && let Some(original) = request.original {
        let camera_sample = crate::flyby::CameraSample {
            eye: camera_position.to_array(),
            target: center.to_array(),
            up: camera_up,
            vertical_fov: fov,
        };
        let night_threshold = light.as_ref().map_or(255, |l| l.night_threshold);
        let mut layer =
            if let (Some((digests, setup)), Some(cache)) = (&cached_context, static_cache) {
                let halo_assets = cache.halos(
                    digests,
                    original.executable,
                    &setup.index,
                    original.archive,
                    &setup.styled_board,
                    game_data,
                )?;
                crate::light_halos::Layer::from_cached(
                    &halo_assets,
                    &mut scene.draws,
                    night_threshold,
                    camera_sample,
                    [width, height_pixels],
                )
            } else {
                crate::light_halos::Layer::load(
                    original,
                    halo_instances,
                    signal_posts,
                    &mut scene.draws,
                    night_threshold,
                    camera_sample,
                    [width, height_pixels],
                    game_data,
                )?
            };
        layer.signal_meshes = signal_meshes;
        layer.furniture_meshes = furniture_meshes;
        layer.fill(&mut scene.draws)?;
        scene.halos = Some(layer);
    }
    if let (Some(state), Some(palette), Some(light)) = (&mut scene.animation, &palette, &light) {
        validate_lighting_spans(&scene.draws, &state.lighting)?;
        state
            .light_table
            .ensure_synced(&mut scene.draws, &state.lighting)?;
        state
            .light_table
            .evaluate(palette, light.direction, state.camera)?;
    }
    scene.apply_street_furniture_options(street_furniture_era, 2)?;
    scene.set_station_detail_level(2)?;
    Ok(scene)
}

type FacadeInputs = Vec<([f32; 3], [f32; 2])>;

// Only the assembler's ordinary normal/constant producers opt into this list.
// Precolored and other pipeline owners keep their own colors and are not inferred
// from a draw's mode, which may combine several objects in one material batch.
#[derive(Clone)]
enum CityLightingInputs {
    Normals(Arc<[[f32; 3]]>),
    OrientedNormals {
        normals: Arc<[[f32; 3]]>,
        pose: crate::street_furniture::Pose,
    },
    Constant {
        color: u32,
        count: usize,
    },
    ModelNormals {
        normals: Arc<[[f32; 3]]>,
        matrix: [[f32; 3]; 4],
        view_specular: bool,
    },
}
/// Normals of a generated appearance surface, in its descriptor's model space.
pub struct DetailLighting {
    pub draw: usize,
    pub normals: Vec<[f32; 3]>,
    pub pose: crate::street_furniture::Pose,
}
impl DetailLighting {
    fn into_span(self) -> CityLightingSpan {
        CityLightingSpan {
            key: (0, 0),
            draw: self.draw,
            start: 0,
            inputs: CityLightingInputs::OrientedNormals {
                normals: Arc::from(self.normals),
                pose: self.pose,
            },
            runtime: None,
        }
    }
}

/// Model-space inputs retained for a static detail or scaffold material span.
pub struct ModelDetailLighting {
    pub draw: usize,
    pub start: usize,
    pub normals: Vec<[f32; 3]>,
    pub matrix: [[f32; 3]; 4],
    pub view_specular: bool,
}

impl ModelDetailLighting {
    fn into_span(self) -> CityLightingSpan {
        CityLightingSpan {
            key: (0, 0),
            draw: self.draw,
            start: self.start,
            inputs: CityLightingInputs::ModelNormals {
                normals: self.normals.into(),
                matrix: self.matrix,
                view_specular: self.view_specular,
            },
            runtime: None,
        }
    }
}

#[derive(Clone)]
struct CityLightingSpan {
    key: (usize, usize),
    draw: usize,
    start: usize,
    inputs: CityLightingInputs,
    runtime: Option<(usize, BuildingPose)>,
}
#[derive(Clone)]
struct FacadeImage {
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
}

fn model_light_direction(matrix: &[[f32; 3]; 4], direction: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        (f64::from(direction[2]) * f64::from(matrix[i][2])
            + (f64::from(direction[1]) * f64::from(matrix[i][1])
                + f64::from(direction[0]) * f64::from(matrix[i][0]))) as f32
    })
}

/// A span's computed colours, held until every span has been validated.
#[cfg(test)]
enum Shading {
    Colors(Vec<[u32; 2]>),
    /// Indices into `ramp_indices` for vertices lit through the static ramp.
    Ramp(std::ops::Range<usize>),
}

/// Deduplicated sun-transform and shading-mode key for a group of lit normals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LightGroupKey {
    /// Plain world normals (no transform, or unit runtime building scale),
    /// shaded with `Palette::shade_static` / `StaticRamp`.
    Plain,
    /// Non-unit runtime building scale (`f32::to_bits`), shaded with `StaticRamp`.
    Scale([u32; 3]),
    /// Oriented street furniture / detail yaw (`f32::to_bits`), shaded with `StaticRamp`.
    Yaw(u32),
    /// Static model detail 3x3 rows (`f32::to_bits`), shaded with `Palette::shade_static_detail`.
    ModelDetail([[u32; 3]; 3]),
    /// View-specular model detail 4x3 matrix (`f32::to_bits`), shaded with `Palette::shade_specular`.
    ModelSpecular([[u32; 3]; 4]),
}

#[derive(Clone)]
struct LightGroup {
    key: LightGroupKey,
    normals: Vec<[f32; 3]>,
    /// 1-based indices into `LightKeyTable::entries` for each normal above.
    slots: Vec<u32>,
}

/// Append-only deduplicated lighting table for animated city draws.
///
/// Entry `0` is reserved as the unused sentinel (vertex `light_key == 0` uses
/// direct vertex colours). Entries `1..entries.len()` hold exact CPU-shaded
/// `[diffuse_rgb, specular_rgb]` pairs, bit-identical to `relight_city`.
#[derive(Clone)]
struct LightKeyTable {
    lookup: HashMap<(LightGroupKey, [u32; 3]), u32>,
    group_index: HashMap<LightGroupKey, usize>,
    groups: Vec<LightGroup>,
    entries: Vec<crate::render::LightTableEntry>,
    synced_spans: usize,
    dirty: bool,
    generation: u64,
}

impl LightKeyTable {
    fn new() -> Self {
        Self {
            lookup: HashMap::new(),
            group_index: HashMap::new(),
            groups: Vec::new(),
            entries: vec![[[0.; 3]; 2]],
            synced_spans: 0,
            dirty: false,
            generation: 0,
        }
    }

    fn has_view_specular(&self) -> bool {
        self.groups
            .iter()
            .any(|group| matches!(group.key, LightGroupKey::ModelSpecular(_)))
    }

    fn intern_key(&mut self, group_key: LightGroupKey, normal: [f32; 3]) -> (u32, bool) {
        let normal_bits = normal.map(f32::to_bits);
        if let Some(&slot) = self.lookup.get(&(group_key, normal_bits)) {
            return (slot, false);
        }
        let slot = u32::try_from(self.entries.len()).expect("light-key table exceeds u32");
        self.entries.push([[0.; 3]; 2]);
        self.lookup.insert((group_key, normal_bits), slot);
        let group = match self.group_index.get(&group_key).copied() {
            Some(index) => &mut self.groups[index],
            None => {
                let index = self.groups.len();
                self.group_index.insert(group_key, index);
                self.groups.push(LightGroup {
                    key: group_key,
                    normals: Vec::new(),
                    slots: Vec::new(),
                });
                &mut self.groups[index]
            }
        };
        group.normals.push(normal);
        group.slots.push(slot);
        self.dirty = true;
        (slot, true)
    }

    fn intern_span(&mut self, draws: &mut [OwnedDraw], span: &CityLightingSpan) {
        let Some((group_key, normals)) = span_light_group(span) else {
            return;
        };
        let draw = &mut draws[span.draw];
        let keys = draw
            .light_keys
            .get_or_insert_with(|| vec![0u32; draw.vertices.len()]);
        if keys.len() < draw.vertices.len() {
            keys.resize(draw.vertices.len(), 0);
        }
        for (offset, &normal) in normals.iter().enumerate() {
            let (slot, _) = self.intern_key(group_key, normal);
            keys[span.start + offset] = slot;
        }
    }

    fn ensure_synced(
        &mut self,
        draws: &mut [OwnedDraw],
        spans: &[CityLightingSpan],
    ) -> Result<(), String> {
        if self.synced_spans == spans.len() {
            return Ok(());
        }
        if self.synced_spans > spans.len() {
            *self = Self::new();
            for draw in draws.iter_mut() {
                draw.light_keys = None;
            }
        }
        for span in &spans[self.synced_spans..] {
            self.intern_span(draws, span);
        }
        self.synced_spans = spans.len();
        Ok(())
    }

    /// Validate, shade, intern and write both `light_keys` and vertex colours
    /// for newly appended spans atomically.
    fn intern_and_shade_spans(
        &mut self,
        draws: &mut [OwnedDraw],
        spans: &[CityLightingSpan],
        palette: &crate::lighting::Palette,
        sun: [f32; 3],
        eye: [f32; 3],
    ) -> Result<(), String> {
        validate_lighting_spans(draws, spans)?;
        let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let ramp = palette.static_ramp();
        let mut ramp_indices = Vec::<u8>::new();
        let mut shaded = Vec::with_capacity(spans.len());
        for span in spans {
            let Some((group_key, normals)) = span_light_group(span) else {
                shaded.push(Vec::new());
                continue;
            };
            let colors = shade_group_normals(
                group_key,
                normals,
                palette,
                &ramp,
                &mut ramp_indices,
                sun,
                eye,
                unpack,
            )?;
            shaded.push(colors);
        }
        let mut changed = false;
        for (span, colors) in spans.iter().zip(shaded) {
            let Some((group_key, normals)) = span_light_group(span) else {
                continue;
            };
            let draw = &mut draws[span.draw];
            let keys = draw
                .light_keys
                .get_or_insert_with(|| vec![0u32; draw.vertices.len()]);
            if keys.len() < draw.vertices.len() {
                keys.resize(draw.vertices.len(), 0);
            }
            let specular = draw.specular.as_mut().unwrap();
            for (offset, (&normal, entry)) in normals.iter().zip(colors).enumerate() {
                let (slot, added) = self.intern_key(group_key, normal);
                if added || entry_bits(&self.entries[slot as usize]) != entry_bits(&entry) {
                    self.entries[slot as usize] = entry;
                    changed = true;
                }
                let index = span.start + offset;
                keys[index] = slot;
                draw.vertices[index][3..6].copy_from_slice(&entry[0]);
                specular[index] = entry[1];
            }
        }
        if changed {
            self.dirty = false;
            self.generation = self.generation.wrapping_add(1).max(1);
        }
        Ok(())
    }

    fn evaluate(
        &mut self,
        palette: &crate::lighting::Palette,
        sun: [f32; 3],
        eye: [f32; 3],
    ) -> Result<bool, String> {
        if self.entries.len() <= 1 {
            self.dirty = false;
            return Ok(false);
        }
        let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let ramp = palette.static_ramp();
        let mut ramp_indices = Vec::<u8>::new();
        let mut next = vec![[[0.; 3]; 2]; self.entries.len()];
        for group in &self.groups {
            evaluate_group(
                group,
                palette,
                &ramp,
                &mut ramp_indices,
                sun,
                eye,
                unpack,
                &mut next,
            )?;
        }
        let moved = self.dirty
            || self.generation == 0
            || self
                .entries
                .iter()
                .zip(&next)
                .any(|(a, b)| entry_bits(a) != entry_bits(b));
        if moved {
            self.entries = next;
            self.dirty = false;
            self.generation = self.generation.wrapping_add(1).max(1);
        }
        Ok(moved)
    }

    fn evaluate_view_specular(
        &mut self,
        palette: &crate::lighting::Palette,
        sun: [f32; 3],
        eye: [f32; 3],
    ) -> Result<bool, String> {
        if !self.has_view_specular() {
            return Ok(false);
        }
        let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let mut updates = Vec::new();
        for group in &self.groups {
            let LightGroupKey::ModelSpecular(matrix_bits) = group.key else {
                continue;
            };
            let matrix = matrix_bits.map(|row| row.map(f32::from_bits));
            let direction = model_light_direction(&matrix, sun);
            let eye_dir = crate::lighting::eye_direction(eye, matrix[3])?;
            let half = crate::lighting::specular_half_vector(
                direction,
                model_light_direction(&matrix, eye_dir),
            );
            for (&normal, &slot) in group.normals.iter().zip(&group.slots) {
                let [diffuse, shine] = palette.shade_specular(normal, direction, half)?;
                updates.push((slot, [unpack(diffuse), unpack(shine)]));
            }
        }
        let mut moved = self.dirty || self.generation == 0;
        for (slot, entry) in updates {
            let current = &mut self.entries[slot as usize];
            if entry_bits(current) != entry_bits(&entry) {
                *current = entry;
                moved = true;
            }
        }
        if moved {
            self.dirty = false;
            self.generation = self.generation.wrapping_add(1).max(1);
        }
        Ok(moved)
    }
}

fn entry_bits(entry: &crate::render::LightTableEntry) -> [[u32; 3]; 2] {
    [entry[0].map(f32::to_bits), entry[1].map(f32::to_bits)]
}

fn span_light_group(span: &CityLightingSpan) -> Option<(LightGroupKey, &[[f32; 3]])> {
    const UNIT_SCALE_BITS: [u32; 3] = [1.0f32.to_bits(); 3];
    match &span.inputs {
        CityLightingInputs::Normals(normals) => {
            let group = match span.runtime {
                Some((_, pose)) if pose.scale.map(f32::to_bits) != UNIT_SCALE_BITS => {
                    LightGroupKey::Scale(pose.scale.map(f32::to_bits))
                }
                _ => LightGroupKey::Plain,
            };
            Some((group, normals))
        }
        CityLightingInputs::OrientedNormals { normals, pose } => {
            Some((LightGroupKey::Yaw(pose.yaw.to_bits()), normals))
        }
        CityLightingInputs::ModelNormals {
            normals,
            matrix,
            view_specular,
        } => {
            let key = if *view_specular {
                LightGroupKey::ModelSpecular(matrix.map(|row| row.map(f32::to_bits)))
            } else {
                LightGroupKey::ModelDetail([
                    matrix[0].map(f32::to_bits),
                    matrix[1].map(f32::to_bits),
                    matrix[2].map(f32::to_bits),
                ])
            };
            Some((key, normals))
        }
        CityLightingInputs::Constant { .. } => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn shade_group_normals(
    group_key: LightGroupKey,
    normals: &[[f32; 3]],
    palette: &crate::lighting::Palette,
    ramp: &crate::lighting::StaticRamp,
    ramp_indices: &mut Vec<u8>,
    sun: [f32; 3],
    eye: [f32; 3],
    unpack: impl Fn(u32) -> [f32; 3],
) -> Result<Vec<crate::render::LightTableEntry>, String> {
    let mut out = Vec::with_capacity(normals.len());
    match group_key {
        LightGroupKey::Plain => {
            ramp_indices.clear();
            ramp.indices(normals, sun, ramp_indices)?;
            for &at in ramp_indices.iter() {
                out.push(*ramp.colors(at));
            }
        }
        LightGroupKey::Scale(scale_bits) => {
            let pose = BuildingPose {
                translation: [0.; 3],
                scale: scale_bits.map(f32::from_bits),
            };
            ramp_indices.clear();
            ramp.indices(normals, pose.sunlight(sun), ramp_indices)?;
            for &at in ramp_indices.iter() {
                out.push(*ramp.colors(at));
            }
        }
        LightGroupKey::Yaw(yaw_bits) => {
            let pose = crate::street_furniture::Pose {
                position: [0.; 3],
                yaw: f32::from_bits(yaw_bits),
            };
            ramp_indices.clear();
            ramp.indices(normals, pose.sunlight(sun), ramp_indices)?;
            for &at in ramp_indices.iter() {
                out.push(*ramp.colors(at));
            }
        }
        LightGroupKey::ModelDetail(rows_bits) => {
            let matrix = [
                rows_bits[0].map(f32::from_bits),
                rows_bits[1].map(f32::from_bits),
                rows_bits[2].map(f32::from_bits),
                [0.; 3],
            ];
            let direction = model_light_direction(&matrix, sun);
            for &normal in normals {
                let [diffuse, shine] = palette.shade_static_detail(normal, direction)?;
                out.push([unpack(diffuse), unpack(shine)]);
            }
        }
        LightGroupKey::ModelSpecular(matrix_bits) => {
            let matrix = matrix_bits.map(|row| row.map(f32::from_bits));
            let direction = model_light_direction(&matrix, sun);
            let eye_dir = crate::lighting::eye_direction(eye, matrix[3])?;
            let half = crate::lighting::specular_half_vector(
                direction,
                model_light_direction(&matrix, eye_dir),
            );
            for &normal in normals {
                let [diffuse, shine] = palette.shade_specular(normal, direction, half)?;
                out.push([unpack(diffuse), unpack(shine)]);
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_group(
    group: &LightGroup,
    palette: &crate::lighting::Palette,
    ramp: &crate::lighting::StaticRamp,
    ramp_indices: &mut Vec<u8>,
    sun: [f32; 3],
    eye: [f32; 3],
    unpack: impl Fn(u32) -> [f32; 3],
    out: &mut [crate::render::LightTableEntry],
) -> Result<(), String> {
    match group.key {
        LightGroupKey::Plain => {
            ramp_indices.clear();
            ramp.indices(&group.normals, sun, ramp_indices)?;
            for (&at, &slot) in ramp_indices.iter().zip(&group.slots) {
                out[slot as usize] = *ramp.colors(at);
            }
        }
        LightGroupKey::Scale(scale_bits) => {
            let pose = BuildingPose {
                translation: [0.; 3],
                scale: scale_bits.map(f32::from_bits),
            };
            ramp_indices.clear();
            ramp.indices(&group.normals, pose.sunlight(sun), ramp_indices)?;
            for (&at, &slot) in ramp_indices.iter().zip(&group.slots) {
                out[slot as usize] = *ramp.colors(at);
            }
        }
        LightGroupKey::Yaw(yaw_bits) => {
            let pose = crate::street_furniture::Pose {
                position: [0.; 3],
                yaw: f32::from_bits(yaw_bits),
            };
            ramp_indices.clear();
            ramp.indices(&group.normals, pose.sunlight(sun), ramp_indices)?;
            for (&at, &slot) in ramp_indices.iter().zip(&group.slots) {
                out[slot as usize] = *ramp.colors(at);
            }
        }
        LightGroupKey::ModelDetail(rows_bits) => {
            let matrix = [
                rows_bits[0].map(f32::from_bits),
                rows_bits[1].map(f32::from_bits),
                rows_bits[2].map(f32::from_bits),
                [0.; 3],
            ];
            let direction = model_light_direction(&matrix, sun);
            for (&normal, &slot) in group.normals.iter().zip(&group.slots) {
                let [diffuse, shine] = palette.shade_static_detail(normal, direction)?;
                out[slot as usize] = [unpack(diffuse), unpack(shine)];
            }
        }
        LightGroupKey::ModelSpecular(matrix_bits) => {
            let matrix = matrix_bits.map(|row| row.map(f32::from_bits));
            let direction = model_light_direction(&matrix, sun);
            let eye_dir = crate::lighting::eye_direction(eye, matrix[3])?;
            let half = crate::lighting::specular_half_vector(
                direction,
                model_light_direction(&matrix, eye_dir),
            );
            for (&normal, &slot) in group.normals.iter().zip(&group.slots) {
                let [diffuse, shine] = palette.shade_specular(normal, direction, half)?;
                out[slot as usize] = [unpack(diffuse), unpack(shine)];
            }
        }
    }
    Ok(())
}

fn validate_lighting_spans(draws: &[OwnedDraw], spans: &[CityLightingSpan]) -> Result<(), String> {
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
            | CityLightingInputs::OrientedNormals { normals, .. }
            | CityLightingInputs::ModelNormals { normals, .. } => normals.len(),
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
    }
    Ok(())
}

fn scatter_light_table(
    draws: &mut [OwnedDraw],
    spans: &[CityLightingSpan],
    entries: &[crate::render::LightTableEntry],
    filter: impl Fn(&CityLightingSpan) -> bool,
) -> Vec<usize> {
    let mut changed = Vec::new();
    for span in spans {
        if !filter(span) {
            continue;
        }
        let count = match &span.inputs {
            CityLightingInputs::Normals(normals)
            | CityLightingInputs::OrientedNormals { normals, .. }
            | CityLightingInputs::ModelNormals { normals, .. } => normals.len(),
            CityLightingInputs::Constant { .. } => continue,
        };
        let draw = &mut draws[span.draw];
        let Some(keys) = draw.light_keys.as_deref() else {
            continue;
        };
        let specular = draw.specular.as_mut().unwrap();
        let mut moved = false;
        for offset in 0..count {
            let index = span.start + offset;
            let key = keys[index] as usize;
            if key == 0 {
                continue;
            }
            let [diffuse, shine] = entries[key];
            let vertex = &mut draw.vertices[index];
            let before = (
                [vertex[3], vertex[4], vertex[5]].map(f32::to_bits),
                specular[index].map(f32::to_bits),
            );
            if before != (diffuse.map(f32::to_bits), shine.map(f32::to_bits)) {
                vertex[3..6].copy_from_slice(&diffuse);
                specular[index] = shine;
                moved = true;
            }
        }
        if moved {
            changed.push(span.draw);
        }
    }
    changed.sort_unstable();
    changed.dedup();
    changed
}

/// What a daylight step changed in the retained draws.
#[derive(Default)]
pub struct DaylightChanges {
    /// Draws whose geometry, material or anything beyond vertex colours changed.
    pub geometry: Vec<usize>,
    /// Draws whose only change is the diffuse and specular vertex colours.
    pub colours: Vec<usize>,
}

/// What a light-key table daylight step changed.
#[derive(Default)]
pub struct DaylightTableChanges {
    /// Draws whose geometry, material or anything beyond lit vertex colours changed.
    pub geometry: Vec<usize>,
    /// Whether any entry in `Scene::light_table` changed value.
    pub light_table_changed: bool,
}

#[cfg(test)]
fn relight_city<'a>(
    draws: &mut [OwnedDraw],
    spans: impl IntoIterator<Item = &'a CityLightingSpan>,
    palette: &crate::lighting::Palette,
    sun: [f32; 3],
    eye: [f32; 3],
) -> Result<Vec<usize>, String> {
    let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
    // Plain static spans (almost every vertex of the city) take their colour
    // straight from this table by ramp index, which is all `shade_static` does.
    let ramp = palette.static_ramp();
    let mut ramp_indices = Vec::<u8>::new();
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
        if !static_detail && half.is_none() {
            let first = ramp_indices.len();
            ramp.indices(normals, direction, &mut ramp_indices)?;
            pending.push((
                span.draw,
                span.start,
                Shading::Ramp(first..ramp_indices.len()),
            ));
            continue;
        }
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
        pending.push((span.draw, span.start, Shading::Colors(colors)));
    }
    let mut changed = Vec::new();
    for (index, start, shading) in pending {
        let draw = &mut draws[index];
        let specular = draw.specular.as_mut().unwrap();
        // A draw whose colours did not move needs no upload.
        let mut moved = false;
        let mut store = |offset: usize, diffuse: [f32; 3], shine: [f32; 3]| {
            let vertex = &mut draw.vertices[start + offset];
            let before = (
                [vertex[3], vertex[4], vertex[5]].map(f32::to_bits),
                specular[start + offset].map(f32::to_bits),
            );
            if before != (diffuse.map(f32::to_bits), shine.map(f32::to_bits)) {
                vertex[3..6].copy_from_slice(&diffuse);
                specular[start + offset] = shine;
                moved = true;
            }
        };
        match shading {
            Shading::Colors(colors) => {
                for (offset, [diffuse, shine]) in colors.into_iter().enumerate() {
                    store(offset, unpack(diffuse), unpack(shine));
                }
            }
            Shading::Ramp(range) => {
                for (offset, &at) in ramp_indices[range].iter().enumerate() {
                    let [diffuse, shine] = *ramp.colors(at);
                    store(offset, diffuse, shine);
                }
            }
        }
        if moved {
            changed.push(index);
        }
    }
    changed.sort_unstable();
    changed.dedup();
    Ok(changed)
}

/// What identifies the secondary UVs of the facade draws: the material, and
/// the camera rows only when the material derives its UVs from them.
fn facade_uv_stamp_for(
    material: FacadeMaterial,
    camera: &[f32; 12],
) -> (FacadeMaterial, Option<[f32; 12]>) {
    (material, material.camera_coordinates.then_some(*camera))
}

fn relight_facades(
    draws: &mut [OwnedDraw],
    state: &mut Animation,
    diffuse: u32,
    camera: &[f32; 12],
) -> Result<Vec<usize>, String> {
    if state.facades.is_empty() {
        return Ok(Vec::new());
    }
    // Keep the secondary candidate current while mode 2 is selected. The
    // opaque pipeline ignores that image until the shared switch is enabled.
    let material = FacadeMaterial::select(diffuse, true, true)
        .ok_or("retained facade selector has no enabled material")?;
    let variant = match (material.texture, material.camera_coordinates) {
        (0, true) => 0,
        (26, false) => 1,
        _ => return Err("unsupported retained facade selection".into()),
    };
    let image = &state
        .facade_images
        .as_ref()
        .ok_or("retained facade images missing")?[variant];
    for (index, inputs) in &state.facades {
        let draw = draws.get(*index).ok_or("retained facade draw missing")?;
        let secondary = draw
            .secondary
            .as_ref()
            .ok_or("retained facade secondary missing")?;
        if !matches!(
            draw.mode,
            SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque
        ) || inputs.len() != draw.vertices.len()
            || secondary.uv.len() != inputs.len()
        {
            return Err("retained facade topology changed".into());
        }
    }
    // Every facade draw may already hold exactly what the loop below writes
    // (same material, image, blend mode, and camera rows for daylight UVs).
    // Rewriting and re-uploading them would change nothing.
    let mode = if state.effects_enabled {
        SurfaceMode::FacadeBlend
    } else {
        SurfaceMode::FacadeOpaque
    };
    if state.facade_material == Some(material)
        && state.facade_uv_stamp == Some(facade_uv_stamp_for(material, camera))
        && state.facades.iter().all(|(index, _)| {
            let draw = &draws[*index];
            draw.mode == mode
                && draw.secondary.as_ref().is_some_and(|secondary| {
                    secondary.width == image.width
                        && secondary.height == image.height
                        && Arc::ptr_eq(&secondary.rgba, &image.rgba)
                        && secondary.diffuse_alpha == material.diffuse_alpha
                })
        })
    {
        return Ok(Vec::new());
    }
    let mut changed = Vec::new();
    for (index, inputs) in &state.facades {
        draws[*index].mode = if state.effects_enabled {
            SurfaceMode::FacadeBlend
        } else {
            SurfaceMode::FacadeOpaque
        };
        let secondary = draws[*index].secondary.as_mut().unwrap();
        secondary.width = image.width;
        secondary.height = image.height;
        secondary.rgba = image.rgba.clone();
        secondary.diffuse_alpha = material.diffuse_alpha;
        for (uv, &(position, original)) in secondary.uv.iter_mut().zip(inputs) {
            *uv = material.coordinates(camera, position, original);
        }
        changed.push(*index);
    }
    state.facade_material = Some(material);
    state.facade_uv_stamp = Some(facade_uv_stamp_for(material, camera));
    Ok(changed)
}

#[derive(Clone)]
struct Animation {
    effects_enabled: bool,
    draw_distance_scale: f32,
    original_fog: Option<crate::render::EyeFog>,
    fog_enabled: bool,
    width: u32,
    height: u32,
    facades: Vec<(usize, FacadeInputs)>,
    facade_material: Option<FacadeMaterial>,
    /// The material (and, for daylight, the camera rows) the facade secondary
    /// UVs currently hold; see `facade_uv_stamp_for`.
    facade_uv_stamp: Option<(FacadeMaterial, Option<[f32; 12]>)>,
    facade_images: Option<[FacadeImage; 2]>,
    lighting: Vec<CityLightingSpan>,
    light_table: LightKeyTable,
    water_meshes: Vec<(Vec<[f32; 3]>, Vec<u16>)>,
    water: crate::water::WaterPhase,
    multitexture: Phases,
    camera: [f32; 3],
    environment_tick: u32,
    sky: Option<([f32; 3], f32, u32)>,
    suncolors: Option<Arc<crate::lighting::SunColors>>,
    daylight_time: Option<(u32, u32)>,
    clouds: Option<(usize, crate::sky::CloudMotion, Vec<[f32; 4]>)>,
}

impl Scene {
    /// CPU-computed light-key table for GPU lookup (entry `0` is the reserved
    /// sentinel; entries `1..` hold `[diffuse_rgb, specular_rgb]`).
    pub fn light_table(&self) -> &[crate::render::LightTableEntry] {
        self.animation
            .as_ref()
            .map_or(&[], |state| state.light_table.entries.as_slice())
    }

    /// Monotonic generation counter of `light_table()`, for `Renderer::sync_light_table`.
    pub fn light_table_generation(&self) -> u64 {
        self.animation
            .as_ref()
            .map_or(0, |state| state.light_table.generation)
    }

    /// Number of unique deduplicated light keys (excluding sentinel 0).
    pub fn light_key_count(&self) -> usize {
        self.light_table().len().saturating_sub(1)
    }

    /// Remove generated draws that follow every retained city draw, together
    /// with the daylight spans that refer to them (capture comparisons).
    #[doc(hidden)]
    pub fn remove_trailing_draws(&mut self, range: std::ops::Range<usize>) {
        self.draws.drain(range.clone());
        if let Some(state) = &mut self.animation {
            state.lighting.retain(|span| !range.contains(&span.draw));
            state.light_table.synced_spans = state.lighting.len();
        }
    }

    /// Snapshot counts right after base city assembly (before building
    /// appearance/detail passes are appended), so owner/business-only refreshes
    /// can truncate back to the base city without re-assembling buildings or
    /// scenery.
    pub fn base_watermark(&self) -> BaseCityWatermark {
        BaseCityWatermark {
            draws: self.draws.len(),
            vertex_count: self.vertex_count,
            diagnostics: self.diagnostics.len(),
            lighting: self
                .animation
                .as_ref()
                .map_or(0, |state| state.lighting.len()),
        }
    }

    /// Truncate trailing appearance/detail draws back to `watermark` while
    /// keeping every base city draw and its retained `light_keys` untouched.
    pub fn truncate_to_base(&mut self, watermark: BaseCityWatermark) {
        self.draws.truncate(watermark.draws);
        self.vertex_count = watermark.vertex_count;
        self.diagnostics.truncate(watermark.diagnostics);
        if let Some(state) = &mut self.animation {
            state.lighting.truncate(watermark.lighting);
            state.light_table.synced_spans = state.light_table.synced_spans.min(watermark.lighting);
        }
    }
    /// Shade newly appended generated details at the current scene time and
    /// retain their model normals for every subsequent daylight sample.
    pub fn retain_detail_lighting(&mut self, details: Vec<DetailLighting>) -> Result<(), String> {
        if details.is_empty() {
            return Ok(());
        }
        let state = self
            .animation
            .as_mut()
            .ok_or("detail lighting requires animated scene")?;
        let (phase, counter) = state
            .daylight_time
            .ok_or("detail lighting requires scene time")?;
        let light = state
            .suncolors
            .as_ref()
            .ok_or("detail lighting requires sun colors")?
            .sample(phase, counter)?;
        let palette = crate::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        let spans = details
            .into_iter()
            .map(DetailLighting::into_span)
            .collect::<Vec<_>>();
        state
            .light_table
            .ensure_synced(&mut self.draws, &state.lighting)?;
        state.light_table.intern_and_shade_spans(
            &mut self.draws,
            &spans,
            &palette,
            light.direction,
            state.camera,
        )?;
        state.lighting.extend(spans);
        state.light_table.synced_spans = state.lighting.len();
        Ok(())
    }

    /// Shade new static model spans at the retained clock and keep their full
    /// object basis, including scale, for daylight and utility-view updates.
    pub fn retain_model_detail_lighting(
        &mut self,
        details: Vec<ModelDetailLighting>,
    ) -> Result<(), String> {
        if details.is_empty() {
            return Ok(());
        }
        let state = self
            .animation
            .as_mut()
            .ok_or("model lighting requires animated scene")?;
        let (phase, counter) = state
            .daylight_time
            .ok_or("model lighting requires scene time")?;
        let light = state
            .suncolors
            .as_ref()
            .ok_or("model lighting requires sun colors")?
            .sample(phase, counter)?;
        let palette = crate::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        let spans = details
            .into_iter()
            .map(ModelDetailLighting::into_span)
            .collect::<Vec<_>>();
        state
            .light_table
            .ensure_synced(&mut self.draws, &state.lighting)?;
        state.light_table.intern_and_shade_spans(
            &mut self.draws,
            &spans,
            &palette,
            light.direction,
            state.camera,
        )?;
        state.lighting.extend(spans);
        state.light_table.synced_spans = state.lighting.len();
        Ok(())
    }

    /// Original normal-city point pass, then dust, then final lamp volumes/points.
    pub fn city_light_passes(&self) -> crate::render::CityLightPasses {
        self.halos
            .as_ref()
            .map_or_else(crate::render::CityLightPasses::default, |layer| {
                layer.draw_passes()
            })
    }

    /// The user's Halos preference gates both static night-light collectors.
    pub fn set_halos_enabled(&mut self, enabled: bool) -> Result<Vec<usize>, String> {
        let detail = self.halos.as_ref().map_or(2, |layer| layer.detail);
        self.apply_halo_options(enabled, detail)
    }

    pub fn apply_halo_options(&mut self, enabled: bool, detail: u8) -> Result<Vec<usize>, String> {
        let Some(layer) = &mut self.halos else {
            return Ok(Vec::new());
        };
        if layer.enabled == enabled && layer.detail == detail {
            return Ok(Vec::new());
        }
        layer.enabled = enabled;
        layer.detail = detail;
        layer.fill(&mut self.draws)
    }

    /// The shared crossing green/amber masks (`RoadNetwork::lanes`) that
    /// choose each junction post's red or green glow (0x44dbe0).
    pub fn set_signal_lanes(&mut self, lanes: &[[u8; 32]]) -> Result<Vec<usize>, String> {
        let Some(layer) = &mut self.halos else {
            return Ok(Vec::new());
        };
        layer.set_signal_lanes(lanes, &mut self.draws)
    }

    /// 0x4525d0/0x452600 read the drawing-distance percentage for lamp
    /// posts and benches. Geometry detail separately gates benches.
    pub fn set_street_furniture_distance(&mut self, distance: u8) -> Result<Vec<usize>, String> {
        if distance > 100 {
            return Err("unsupported drawing-distance percentage".into());
        }
        let Some(layer) = &mut self.halos else {
            return Ok(Vec::new());
        };
        if layer.furniture_distance == distance {
            return Ok(Vec::new());
        }
        layer.furniture_distance = distance;
        layer.fill(&mut self.draws)
    }

    /// 0x4525d0 reads the drawing-distance percentage, independently of the
    /// Low/Medium/High geometry-detail and Halos options.
    pub fn set_signal_distance(&mut self, distance: u8) -> Result<Vec<usize>, String> {
        if distance > 100 {
            return Err("unsupported traffic-light distance percentage".into());
        }
        let Some(layer) = &mut self.halos else {
            return Ok(Vec::new());
        };
        if layer.signal_distance == distance {
            return Ok(Vec::new());
        }
        layer.signal_distance = distance;
        layer.fill(&mut self.draws)
    }

    /// 452570 submits the fixed station-detail list at Medium and High detail.
    pub fn set_station_detail_level(&mut self, detail: u8) -> Result<Vec<usize>, String> {
        station_details::set_detail(&mut self.draws, &self.station_details, detail)
    }

    ///4b6940's era selection and452600's nonzero-detail bench gate.
    pub fn apply_street_furniture_options(
        &mut self,
        era: u32,
        detail: u8,
    ) -> Result<Vec<usize>, String> {
        let mut changed = Vec::new();
        for &(kind, index) in &self.street_furniture {
            if matches!(
                kind,
                crate::street_furniture::Kind::EarlySignal
                    | crate::street_furniture::Kind::LateSignal
            ) || kind.distance_culled()
            {
                continue;
            }
            let draw = self
                .draws
                .get_mut(index)
                .ok_or("street furniture draw missing")?;
            let count = if kind.visible(era, detail) {
                draw.vertices.len()
            } else {
                0
            };
            if draw.active_vertices != Some(count) {
                draw.active_vertices = Some(count);
                changed.push(index);
            }
        }
        self.street_furniture_era = era;
        self.street_furniture_detail = detail;
        if let Some(layer) = &mut self.halos
            && (layer.signal_era != era
                || layer.furniture_era != era
                || layer.furniture_detail != detail)
        {
            layer.signal_era = era;
            layer.furniture_era = era;
            layer.furniture_detail = detail;
            changed.extend(layer.fill(&mut self.draws)?);
        }
        Ok(changed)
    }
    /// 004b8d20, called by the city draw 004b2b60: when the clamped era
    /// differs from the era the road pages hold, replace roads.tm's two pages
    /// with that era's road textures. Every mesh that samples those pages,
    /// such as the canal bridge decks, changes with them. `pages` receives the
    /// clamped era and the two page widths and returns the converted pages in
    /// mesh part order. Returns the draws whose texture changed.
    pub fn set_road_era(
        &mut self,
        era: u32,
        pages: impl FnOnce(u32, [u32; 2]) -> Result<[Arc<[u8]>; 2], String>,
    ) -> Result<Vec<usize>, String> {
        let selected = crate::road_textures::selected_era(era);
        let [first, second] = match &self.road_pages[..] {
            [first, second] => [first.clone(), second.clone()],
            _ => return Ok(Vec::new()),
        };
        if self.road_era == Some(selected) {
            return Ok(Vec::new());
        }
        let width = |draws: &[usize]| -> Result<u32, String> {
            let mut width = None;
            for &index in draws {
                let draw = self.draws.get(index).ok_or("road draw missing")?;
                if draw.width != draw.height {
                    return Err("road texture page is not square".into());
                }
                if width.is_some_and(|width| width != draw.width) {
                    return Err("road texture page draws differ in size".into());
                }
                width = Some(draw.width);
            }
            width.ok_or_else(|| "road texture page has no draw".into())
        };
        let widths = [width(&first)?, width(&second)?];
        let pages = pages(selected, widths)?;
        if pages
            .iter()
            .zip(widths)
            .any(|(rgba, width)| rgba.len() != width as usize * width as usize * 4)
        {
            return Err("road texture page size changed".into());
        }
        let mut changed = Vec::new();
        for (draws, rgba) in [first, second].into_iter().zip(pages) {
            for index in draws {
                self.draws[index].rgba = rgba.clone();
                changed.push(index);
            }
        }
        self.road_era = Some(selected);
        Ok(changed)
    }
    /// Era whose road textures the road draws hold, if they were replaced.
    pub fn road_era(&self) -> Option<u32> {
        self.road_era
    }
    pub fn set_street_furniture_era(&mut self, era: u32) -> Result<Vec<usize>, String> {
        self.apply_street_furniture_options(era, self.street_furniture_detail)
    }
    pub fn set_street_furniture_detail(&mut self, detail: u8) -> Result<Vec<usize>, String> {
        self.apply_street_furniture_options(self.street_furniture_era, detail)
    }
    /// The shared 64x64 night facade image (BuildingTextures[26], 689688).
    /// Updating both retained selectors and current draws preserves it across
    /// subsequent daylight/camera changes without touching the daytime image.
    pub fn set_window_pixels(&mut self, pixels: Arc<[u8]>) -> Result<Vec<usize>, String> {
        if pixels.len() != 64 * 64 * 4 {
            return Err("window texture must be 64x64 RGBA".into());
        }
        let Some(state) = &mut self.animation else {
            return Ok(Vec::new());
        };
        let Some(images) = &mut state.facade_images else {
            return Ok(Vec::new());
        };
        if (images[1].width, images[1].height) != (64, 64) {
            return Ok(Vec::new());
        }
        images[1].rgba = pixels.clone();
        let mut changed = Vec::new();
        if state
            .facade_material
            .is_some_and(|material| material.texture == 26)
        {
            for (index, _) in &state.facades {
                self.draws[*index]
                    .secondary
                    .as_mut()
                    .ok_or("window facade secondary missing")?
                    .rgba = pixels.clone();
                changed.push(*index);
            }
        }
        Ok(changed)
    }
    /// Shared presentation switch (0045a1e0/0045a210/0045a240), with
    /// resident water routes and cloud geometry for immediate option changes.
    pub fn apply_water_options(&mut self, enabled: bool, detail: u8) -> Result<Vec<usize>, String> {
        let route = RouteFacts::modern(enabled, i32::from(detail)).route();
        if let Some(state) = &mut self.animation {
            state.effects_enabled = enabled;
        }
        let cloud_count = self
            .draws
            .iter()
            .find(|draw| draw.mode == SurfaceMode::Sky)
            .map(|draw| draw.active_vertices.unwrap_or(draw.vertices.len()));
        let mut changed = Vec::new();
        for (index, draw) in self.draws.iter_mut().enumerate() {
            let visible = match draw.mode {
                SurfaceMode::WaterFallback => route == Route::Fallback,
                SurfaceMode::WaterFirst => route != Route::Fallback,
                SurfaceMode::WaterQuality => route == Route::FirstAndQuality,
                SurfaceMode::Clouds => enabled,
                SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque => {
                    let mode = if enabled {
                        SurfaceMode::FacadeBlend
                    } else {
                        SurfaceMode::FacadeOpaque
                    };
                    if draw.mode != mode {
                        draw.mode = mode;
                        changed.push(index);
                    }
                    continue;
                }
                _ => continue,
            };
            let count = if visible {
                if draw.mode == SurfaceMode::Clouds {
                    cloud_count
                        .unwrap_or(draw.vertices.len())
                        .min(draw.vertices.len())
                } else {
                    draw.vertices.len()
                }
            } else {
                0
            };
            if draw.active_vertices.unwrap_or(draw.vertices.len()) != count {
                draw.active_vertices = Some(count);
                if visible
                    && draw.mode != SurfaceMode::Clouds
                    && let Some(state) = &mut self.animation
                {
                    let tick = state.environment_tick;
                    // Rendering resumes this pass at the current environment tick.
                    let camera = state.camera;
                    update_water(draw, state, camera, tick)?;
                }
                changed.push(index);
            }
        }
        Ok(changed)
    }
    ///452780/4c4970: final per-draw policy for normal menu/city owners only.
    /// Keep full retained geometry; generic reframe/daylight/result callers
    /// remain policy-free and owners reapply this after their updates.
    pub fn apply_normal_star_detail(
        &mut self,
        detail: u8,
        camera: crate::flyby::CameraSample,
    ) -> Result<Vec<usize>, String> {
        if !self
            .draws
            .iter()
            .any(|draw| draw.mode == SurfaceMode::Stars)
        {
            return Ok(Vec::new());
        }
        let color = self
            .animation
            .as_ref()
            .and_then(|state| state.sky.map(|(_, _, color)| color))
            .ok_or("normal star policy requires retained sky light")?;
        let strips = crate::sky::visible_strips(crate::sky::upper_view_angle(
            camera.eye,
            camera.target,
            camera.up,
            camera.vertical_fov,
        )?)?;
        let visible = detail == 2 && strips != 0 && color & 255 < 127;
        let mut changed = Vec::new();
        for (index, draw) in self.draws.iter_mut().enumerate() {
            if draw.mode != SurfaceMode::Stars {
                continue;
            }
            let count = if visible { draw.vertices.len() } else { 0 };
            if draw.active_vertices != Some(count) {
                draw.active_vertices = Some(count);
                changed.push(index);
            }
        }
        Ok(changed)
    }
    /// Original ground glyphs are generated with +Y normals at4e8850 and
    /// use4f2580's ordinary palette branch after first-use registration.
    pub fn ground_shading(&self) -> Result<[u32; 2], String> {
        Ok(self.ground_colors)
    }
    /// Reuse the exact original material/scenery layout when only initialized
    /// building auxiliary translations or scales changed. Returns `None` when
    /// any other record byte changed, so the caller can rebuild structurally.
    pub fn patch_runtime_poses(
        &mut self,
        before: &[[u8; 0x394]],
        after: &[[u8; 0x394]],
    ) -> Result<Option<Vec<usize>>, String> {
        let Some(patches) = &self.runtime_patches else {
            return Ok(None);
        };
        let before = crate::building_pool::indexed(before);
        let after = crate::building_pool::indexed(after);
        if before.len() != after.len() {
            return Ok(None);
        }
        let mut changed_slots = Vec::new();
        for (slot, (old, new)) in before.iter().zip(after).enumerate() {
            if old == new {
                continue;
            }
            if old[..0x58] != new[..0x58]
                || old[0x64..0x70] != new[0x64..0x70]
                || old[0x7c..] != new[0x7c..]
            {
                return Ok(None);
            }
            changed_slots.push(slot);
        }
        let unpack = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
        let mut changed_draws = Vec::new();
        for slot in changed_slots {
            let pose = BuildingPose::from_record(&after[slot])?;
            let sunlight = pose.sunlight(patches.sunlight);
            for span in patches.spans.iter().filter(|span| span.slot == slot) {
                let draw = self
                    .draws
                    .get_mut(span.draw)
                    .ok_or("runtime pose draw missing")?;
                let end = span.start + span.positions.len();
                let vertices = draw
                    .vertices
                    .get_mut(span.start..end)
                    .ok_or("runtime pose span leaves material draw")?;
                if let Some(palette) = &patches.palette {
                    if span.normals.len() != vertices.len() {
                        return Err("runtime pose normal span mismatch".into());
                    }
                    let specular = draw
                        .specular
                        .as_mut()
                        .and_then(|values| values.get_mut(span.start..end))
                        .ok_or("runtime pose specular span missing")?;
                    for (((vertex, highlight), &position), &normal) in vertices
                        .iter_mut()
                        .zip(specular)
                        .zip(&span.positions)
                        .zip(&span.normals)
                    {
                        vertex[..3].copy_from_slice(&pose.position(position)?);
                        let [diffuse, shine] = palette.shade_static(normal, sunlight)?;
                        vertex[3..6].copy_from_slice(&unpack(diffuse));
                        *highlight = unpack(shine);
                    }
                } else {
                    for (vertex, &position) in vertices.iter_mut().zip(&span.positions) {
                        vertex[..3].copy_from_slice(&pose.position(position)?);
                    }
                }
                changed_draws.push(span.draw);
            }
            if let Some(state) = &mut self.animation {
                let mut table_changed = false;
                for span in &mut state.lighting {
                    if span.runtime.is_some_and(|(owner, _)| owner == slot) {
                        span.runtime = Some((slot, pose));
                        if state.light_table.entries.len() > 1
                            && let Some((group_key, normals)) = span_light_group(span)
                        {
                            let draw = &mut self.draws[span.draw];
                            let keys = draw
                                .light_keys
                                .get_or_insert_with(|| vec![0u32; draw.vertices.len()]);
                            if keys.len() < draw.vertices.len() {
                                keys.resize(draw.vertices.len(), 0);
                            }
                            for (offset, &normal) in normals.iter().enumerate() {
                                let (key_slot, added) =
                                    state.light_table.intern_key(group_key, normal);
                                if added {
                                    let entry = if let Some(palette) = &patches.palette {
                                        let [diffuse, shine] =
                                            palette.shade_static(normal, sunlight)?;
                                        [unpack(diffuse), unpack(shine)]
                                    } else {
                                        [[0.; 3]; 2]
                                    };
                                    state.light_table.entries[key_slot as usize] = entry;
                                    table_changed = true;
                                }
                                keys[span.start + offset] = key_slot;
                            }
                        }
                    }
                }
                if table_changed {
                    state.light_table.dirty = false;
                    state.light_table.generation =
                        state.light_table.generation.wrapping_add(1).max(1);
                }
            }
        }
        changed_draws.sort_unstable();
        changed_draws.dedup();
        Ok(Some(changed_draws))
    }

    /// The retained city's opt-in far-distance setting, shared by CPU culling.
    pub fn draw_distance_scale(&self) -> f32 {
        self.animation
            .as_ref()
            .map_or(1., |state| state.draw_distance_scale)
    }

    /// Set before uploading a city. Reframe its camera afterward so projection
    /// and CPU visibility use the same extended far plane. Keep unscaled fog
    /// separately so daylight updates and cached-scene reuse never compound it.
    pub fn set_draw_distance_scale(&mut self, scale: f32) -> Result<(), String> {
        if !scale.is_finite() || !(1. ..=2.).contains(&scale) {
            return Err("draw distance scale must be between 1 and 2".into());
        }
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        state.draw_distance_scale = scale;
        if let Some(layer) = &mut self.halos {
            layer.draw_distance_scale = scale;
        }
        self.fog = state
            .fog_enabled
            .then_some(state.original_fog)
            .flatten()
            .map(|fog| fog.with_distance_scale(scale));
        Ok(())
    }

    pub fn fog_enabled(&self) -> bool {
        self.animation
            .as_ref()
            .is_none_or(|state| state.fog_enabled)
    }

    /// The switch at 0x4f09a0 gates fog blending, leaving projection and clear
    /// state alone. Keep the daylight sample so enabling it again is immediate.
    pub fn set_fog_enabled(&mut self, enabled: bool) -> Result<(), String> {
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        state.fog_enabled = enabled;
        self.fog = enabled
            .then_some(state.original_fog)
            .flatten()
            .map(|fog| fog.with_distance_scale(state.draw_distance_scale));
        Ok(())
    }

    /// Immutable inputs shared by retained camera-dependent scene layers.
    pub fn viewport_size(&self) -> Option<[u32; 2]> {
        self.animation
            .as_ref()
            .map(|state| [state.width, state.height])
    }
    pub fn daylight_time(&self) -> Option<(u32, u32)> {
        self.animation.as_ref()?.daylight_time
    }

    /// Recompute original daylight at the retained hour and within-hour counter.
    /// Ordinary city colors retain their original inputs, not an hourly bake.
    pub fn advance_daylight(
        &mut self,
        phase: u32,
        counter: u32,
        camera: crate::flyby::CameraSample,
    ) -> Result<Vec<usize>, String> {
        let DaylightChanges {
            mut geometry,
            colours,
        } = self.advance_daylight_split(phase, counter, camera)?;
        geometry.extend(colours);
        geometry.sort_unstable();
        geometry.dedup();
        Ok(geometry)
    }

    /// `advance_daylight`, with the draws whose only change is their vertex
    /// colours (a relight) kept apart from those that changed otherwise.
    pub fn advance_daylight_split(
        &mut self,
        phase: u32,
        counter: u32,
        camera: crate::flyby::CameraSample,
    ) -> Result<DaylightChanges, String> {
        let (changes, _) = self.advance_daylight_inner(phase, counter, camera, true)?;
        Ok(changes)
    }

    /// `advance_daylight` for the GPU light-key table path: evaluates only the
    /// deduplicated light keys into `Scene::light_table` without rewriting
    /// per-vertex colours across static city draws.
    pub fn advance_daylight_table(
        &mut self,
        phase: u32,
        counter: u32,
        camera: crate::flyby::CameraSample,
    ) -> Result<DaylightTableChanges, String> {
        let (changes, light_table_changed) =
            self.advance_daylight_inner(phase, counter, camera, false)?;
        Ok(DaylightTableChanges {
            geometry: changes.geometry,
            light_table_changed,
        })
    }

    fn advance_daylight_inner(
        &mut self,
        phase: u32,
        counter: u32,
        camera: crate::flyby::CameraSample,
        write_vertex_colours: bool,
    ) -> Result<(DaylightChanges, bool), String> {
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        if state.daylight_time == Some((phase, counter)) {
            return Ok((DaylightChanges::default(), false));
        }
        let colors = state
            .suncolors
            .clone()
            .ok_or("animated scene has no sun colors")?;
        let light = colors.sample(phase, counter)?;
        let sun = light.direction;
        let palette = crate::lighting::Palette::new(
            light.diffuse,
            light.ambient,
            light.diffuse,
            0,
            light.scale,
        );
        validate_lighting_spans(&self.draws, &state.lighting)?;
        state
            .light_table
            .ensure_synced(&mut self.draws, &state.lighting)?;
        let light_table_changed = state.light_table.evaluate(&palette, sun, camera.eye)?;
        let mut colours = if write_vertex_colours {
            scatter_light_table(
                &mut self.draws,
                &state.lighting,
                &state.light_table.entries,
                |_| true,
            )
        } else {
            Vec::new()
        };
        let mut changed = Vec::new();
        if let Some(layer) = &mut self.halos {
            layer.threshold = light.night_threshold;
            layer.camera = camera;
            changed.extend(layer.fill(&mut self.draws)?);
        }
        let scene_view = crate::camera::scene_view_with_up(camera.eye, camera.target, camera.up);
        changed.extend(relight_facades(
            &mut self.draws,
            state,
            light.diffuse,
            &scene_view,
        )?);
        self.ground_colors = palette.shade_static([0., 1., 0.], sun)?;
        // A later pose-only patch must shade with this same temporal sample.
        if let Some(patches) = &mut self.runtime_patches {
            patches.sunlight = sun;
            patches.palette = Some(palette);
        }
        state.sky = Some((
            sun,
            colors.daylight.phase_angle(phase, counter),
            light.diffuse,
        ));
        state.daylight_time = Some((phase, counter));
        let [start, end] = light.fog.distances();
        state.original_fog = Some(crate::render::EyeFog {
            color: light.fog.color,
            start,
            end,
        });
        self.fog = state
            .fog_enabled
            .then_some(state.original_fog)
            .flatten()
            .map(|fog| fog.with_distance_scale(state.draw_distance_scale));
        let sky = &static_cache::original_sky_tables().sky;
        let sky_colors = sky.colors(sun);
        let cloud_colors = sky.cloud_colors(sun);
        let view = crate::camera::scene_view_with_up(camera.eye, camera.target, camera.up);
        let quads = crate::sky::celestial_quads(
            camera.eye,
            view,
            colors.daylight.phase_angle(phase, counter),
            sun,
            light.diffuse,
        );
        let mut celestial = 0;
        for (index, draw) in self.draws.iter_mut().enumerate() {
            match draw.mode {
                SurfaceMode::Sky | SurfaceMode::Clouds => {
                    if draw.vertices.len() != sky.indices.len() {
                        return Err("animated sky vertex topology changed".into());
                    }
                    let cloud = draw.mode == SurfaceMode::Clouds;
                    for (vertex, &source) in draw.vertices.iter_mut().zip(&sky.indices) {
                        let color = if cloud {
                            cloud_colors[usize::from(source)]
                        } else {
                            sky_colors[usize::from(source)]
                        };
                        for (component, shift) in [16, 8, 0].into_iter().enumerate() {
                            vertex[3 + component] = ((color >> shift) & 255) as f32 / 255.;
                        }
                    }
                    if cloud {
                        let alpha = draw.diffuse_alpha.as_mut().ok_or("cloud alpha missing")?;
                        if alpha.len() != sky.indices.len() {
                            return Err("animated cloud alpha topology changed".into());
                        }
                        for (out, &source) in alpha.iter_mut().zip(&sky.indices) {
                            *out = (cloud_colors[usize::from(source)] >> 24) as u8;
                        }
                    }
                    changed.push(index);
                }
                SurfaceMode::Celestial => {
                    if draw.vertices.len() != 6 || celestial >= quads.len() {
                        return Err("animated celestial vertex topology changed".into());
                    }
                    for (vertex, corner) in draw.vertices.iter_mut().zip([0, 1, 2, 0, 2, 3]) {
                        vertex[..3].copy_from_slice(&quads[celestial].positions[corner]);
                        let color = quads[celestial].color;
                        for (component, shift) in [16, 8, 0].into_iter().enumerate() {
                            vertex[3 + component] = ((color >> shift) & 255) as f32 / 255.;
                        }
                    }
                    celestial += 1;
                    changed.push(index);
                }
                SurfaceMode::Stars => {
                    let strips = crate::sky::visible_strips(crate::sky::upper_view_angle(
                        camera.eye,
                        camera.target,
                        camera.up,
                        camera.vertical_fov,
                    )?)?;
                    let visible = strips != 0 && light.diffuse & 255 < 127;
                    let count = if visible { draw.vertices.len() } else { 0 };
                    if draw.active_vertices != Some(count) {
                        draw.active_vertices = Some(count);
                        changed.push(index);
                    }
                }
                SurfaceMode::WaterFallback
                | SurfaceMode::WaterFirst
                | SurfaceMode::WaterQuality => {
                    let tick = state.environment_tick;
                    update_water(draw, state, camera.eye, tick)?;
                    changed.push(index);
                }
                _ => (),
            }
        }
        changed.sort_unstable();
        changed.dedup();
        colours.retain(|index| changed.binary_search(index).is_err());
        Ok((
            DaylightChanges {
                geometry: changed,
                colours,
            },
            light_table_changed,
        ))
    }
    /// Bring a retained city to the start of game hour `hour` without
    /// rebuilding it: the same state a fresh assembly at that hour starts from
    /// (daylight sampled at counter 0), including the inactive fallback water
    /// draw, which `advance_daylight` leaves alone because `update_water`
    /// skips draws with no active vertices. Returns the draws that changed.
    pub fn relight_for_hour(
        &mut self,
        hour: u32,
        camera: crate::flyby::CameraSample,
    ) -> Result<Vec<usize>, String> {
        let mut changed = self.advance_daylight(hour, 0, camera)?;
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        let sun = state
            .suncolors
            .as_ref()
            .ok_or("animated scene has no sun colors")?
            .daylight
            .sun_direction(hour, 0);
        for (index, draw) in self.draws.iter_mut().enumerate() {
            if draw.mode != SurfaceMode::WaterFallback || draw.active_vertices != Some(0) {
                continue;
            }
            // Assembly bakes this draw with a fresh phase at tick 0.
            let mut phase = crate::water::WaterPhase {
                previous_tick: u32::MAX,
                phase: 0.,
            };
            let mut cursor = 0;
            for (positions, indices) in &state.water_meshes {
                let samples = phase.fallback_vertices(positions, camera.eye, sun, 0);
                for &i in indices {
                    let sample = samples[usize::from(i)];
                    let vertex = draw
                        .vertices
                        .get_mut(cursor)
                        .ok_or("retained water vertex topology changed")?;
                    for (component, shift) in [16, 8, 0].into_iter().enumerate() {
                        vertex[3 + component] = ((sample.color >> shift) & 255) as f32 / 255.;
                    }
                    vertex[6..8].copy_from_slice(&sample.uv);
                    cursor += 1;
                }
            }
            if cursor != draw.vertices.len() {
                return Err("retained water vertex count changed".into());
            }
            changed.push(index);
        }
        changed.sort_unstable();
        changed.dedup();
        Ok(changed)
    }

    /// Advance original 822d40-driven water and cloud coordinates. Reframing
    /// the camera at the same logic tick recomputes reflection colors without
    /// advancing either phase again.
    pub fn advance_environment(
        &mut self,
        tick: u32,
        camera: [f32; 3],
    ) -> Result<Vec<usize>, String> {
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        state.environment_tick = tick;
        state.camera = camera;
        let mut changed = Vec::new();
        if let Some((index, motion, coordinates)) = &mut state.clouds
            && motion.previous_tick != tick
        {
            motion.advance(tick, coordinates);
            let draw = &mut self.draws[*index];
            let secondary = draw
                .secondary
                .as_mut()
                .ok_or("cloud secondary layer missing")?;
            if draw.vertices.len() != coordinates.len() || secondary.uv.len() != coordinates.len() {
                return Err("retained cloud vertex topology changed".into());
            }
            for ((vertex, uv), value) in draw
                .vertices
                .iter_mut()
                .zip(secondary.uv.iter_mut())
                .zip(coordinates.iter())
            {
                vertex[6..8].copy_from_slice(&value[..2]);
                *uv = [value[2], value[3]];
            }
            changed.push(*index);
        }
        for (index, draw) in self.draws.iter_mut().enumerate() {
            if matches!(
                draw.mode,
                SurfaceMode::WaterFallback | SurfaceMode::WaterFirst | SurfaceMode::WaterQuality
            ) {
                update_water(draw, state, camera, tick)?;
                changed.push(index);
            }
        }
        Ok(changed)
    }

    /// A refreshed city snapshot owns new static materials, while the normal
    /// clock and cloud/water motion continue from the previously drawn scene.
    pub fn retain_environment(&mut self, previous: &Scene) -> Result<(), String> {
        let (Some(state), Some(prior)) = (&mut self.animation, &previous.animation) else {
            return Ok(());
        };
        state.effects_enabled = prior.effects_enabled;
        state.water = prior.water;
        state.multitexture = prior.multitexture;
        state.environment_tick = prior.environment_tick;
        if let (Some((index, motion, coordinates)), Some((_, old_motion, old_coordinates))) =
            (&mut state.clouds, &prior.clouds)
        {
            if coordinates.len() != old_coordinates.len() {
                return Err("refreshed cloud vertex topology changed".into());
            }
            *motion = *old_motion;
            coordinates.copy_from_slice(old_coordinates);
            let draw = &mut self.draws[*index];
            let secondary = draw
                .secondary
                .as_mut()
                .ok_or("cloud secondary layer missing")?;
            for ((vertex, uv), value) in draw
                .vertices
                .iter_mut()
                .zip(secondary.uv.iter_mut())
                .zip(coordinates.iter())
            {
                vertex[6..8].copy_from_slice(&value[..2]);
                *uv = [value[2], value[3]];
            }
        }
        if !state.effects_enabled {
            for draw in self
                .draws
                .iter_mut()
                .filter(|draw| draw.mode == SurfaceMode::Clouds)
            {
                draw.active_vertices = Some(0);
            }
        }
        for draw in &mut self.draws {
            if matches!(
                draw.mode,
                SurfaceMode::FacadeBlend | SurfaceMode::FacadeOpaque
            ) {
                draw.mode = if state.effects_enabled {
                    SurfaceMode::FacadeBlend
                } else {
                    SurfaceMode::FacadeOpaque
                };
            }
        }
        Ok(())
    }

    /// Advance camera-dependent geometry with an explicit original camera pose.
    /// The initial retained scene must be uploaded before the first reframe so
    /// its complete sky buffers reserve capacity for every view direction.
    pub fn reframe(&mut self, sample: crate::flyby::CameraSample) -> Result<Vec<usize>, String> {
        validate_camera(sample)?;
        let state = self
            .animation
            .as_mut()
            .ok_or("scene was not prepared for animation")?;
        let [near, far] =
            crate::camera::city_clip_scaled(sample.eye[1], state.draw_distance_scale)?;
        let projection = crate::camera::projection_for_size(
            sample.vertical_fov,
            near,
            far,
            self.world_size,
            [0., 1., 0., 1.],
        )?;
        let view = crate::camera::view_with_up(sample.eye, sample.target, sample.up);
        let scene_view = crate::camera::scene_view_with_up(sample.eye, sample.target, sample.up);
        self.camera =
            (Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&view)).to_cols_array();
        let direction = std::array::from_fn(|i| {
            (f64::from(sample.target[i]) - f64::from(sample.eye[i])) as f32
        });
        let sky_view = crate::camera::view_with_up([0.; 3], direction, sample.up);
        let sky_camera =
            (Mat4::from_cols_array(&projection) * Mat4::from_cols_array(&sky_view)).to_cols_array();
        let mut changed = Vec::new();
        state.camera = sample.eye;
        let view_dependent = |span: &CityLightingSpan| {
            matches!(
                span.inputs,
                CityLightingInputs::ModelNormals {
                    view_specular: true,
                    ..
                }
            )
        };
        if state.lighting.iter().any(view_dependent) {
            let (phase, counter) = state
                .daylight_time
                .ok_or("model lighting requires scene time")?;
            let light = state
                .suncolors
                .as_ref()
                .ok_or("model lighting requires sun colors")?
                .sample(phase, counter)?;
            let palette = crate::lighting::Palette::new(
                light.diffuse,
                light.ambient,
                light.diffuse,
                0,
                light.scale,
            );
            validate_lighting_spans(&self.draws, &state.lighting)?;
            state
                .light_table
                .ensure_synced(&mut self.draws, &state.lighting)?;
            state
                .light_table
                .evaluate_view_specular(&palette, light.direction, sample.eye)?;
            changed.extend(scatter_light_table(
                &mut self.draws,
                &state.lighting,
                &state.light_table.entries,
                view_dependent,
            ));
        }
        // Daylight UVs follow the camera rows and night UVs never change: a
        // reframe that finds them already computed for this material and
        // camera has nothing to rewrite or re-upload.
        let stamp = state
            .facade_material
            .map(|material| facade_uv_stamp_for(material, &scene_view));
        if stamp.is_none() || state.facade_uv_stamp != stamp {
            for (index, inputs) in &state.facades {
                let uv = &mut self.draws[*index].secondary.as_mut().unwrap().uv;
                for (out, &(position, original_uv)) in uv.iter_mut().zip(inputs) {
                    *out = state.facade_material.unwrap().coordinates(
                        &scene_view,
                        position,
                        original_uv,
                    );
                }
                changed.push(*index);
            }
            state.facade_uv_stamp = stamp;
        }
        let strips = crate::sky::visible_strips(crate::sky::upper_view_angle(
            sample.eye,
            sample.target,
            sample.up,
            sample.vertical_fov,
        )?)?;
        let quads = state.sky.map(|(sun, angle, color)| {
            crate::sky::celestial_quads(sample.eye, scene_view, angle, sun, color)
        });
        let tick = state.environment_tick;
        let mut celestial = 0;
        for (index, draw) in self.draws.iter_mut().enumerate() {
            match draw.mode {
                SurfaceMode::Sky | SurfaceMode::Clouds | SurfaceMode::Stars => {
                    draw.view_projection = Some(sky_camera);
                    let count = if draw.mode == SurfaceMode::Stars {
                        if strips == 0 || state.sky.is_some_and(|(_, _, color)| color & 255 >= 127)
                        {
                            0
                        } else {
                            draw.vertices.len()
                        }
                    } else if draw.mode == SurfaceMode::Clouds && !state.effects_enabled {
                        0
                    } else {
                        strips * 384
                    };
                    if draw.active_vertices != Some(count) {
                        draw.active_vertices = Some(count);
                        changed.push(index);
                    }
                }
                SurfaceMode::Celestial => {
                    draw.view_projection = Some(projection);
                    if let Some(quads) = &quads {
                        for (vertex, corner) in draw.vertices.iter_mut().zip([0, 1, 2, 0, 2, 3]) {
                            vertex[..3].copy_from_slice(&quads[celestial].positions[corner]);
                        }
                        celestial += 1;
                        draw.active_vertices = Some(if strips == 0 { 0 } else { 6 });
                        changed.push(index);
                    }
                }
                SurfaceMode::WaterFallback
                | SurfaceMode::WaterFirst
                | SurfaceMode::WaterQuality => {
                    update_water(draw, state, sample.eye, tick)?;
                    changed.push(index);
                }
                _ => (),
            }
        }
        if let Some(layer) = &mut self.halos {
            layer.camera = sample;
            layer.viewport = self.world_size;
            changed.extend(layer.fill(&mut self.draws)?);
        }
        Ok(changed)
    }
}

fn update_water(
    draw: &mut OwnedDraw,
    state: &mut Animation,
    camera: [f32; 3],
    tick: u32,
) -> Result<(), String> {
    if draw.active_vertices == Some(0) {
        return Ok(());
    }
    state.camera = camera;
    let Some((sun, _, _)) = state.sky else {
        return Ok(());
    };
    let mut cursor = 0;
    for (positions, indices) in &state.water_meshes {
        let samples = match draw.mode {
            SurfaceMode::WaterFirst => multitexture::vertices(
                &mut state.multitexture.first,
                Pass::First,
                positions,
                camera,
                sun,
                tick,
            )?,
            SurfaceMode::WaterQuality => multitexture::vertices(
                &mut state.multitexture.quality,
                Pass::Quality,
                positions,
                camera,
                sun,
                tick,
            )?,
            _ => state.water.fallback_vertices(positions, camera, sun, tick),
        };
        for &i in indices {
            let sample = samples[usize::from(i)];
            let vertex = draw
                .vertices
                .get_mut(cursor)
                .ok_or("retained water vertex topology changed")?;
            for (component, shift) in [16, 8, 0].into_iter().enumerate() {
                vertex[3 + component] = ((sample.color >> shift) & 255) as f32 / 255.;
            }
            vertex[6..8].copy_from_slice(&sample.uv);
            if let Some(secondary) = &mut draw.secondary {
                secondary.uv[cursor] = sample.secondary_uv;
            }
            if let Some(alpha) = &mut draw.diffuse_alpha {
                alpha[cursor] = (sample.color >> 24) as u8;
            }
            cursor += 1;
        }
    }
    if cursor != draw.vertices.len() {
        return Err("retained water vertex count changed".into());
    }
    Ok(())
}

fn validate_camera(sample: crate::flyby::CameraSample) -> Result<(), String> {
    if !sample
        .eye
        .into_iter()
        .chain(sample.target)
        .chain(sample.up)
        .all(f32::is_finite)
        || !sample.vertical_fov.is_finite()
        || sample.vertical_fov <= 0.
        || sample.vertical_fov >= 180.
        || (Vec3::from_array(sample.target) - Vec3::from_array(sample.eye))
            .cross(Vec3::from_array(sample.up))
            .length_squared()
            == 0.
    {
        return Err("camera requires finite independent direction/up and FOV in 0..180".into());
    }
    Ok(())
}

/// The texture families that sample each of roads.tm's road pages, roads.tm's
/// own family first. The original texture cache (004ffb56) answers a later
/// mesh's request for an already registered name with the same handle, so
/// every mesh naming a road texture draws from the page 004b8d20 rewrites.
/// `scenery_families` maps each registered family to its scenery page; a road
/// family without a registered page is alone on its page.
fn road_page_families(
    road_families: &[usize],
    scenery_families: &BTreeMap<usize, usize>,
) -> Vec<Vec<usize>> {
    road_families
        .iter()
        .map(|&road| {
            let Some(&page) = scenery_families.get(&road) else {
                return vec![road];
            };
            std::iter::once(road)
                .chain(
                    scenery_families
                        .iter()
                        .filter(|&(&family, &other)| other == page && family != road)
                        .map(|(&family, _)| family),
                )
                .collect()
        })
        .collect()
}

/// 004ffde0 selects dedicated TT registration from flag2. 004de8b0 allocates
/// a square page of max(width,height); square power-of-two sources fill it,
/// preserving their UVs and making the existing page mip reducer applicable.
/// Shared atlas and rectangular dedicated sources still need page assembly.
fn dedicated_scenery_mipmaps(texture: &crate::texture::TextureRecord<'_>) -> bool {
    texture.header[0] & 2 != 0 && texture.width == texture.height && texture.width.is_power_of_two()
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "private original auxiliary sunlight transform oracle"]
    fn original_building_pose_sunlight() {
        let b = std::fs::read(crate::fixtures::path("NATIVE_BUILDING_POSE_LIGHT")).unwrap();
        assert_eq!(&b[..8], b"MTBLIGHT");
        let count = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
        assert_eq!(b.len(), 12 + count * 28);
        for row in b[12..].as_chunks::<28>().0 {
            let value = |at| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
            let pose = super::BuildingPose {
                translation: [0.; 3],
                scale: [value(0); 3],
            };
            let sun = std::array::from_fn(|i| value(4 + i * 4));
            let mut actual = pose.sunlight(sun);
            actual[2] = -actual[2];
            let expected: [f32; 3] = std::array::from_fn(|i| value(16 + i * 4));
            // Signed zero from the original three-term dot product has no palette effect.
            assert_eq!(actual, expected);
        }
    }
    #[test]
    #[ignore = "private original auxiliary matrix and vertex oracle"]
    fn original_building_pose() {
        let b = std::fs::read(crate::fixtures::path("NATIVE_BUILDING_POSE")).unwrap();
        assert_eq!(&b[..8], b"MTBLPOSE");
        let word = |at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let count = word(8) as usize;
        let points = word(12) as usize;
        let stride = 64 + points * 24;
        assert_eq!(b.len(), 16 + count * stride);
        for row in b[16..].chunks_exact(stride) {
            let value = |at| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
            let pose = super::BuildingPose {
                translation: std::array::from_fn(|i| value(i * 4)),
                scale: [value(12); 3],
            };
            for i in 0..points {
                let input = std::array::from_fn(|j| value(64 + i * 12 + j * 4));
                let expected: [f32; 3] =
                    std::array::from_fn(|j| value(64 + points * 12 + i * 12 + j * 4));
                assert_eq!(
                    pose.position(input).unwrap().map(f32::to_bits),
                    expected.map(f32::to_bits)
                );
            }
        }
    }
    use super::*;

    #[test]
    fn completed_building_uses_unit_model_scale() {
        let mut record = [0u8; 0x394];
        record[0x14..0x18].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(BuildingPose::from_record(&record).unwrap().scale, [1.; 3]);
        record[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
        for axis in 0..3 {
            record[0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&0.25f32.to_le_bytes());
        }
        assert_eq!(BuildingPose::from_record(&record).unwrap().scale, [0.25; 3]);
    }

    fn assert_same_scene(cold: &Scene, warm: &Scene) {
        assert_eq!(cold.draws.len(), warm.draws.len());
        for (index, (a, b)) in cold.draws.iter().zip(&warm.draws).enumerate() {
            let bits = |draw: &OwnedDraw| -> Vec<u32> {
                draw.vertices
                    .iter()
                    .flatten()
                    .chain(draw.specular.iter().flatten().flatten())
                    .map(|value| value.to_bits())
                    .collect()
            };
            assert_eq!(a.active_vertices, b.active_vertices, "draw {index}");
            assert_eq!(
                a.view_projection.map(|m| m.map(f32::to_bits)),
                b.view_projection.map(|m| m.map(f32::to_bits)),
                "draw {index}"
            );
            assert_eq!(bits(a), bits(b), "draw {index} vertices/specular");
            assert_eq!(a.diffuse_alpha, b.diffuse_alpha, "draw {index}");
            assert!(a.mode == b.mode, "draw {index}");
            assert_eq!([a.width, a.height], [b.width, b.height], "draw {index}");
            assert_eq!(a.rgba, b.rgba, "draw {index} texels");
            assert_eq!(a.mipmaps, b.mipmaps, "draw {index}");
            assert_eq!(a.secondary.is_some(), b.secondary.is_some(), "draw {index}");
            if let (Some(x), Some(y)) = (&a.secondary, &b.secondary) {
                assert_eq!(x.uv, y.uv, "draw {index} secondary uv");
                assert_eq!(x.rgba, y.rgba, "draw {index} secondary texels");
                assert_eq!(x.diffuse_alpha, y.diffuse_alpha, "draw {index}");
            }
        }
        assert_eq!(cold.camera.map(f32::to_bits), warm.camera.map(f32::to_bits));
        assert_eq!(cold.vertex_count, warm.vertex_count);
        assert_eq!(cold.building_count, warm.building_count);
        assert_eq!(cold.diagnostics, warm.diagnostics);
        assert_eq!(
            cold.inspection_buildings.len(),
            warm.inspection_buildings.len()
        );
        assert_eq!(cold.halos.is_some(), warm.halos.is_some());
        assert_eq!(cold.fog.is_some(), warm.fog.is_some());
    }

    /// A rebuild that reuses the host's retained game-data store must draw
    /// exactly what a rebuild that extracts the executable's data itself draws,
    /// by day and by night (the night scene adds the star catalogue).
    #[test]
    #[ignore = "requires original v1.4 executable, intro map and graphics assets"]
    fn retained_game_data_assembly_matches_cold_extraction() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let track = read("OPENMT2001_INTRO_TRACK");
        let track = crate::flyby::Flyby::parse(&track).unwrap();
        let store = crate::executable::game_data::extract(
            &PeImage::parse(&executable).unwrap(),
            crate::executable::notice::Report::current(),
        )
        .unwrap();
        for phase in [9, 20] {
            let request = || Request {
                build_file: &build_file,
                source: Source::Map(std::str::from_utf8(&map).unwrap()),
                original: Some(OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(phase),
                camera: Some(track.sample(1).unwrap()),
                width: 1280,
                height: 960,
                animated: true,
            };
            let cold = assemble(request()).unwrap();
            let warm = assemble_with_style_data(request(), None, Some(&store)).unwrap();
            assert_same_scene(&cold, &warm);
            // The store is only read: a second warm build is identical again.
            let again = assemble_with_style_data(request(), None, Some(&store)).unwrap();
            assert_same_scene(&cold, &again);
        }
    }

    #[test]
    #[ignore = "requires original v1.4 building geometry and material assets"]
    fn runtime_construction_pose_patch_matches_full_original_scene_assembly() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let save_bytes = read("OPENMT2001_SAVE_ONE");
        let save = crate::save::SaveFile::parse(&save_bytes).unwrap();
        let image = PeImage::parse(&executable).unwrap();
        let board = Board::from_v14(&image).unwrap();
        let file = BuildFile::parse(&build_file).unwrap();
        let mut before = vec![[0u8; 0x394]; 600];
        for saved in save.buildings().unwrap() {
            let building = SceneBuilding::from_saved(&saved, &board, &file).unwrap();
            let record = &mut before[saved.slot];
            record[..0x40].copy_from_slice(saved.bytes);
            // Reuse the original saved geometry as a pose fixture while
            // exercising the pending-world construction stage, whose +0x70
            // scale is live. Complete status 4 uses the unit model matrix.
            record[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
            assert_ne!(record[0x3f], 0);
            let category =
                crate::building_geometry::V14_CATEGORY_BASE + saved.category as u32 * 0x17c;
            record[0x40..0x44].copy_from_slice(&category.to_le_bytes());
            record[0x170..0x174].copy_from_slice(&1u32.to_le_bytes());
            for (axis, value) in [building.center[0], 0.5, building.center[1]]
                .into_iter()
                .enumerate()
            {
                record[0x58 + axis * 4..0x5c + axis * 4].copy_from_slice(&value.to_le_bytes());
                record[0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&1f32.to_le_bytes());
            }
        }
        let assemble_runtime = |records: &[[u8; 0x394]]| {
            assemble(Request {
                build_file: &build_file,
                source: Source::RuntimeBuildings {
                    records,
                    category_base: crate::building_geometry::V14_CATEGORY_BASE,
                },
                original: Some(OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(9),
                camera: None,
                width: 1280,
                height: 960,
                animated: false,
            })
            .unwrap()
        };
        let mut patched = assemble_runtime(&before);
        #[cfg(feature = "capture")]
        let (renderer, mut prepared) = {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(crate::render::Renderer::new(descriptor)).unwrap();
            let draws = patched
                .draws
                .iter()
                .map(OwnedDraw::borrowed)
                .collect::<Vec<_>>();
            let prepared = renderer
                .prepare(&draws, patched.camera, patched.fog)
                .unwrap();
            (renderer, prepared)
        };
        let mut after = before.clone();
        let slot = after.iter().position(|row| row[0x3f] != 0).unwrap();
        for axis in 0..3 {
            after[slot][0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&0.5f32.to_le_bytes());
        }
        let started = std::time::Instant::now();
        let changed = patched
            .patch_runtime_poses(&before, &after)
            .unwrap()
            .unwrap();
        let patch_time = started.elapsed();
        assert!(!changed.is_empty());
        #[cfg(feature = "capture")]
        for &index in &changed {
            let draw = &patched.draws[index];
            renderer
                .update_dynamic_surface(
                    &mut prepared,
                    index,
                    &draw.borrowed(),
                    draw.view_projection.unwrap_or(patched.camera),
                    patched.fog,
                )
                .unwrap();
        }
        let started = std::time::Instant::now();
        let rebuilt = assemble_runtime(&after);
        eprintln!(
            "saved-building pose patch {patch_time:?}, full assembly {:?}",
            started.elapsed()
        );
        assert_eq!(patched.draws.len(), rebuilt.draws.len());
        for (index, (partial, full)) in patched.draws.iter().zip(&rebuilt.draws).enumerate() {
            assert_eq!(
                partial.vertices.len(),
                full.vertices.len(),
                "draw {index} vertex count"
            );
            for (at, (a, b)) in partial.vertices.iter().zip(&full.vertices).enumerate() {
                assert_eq!(
                    a.map(f32::to_bits),
                    b.map(f32::to_bits),
                    "draw {index} vertex {at}"
                );
            }
            assert_eq!(
                partial.specular.as_ref().map(|values| values
                    .iter()
                    .map(|v| v.map(f32::to_bits))
                    .collect::<Vec<_>>()),
                full.specular.as_ref().map(|values| values
                    .iter()
                    .map(|v| v.map(f32::to_bits))
                    .collect::<Vec<_>>()),
                "draw {index} specular",
            );
        }
        let mut structural = after.clone();
        structural[slot][0x2d] ^= 1;
        assert!(
            patched
                .patch_runtime_poses(&after, &structural)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    #[ignore = "requires supplied original v1.4 geometry, map, sunlight and archive"]
    fn daylight_facade_submits_cached_row_zero_without_reconversion() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_MAP");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let collection = |path| {
            let entry = index.find(path).unwrap();
            TextureSet::parse(
                &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap()
        };
        let cached = collection("gamedata2/BuildingTextures/textures.gtd");
        let bases = collection("gamedata2/buildtextures/textures.gtd");
        assert_eq!(cached.textures.len(), 29);
        let day = &cached.textures[0];
        assert_eq!((day.width, day.height, day.header[0]), (64, 64, 0x1000));
        let converted_day = crate::texture::loader_pixels(day);
        assert_ne!(
            converted_day, day.texels,
            "fixture must expose the extra saturation"
        );
        let night = &cached.textures[26];
        // #712: night and primary facades also use the archived representation.
        let base_pixels: Vec<_> = bases.textures.iter().map(|image| image.texels).collect();
        let image = PeImage::parse(&executable).unwrap();
        let board = Board::from_v14(&image).unwrap();
        let file = BuildFile::parse(&build_file).unwrap();
        let spec = scene::parse_static_map(std::str::from_utf8(&map).unwrap())
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let building = SceneBuilding::resolve(spec, &board, &file).unwrap();
        let colors = crate::lighting::SunColors::parse(&suncols).unwrap();
        // Independently choose both sides of native 004b7d9f's low-byte threshold.
        let phase_for = |daylight| {
            (0..24)
                .find(|&phase| {
                    ((colors.sample(phase, 0).unwrap().diffuse & 255) * 2 >= 127) == daylight
                })
                .expect("fixture needs both daylight and night")
        };
        for daylight in [true, false] {
            for cached_loader in [false, true, true] {
                let request = Request {
                    build_file: &build_file,
                    source: Source::Preview(building.clone()),
                    original: Some(OriginalAssets {
                        executable: &executable,
                        directory: &directory,
                        archive: &archive,
                    }),
                    suncols: Some(&suncols),
                    phase: Some(phase_for(daylight)),
                    camera: None,
                    width: 1280,
                    height: 960,
                    animated: false,
                };
                let scene = if cached_loader {
                    assemble_with_style_cached(request, None)
                } else {
                    assemble(request)
                }
                .unwrap();
                let mut count = 0;
                for draw in &scene.draws {
                    if !matches!(draw.mode, SurfaceMode::FacadeBlend) {
                        continue;
                    }
                    count += 1;
                    assert!(!draw.vertices.is_empty());
                    let secondary = draw.secondary.as_ref().unwrap();
                    let expected = if daylight { day.texels } else { night.texels };
                    let record = if daylight { day } else { night };
                    assert_eq!(
                        (secondary.width, secondary.height),
                        (record.width, record.height)
                    );
                    assert_eq!(
                        secondary.rgba.as_ref(),
                        expected,
                        "actual submitted secondary must use the correct row and representation"
                    );
                    assert!(secondary.mipmaps);
                    assert_eq!(secondary.uv.len(), draw.vertices.len());
                    let factor = (colors.sample(phase_for(daylight), 0).unwrap().diffuse & 255) * 2;
                    assert_eq!(
                        secondary.diffuse_alpha,
                        if daylight {
                            (factor / 6) as u8
                        } else {
                            (255 - factor) as u8
                        }
                    );
                    assert!(draw.mipmaps);
                    assert!(
                        bases
                            .textures
                            .iter()
                            .zip(&base_pixels)
                            .any(|(raw, pixels)| (draw.width, draw.height)
                                == (raw.width, raw.height)
                                && draw.rgba.as_ref() == *pixels),
                        "primary facade retains its stored archive texels"
                    );
                }
                assert!(count > 0, "fixture must submit actual facade geometry");
            }
        }
    }

    #[test]
    #[ignore = "requires player-supplied landscape texture collection"]
    fn landscape_preview_uses_dedicated_materials_at_day_and_night() {
        // Invented two-layer profile and placement, with player-supplied images.
        use crate::build_file::{BuildingLayer, ModelMatch, OutlinePoint};
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("EXE");
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let build_file = read("BUILD_FILE");
        let suncols = read("SUNCOLS");
        let layer = |extent, base, height| BuildingLayer {
            base,
            height,
            repetitions: 1,
            kind: 1,
            surface: 1,
            repeat_weight: 1,
            flags: 0,
            parameters: [0; 2],
            outline: [
                [0., 0.],
                [extent, 0.],
                [extent, extent],
                [0., extent],
                [0., 0.],
            ]
            .map(|position| OutlinePoint {
                position,
                attributes: [1, 0],
            })
            .to_vec(),
        };
        let building = SceneBuilding {
            spec: scene::BuildingSpec {
                block: "Invented garden".into(),
                lot: [0, 0, 3, 3],
                height: 3,
                kind: 2,
                variation: 0xabcd_1234,
                quality: 0,
                businesses: Vec::new(),
            },
            block_id: 0,
            center: [17., 23.],
            selected: ModelMatch {
                index: 0,
                transposed: false,
            },
            model_variants: 1,
            angle: 0.,
            mirror: false,
            canonical_size: [3, 3],
            layers: vec![layer(3., 0., 3.), layer(2., 3., 2.)],
        };
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let entry = index
            .find("gamedata2/landscapetextures/textures.gtd")
            .unwrap();
        let textures = TextureSet::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        for phase in [9, 21] {
            let scene = assemble(Request {
                build_file: &build_file,
                source: Source::Preview(building.clone()),
                original: Some(OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(phase),
                camera: None,
                width: 640,
                height: 480,
                animated: true,
            })
            .unwrap();
            let facade = scene
                .draws
                .iter()
                .find(|draw| draw.mode == SurfaceMode::FacadeBlend && !draw.vertices.is_empty())
                .unwrap();
            assert_eq!(facade.rgba.as_ref(), textures.textures[1].texels);
            assert!(facade.vertices.iter().all(|vertex| vertex[1] <= 3.5));
            for row in [
                crate::gameplay_values::render::LANDSCAPE_FLAT_ROOF,
                crate::gameplay_values::render::LANDSCAPE_SECOND_ROOF,
            ] {
                assert!(scene.draws.iter().any(|draw| draw.secondary.is_none()
                    && !draw.vertices.is_empty()
                    && draw.rgba.as_ref() == textures.textures[row].texels));
            }
        }
    }

    #[test]
    #[ignore = "requires original v1.4 building and material assets"]
    fn quoted_building_uses_world_pose_and_original_materials() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_MAP");
        let image = PeImage::parse(&executable).unwrap();
        let board = Board::from_v14(&image).unwrap();
        let file = BuildFile::parse(&build_file).unwrap();
        let spec = scene::parse_static_map(std::str::from_utf8(&map).unwrap())
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let building = SceneBuilding::resolve(spec, &board, &file).unwrap();
        let center = building.center;
        let result = assemble(Request {
            build_file: &build_file,
            source: Source::Preview(building),
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(9),
            camera: None,
            width: 1280,
            height: 960,
            animated: false,
        })
        .unwrap();
        assert_eq!(result.building_count, 1);
        assert_eq!(result.inspection_buildings.len(), 1);
        assert_eq!(
            result.inspection_buildings[0].translation,
            [center[0], 0.5, center[1]]
        );
        assert!(
            result.draws.iter().any(|draw| {
                !draw.vertices.is_empty()
                    && draw.width > 1
                    && draw.height > 1
                    && draw.rgba.len() == (draw.width * draw.height * 4) as usize
            }),
            "quoted building produced no textured geometry"
        );
    }

    #[test]
    #[ignore = "requires original scenery page observations and archive"]
    fn matches_native_dedicated_scenery_forced_miss_pages() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            ArchiveIndex::parse(&read("OPENMT2001_ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let bytes = read("OPENMT2001_NATIVE_SCENERY_PAGES");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSCDP02");
        assert_eq!((word(8), word(12), word(16)), (122, 122, 0x027f));
        let mut expected = BTreeMap::new();
        let mut at = 20;
        for _ in 0..word(8) {
            let name_len = word(at) as usize;
            let source_index = word(at + 4) as usize;
            assert_eq!(word(at + 8), 1, "native dedicated registration");
            at += 22; // source identity, group and six registration settings
            let name = std::str::from_utf8(&bytes[at..at + name_len]).unwrap();
            at += name_len;
            let entry = index.find(name).unwrap();
            let mut set = TextureSet::parse(
                &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap();
            let texture = &mut set.textures[source_index];
            texture.header[0] |= (entry.metadata[4] >> 16) & 2;
            assert!(dedicated_scenery_mipmaps(texture), "{name}");
            // #712: the preserved scenery probe explicitly converts inputs
            // before registration. This oracle covers that forced-miss path,
            // not the cache-hit materials submitted by assemble().
            assert_eq!(word(at), crate::texture::loader_flags(texture), "{name}");
            assert_eq!(
                (word(at + 4), word(at + 8)),
                (texture.width, texture.height)
            );
            let page = word(at + 12);
            assert_eq!((word(at + 16), word(at + 20)), (0, 0), "{name}");
            assert_eq!([word(at + 24), word(at + 28)], [1f32.to_bits(); 2]);
            assert_eq!([word(at + 32), word(at + 36)], [0; 2]);
            at += 40;
            let pixels = crate::texture::loader_pixels(texture);
            assert_eq!(pixels, bytes[at..at + pixels.len()], "{name}");
            at += pixels.len();
            let mut levels = vec![pixels];
            levels.extend(
                crate::texture::page_mipmaps(texture.width, texture.height, &levels[0]).unwrap(),
            );
            assert!(expected.insert(page, (texture.width, levels)).is_none());
        }
        for page in 0..word(12) {
            let (side, levels) = &expected[&page];
            assert_eq!((word(at + 8), word(at + 12)), (*side, *side));
            assert_eq!(word(at + 16) as usize, levels.len());
            at += 20;
            for level in levels {
                assert_eq!(level, &bytes[at..at + level.len()], "page {page}");
                at += level.len();
            }
        }
        assert_eq!(at, bytes.len());
    }

    #[test]
    #[ignore = "requires original intro scene assets and flyby track"]
    fn animated_reframe_matches_fresh_scene() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let track = read("OPENMT2001_INTRO_TRACK");
        let track = crate::flyby::Flyby::parse(&track).unwrap();
        let request = |frame, animated| Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(20),
            camera: Some(track.sample(frame).unwrap()),
            width: 1280,
            height: 960,
            animated,
        };
        let mut animated = assemble(request(1, true)).unwrap();
        for frame in [1, 1000, 6000] {
            animated.reframe(track.sample(frame).unwrap()).unwrap();
            let fresh = assemble(request(frame, false)).unwrap();
            assert_eq!(
                animated.camera.map(f32::to_bits),
                fresh.camera.map(f32::to_bits)
            );
            let active: Vec<_> = animated
                .draws
                .iter()
                .map(OwnedDraw::borrowed)
                .filter(|d| !d.vertices.is_empty())
                .collect();
            let expected: Vec<_> = fresh
                .draws
                .iter()
                .map(OwnedDraw::borrowed)
                .filter(|d| !d.vertices.is_empty())
                .collect();
            assert_eq!(active.len(), expected.len(), "frame {frame}");
            for (actual, expected) in active.iter().zip(&expected) {
                assert_eq!(actual.mode, expected.mode);
                assert_eq!(actual.view_projection, expected.view_projection);
                assert_eq!(
                    bytemuck::cast_slice::<_, u8>(actual.vertices),
                    bytemuck::cast_slice::<_, u8>(expected.vertices),
                    "frame {frame}, {:?}",
                    actual.mode
                );
                assert_eq!(actual.specular, expected.specular);
                assert_eq!(actual.diffuse_alpha, expected.diffuse_alpha);
                assert_eq!(
                    (actual.width, actual.height, actual.mipmaps),
                    (expected.width, expected.height, expected.mipmaps)
                );
                assert_eq!(actual.rgba, expected.rgba);
                match (&actual.secondary, &expected.secondary) {
                    (Some(actual), Some(expected)) => {
                        assert_eq!(actual.uv, expected.uv, "frame {frame}");
                        assert_eq!(actual.rgba, expected.rgba);
                    }
                    (None, None) => (),
                    _ => panic!("secondary surface changed"),
                }
            }
        }
    }

    #[test]
    #[ignore = "requires original winner flyby and scene assets"]
    fn winner_flyby_reframe_retains_all_sky_and_cloud_bands() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("EXE");
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let build_file = read("BUILD_FILE");
        let suncols = read("SUNCOLS");
        let map = read("INTRO_MAP");
        let bytes = std::fs::read(
            crate::fixtures::path("INSTALLER").join("Standard/Cut_scenes/win_cam.tm"),
        )
        .unwrap();
        let track = crate::flyby::Flyby::parse(&bytes).unwrap();
        let mut playback = crate::flyby::Playback::new(&track).unwrap();
        let mut scene = assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(21),
            camera: Some(playback.current()),
            width: 640,
            height: 480,
            animated: true,
        })
        .unwrap();
        let check = |scene: &Scene| {
            for mode in [SurfaceMode::Sky, SurfaceMode::Clouds] {
                let draw = scene.draws.iter().find(|draw| draw.mode == mode).unwrap();
                assert_eq!(draw.borrowed().vertices.len(), 16 * 384, "{mode:?}");
            }
        };
        check(&scene);
        for frame in [1, 37, 100, 399, track.frame_count() - 1] {
            playback.advance_to(frame - 1).unwrap();
            for fraction in [0., 0.5] {
                scene.reframe(playback.sample(fraction).unwrap()).unwrap();
                check(&scene);
            }
        }
    }

    #[cfg(any(feature = "capture", feature = "native"))]
    #[test]
    #[ignore = "requires original intro assets and a GPU adapter"]
    fn animated_environment_advances_on_normal_logic_ticks() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let track_bytes = read("OPENMT2001_INTRO_TRACK");
        let track = crate::flyby::Flyby::parse(&track_bytes).unwrap();
        let sample = track.sample(1).unwrap();
        let make_at = |phase, camera| {
            assemble(Request {
                build_file: &build_file,
                source: Source::Map(std::str::from_utf8(&map).unwrap()),
                original: Some(OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(phase),
                camera: Some(camera),
                width: 1280,
                height: 960,
                animated: true,
            })
            .unwrap()
        };
        let make = |phase| make_at(phase, sample);
        let mut scene = make(20);
        let cloud = scene
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::Clouds)
            .unwrap();
        let water_draw = scene
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::WaterFirst)
            .unwrap();
        let sky_draw = scene
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::Sky)
            .unwrap();
        let celestial = scene
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::Celestial)
            .unwrap();
        let layout = scene
            .draws
            .iter()
            .map(|draw| draw.vertices.len())
            .collect::<Vec<_>>();
        let first_uv = scene.draws[cloud].vertices[0][6..8].to_vec();
        let first_water_uv = scene.draws[water_draw].vertices[0][6..8].to_vec();
        // Original cold image starts cloud previous_tick at zero and effect
        // water previous_tick at FFFFFFFF. A restored clock is already loaded
        // before the first original world draw.
        let saved_tick = 12_345;
        scene.advance_environment(saved_tick, sample.eye).unwrap();
        scene.advance_daylight(6, 0, sample).unwrap();
        let morning_sky = scene.draws[sky_draw].vertices[384][3..6].to_vec();
        let morning_sun = scene.draws[celestial].vertices[0][..3].to_vec();
        let morning_fog = scene.fog.unwrap();
        let initial_water = scene.animation.as_ref().unwrap().multitexture.first;
        assert_eq!(initial_water.previous_tick, saved_tick);
        assert_eq!(initial_water.phase.to_bits(), 0f32.to_bits());
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(crate::render::Renderer::new(descriptor)).unwrap();
        let mut prepared = renderer
            .prepare(
                &scene
                    .draws
                    .iter()
                    .map(OwnedDraw::borrowed)
                    .collect::<Vec<_>>(),
                scene.camera,
                scene.fog,
            )
            .unwrap();
        let daylight_changed = scene.advance_daylight(6, 197, sample).unwrap();
        assert!(daylight_changed.contains(&sky_draw));
        assert!(daylight_changed.contains(&cloud));
        assert!(daylight_changed.contains(&water_draw));
        assert!(daylight_changed.contains(&celestial));
        assert_ne!(scene.draws[sky_draw].vertices[384][3..6], morning_sky);
        assert_ne!(scene.draws[celestial].vertices[0][..3], morning_sun);
        let later_fog = scene.fog.unwrap();
        assert_ne!(
            (
                later_fog.color,
                later_fog.start.to_bits(),
                later_fog.end.to_bits()
            ),
            (
                morning_fog.color,
                morning_fog.start.to_bits(),
                morning_fog.end.to_bits()
            )
        );
        for index in daylight_changed {
            let draw = &scene.draws[index];
            renderer
                .update_dynamic_surface(
                    &mut prepared,
                    index,
                    &draw.borrowed(),
                    draw.view_projection.unwrap_or(scene.camera),
                    scene.fog,
                )
                .unwrap();
        }
        for (index, draw) in scene.draws.iter().enumerate() {
            renderer
                .update_camera(
                    &prepared,
                    index,
                    draw.view_projection.unwrap_or(scene.camera),
                    scene.fog,
                )
                .unwrap();
        }
        // Since #379 the lamp and road halo billboards (and, since #429, the
        // lamp pools) are refilled from the night threshold whenever daylight
        // changes, so their vertex counts follow the phase 20 -> 6 change above.
        // Every other draw keeps its assembled topology through daylight, and
        // all draws, halos included, keep it through the environment ticks.
        let night_lights = |mode| {
            matches!(
                mode,
                SurfaceMode::LightHalos | SurfaceMode::LightPoolVolume | SurfaceMode::LightPoolGlow
            )
        };
        for (index, draw) in scene.draws.iter().enumerate() {
            if !night_lights(draw.mode) {
                assert_eq!(draw.vertices.len(), layout[index], "draw {index}");
            }
        }
        let layout = scene
            .draws
            .iter()
            .map(|draw| draw.vertices.len())
            .collect::<Vec<_>>();
        for tick in [
            saved_tick,
            saved_tick + 25,
            saved_tick + 50,
            saved_tick + 50,
            saved_tick + 100,
        ] {
            let changed = scene.advance_environment(tick, sample.eye).unwrap();
            for index in changed {
                let draw = &scene.draws[index];
                renderer
                    .update_dynamic_surface(
                        &mut prepared,
                        index,
                        &draw.borrowed(),
                        draw.view_projection.unwrap_or(scene.camera),
                        scene.fog,
                    )
                    .unwrap();
            }
            assert_eq!(
                scene
                    .draws
                    .iter()
                    .map(|draw| draw.vertices.len())
                    .collect::<Vec<_>>(),
                layout
            );
        }
        assert_ne!(scene.draws[cloud].vertices[0][6..8], first_uv);
        assert_ne!(scene.draws[water_draw].vertices[0][6..8], first_water_uv);
        let motion = scene.animation.as_ref().unwrap().clouds.as_ref().unwrap().1;
        assert_eq!(motion.previous_tick, saved_tick + 100);
        let water = scene.animation.as_ref().unwrap().multitexture.first;
        assert_eq!(water.previous_tick, saved_tick + 100);
        scene.reframe(track.sample(1000).unwrap()).unwrap();
        assert_eq!(
            scene
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .phase
                .to_bits(),
            water.phase.to_bits()
        );
        let mut refreshed = make(20);
        refreshed.retain_environment(&scene).unwrap();
        refreshed.advance_daylight(6, 197, sample).unwrap();
        assert_eq!(
            refreshed.draws[sky_draw].vertices[384][3..6],
            scene.draws[sky_draw].vertices[384][3..6]
        );
        assert_eq!(
            refreshed.draws[cloud].diffuse_alpha,
            scene.draws[cloud].diffuse_alpha
        );
        assert_eq!(
            refreshed
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .phase
                .to_bits(),
            water.phase.to_bits()
        );
        assert_eq!(
            refreshed
                .animation
                .as_ref()
                .unwrap()
                .clouds
                .as_ref()
                .unwrap()
                .2,
            scene.animation.as_ref().unwrap().clouds.as_ref().unwrap().2
        );
        refreshed
            .advance_environment(saved_tick + 125, sample.eye)
            .unwrap();
        assert_eq!(
            refreshed
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .previous_tick,
            saved_tick + 125
        );
        assert_ne!(
            refreshed
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .phase
                .to_bits(),
            water.phase.to_bits()
        );
        // Retained GPU surfaces can switch all effects/detail combinations
        // without rebuilding the city or changing the fixed pass order.
        for (enabled, detail, expected) in [
            (false, 0, &[SurfaceMode::WaterFallback][..]),
            (false, 2, &[SurfaceMode::WaterFallback][..]),
            (true, 0, &[SurfaceMode::WaterFirst][..]),
            (
                true,
                1,
                &[SurfaceMode::WaterFirst, SurfaceMode::WaterQuality][..],
            ),
            (
                true,
                2,
                &[SurfaceMode::WaterFirst, SurfaceMode::WaterQuality][..],
            ),
        ] {
            let changed = scene.apply_water_options(enabled, detail).unwrap();
            let active = scene
                .draws
                .iter()
                .filter(|draw| {
                    matches!(
                        draw.mode,
                        SurfaceMode::WaterFallback
                            | SurfaceMode::WaterFirst
                            | SurfaceMode::WaterQuality
                    ) && !draw.borrowed().vertices.is_empty()
                })
                .map(|draw| draw.mode)
                .collect::<Vec<_>>();
            assert_eq!(active, expected);
            let updates = changed
                .into_iter()
                .map(|i| (i, scene.draws[i].borrowed()))
                .collect::<Vec<_>>();
            renderer
                .update_dynamic_vertices_batch(&mut prepared, &updates)
                .unwrap();
            assert!(
                scene
                    .apply_water_options(enabled, detail)
                    .unwrap()
                    .is_empty()
            );
        }
        let quality_draw = scene
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::WaterQuality)
            .unwrap();
        let uv = scene.draws[quality_draw]
            .secondary
            .as_ref()
            .unwrap()
            .uv
            .clone();
        scene
            .advance_environment(saved_tick + 150, sample.eye)
            .unwrap();
        assert_ne!(scene.draws[quality_draw].secondary.as_ref().unwrap().uv, uv);
        assert_eq!(
            scene
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .quality
                .previous_tick,
            saved_tick + 150
        );
        let mut daytime = make(12);
        let stars = daytime
            .draws
            .iter()
            .position(|draw| draw.mode == SurfaceMode::Stars)
            .unwrap();
        let mut day_prepared = renderer
            .prepare(
                &daytime
                    .draws
                    .iter()
                    .map(OwnedDraw::borrowed)
                    .collect::<Vec<_>>(),
                daytime.camera,
                daytime.fog,
            )
            .unwrap();
        daytime.reframe(sample).unwrap();
        assert_eq!(daytime.draws[stars].active_vertices, Some(0));
        let night_changed = daytime.advance_daylight(20, 0, sample).unwrap();
        assert_eq!(
            daytime.draws[stars].active_vertices,
            Some(daytime.draws[stars].vertices.len())
        );
        assert!(night_changed.contains(&stars));
        renderer
            .update_dynamic_surface(
                &mut day_prepared,
                stars,
                &daytime.draws[stars].borrowed(),
                daytime.draws[stars].view_projection.unwrap(),
                daytime.fog,
            )
            .unwrap();
        let capacity = daytime.draws[stars].vertices.len();
        assert!(capacity > 0);
        let original_stars = daytime.draws[stars].vertices.clone();
        let water_before = daytime
            .animation
            .as_ref()
            .unwrap()
            .multitexture
            .first
            .phase
            .to_bits();
        for detail in [0, 2, 1, 2, 255, 2] {
            // Match the menu owner: generic camera update, then policy, then
            // one retained upload. A masked count must not destroy capacity.
            let mut changed = daytime.reframe(sample).unwrap();
            changed.extend(daytime.apply_normal_star_detail(detail, sample).unwrap());
            changed.sort_unstable();
            changed.dedup();
            assert_eq!(
                daytime.draws[stars].active_vertices,
                Some(if detail == 2 { capacity } else { 0 })
            );
            assert_eq!(daytime.draws[stars].vertices, original_stars);
            let updates = changed
                .into_iter()
                .map(|index| (index, daytime.draws[index].borrowed()))
                .collect::<Vec<_>>();
            renderer
                .update_dynamic_vertices_batch(&mut day_prepared, &updates)
                .unwrap();
            assert!(
                daytime
                    .apply_normal_star_detail(detail, sample)
                    .unwrap()
                    .is_empty()
            );
        }
        assert_eq!(
            daytime
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .phase
                .to_bits(),
            water_before
        );
        // Animated assembly reserves the complete catalog even when no sky
        // strips are initially visible. Exercise prepare -> zero -> full on
        // the same prepared scene, not a rebuilt replacement.
        let downward = crate::flyby::CameraSample {
            eye: [0., 200., 0.],
            target: [0., 0., 1.],
            up: [0., 1., 0.],
            ..sample
        };
        assert_eq!(
            crate::sky::visible_strips(
                crate::sky::upper_view_angle(
                    downward.eye,
                    downward.target,
                    downward.up,
                    downward.vertical_fov
                )
                .unwrap()
            )
            .unwrap(),
            0
        );
        let mut initially_down = make_at(20, downward);
        let down_stars = initially_down
            .draws
            .iter()
            .position(|d| d.mode == SurfaceMode::Stars)
            .unwrap();
        assert_eq!(initially_down.draws[down_stars].vertices.len(), capacity);
        let mut down_prepared = renderer
            .prepare(
                &initially_down
                    .draws
                    .iter()
                    .map(OwnedDraw::borrowed)
                    .collect::<Vec<_>>(),
                initially_down.camera,
                initially_down.fog,
            )
            .unwrap();
        for (camera, expected) in [
            (downward, 0),
            (sample, capacity),
            (downward, 0),
            (sample, capacity),
        ] {
            let mut changed = initially_down.reframe(camera).unwrap();
            changed.extend(initially_down.apply_normal_star_detail(2, camera).unwrap());
            changed.sort_unstable();
            changed.dedup();
            assert_eq!(
                initially_down.draws[down_stars].active_vertices,
                Some(expected)
            );
            let updates = changed
                .into_iter()
                .map(|index| (index, initially_down.draws[index].borrowed()))
                .collect::<Vec<_>>();
            renderer
                .update_dynamic_vertices_batch(&mut down_prepared, &updates)
                .unwrap();
        }
        // Same-hour replacement retains environment but installs a fresh scene;
        // the city owner reapplies its selected Detail before presentation.
        let mut replacement = make(20);
        replacement.retain_environment(&daytime).unwrap();
        replacement.advance_daylight(20, 0, sample).unwrap();
        replacement.apply_normal_star_detail(1, sample).unwrap();
        let replacement_stars = replacement
            .draws
            .iter()
            .position(|d| d.mode == SurfaceMode::Stars)
            .unwrap();
        assert_eq!(
            replacement.draws[replacement_stars].active_vertices,
            Some(0)
        );
        replacement.apply_normal_star_detail(2, sample).unwrap();
        assert_eq!(
            replacement.draws[replacement_stars].active_vertices,
            Some(replacement.draws[replacement_stars].vertices.len())
        );
        assert_eq!(
            replacement
                .animation
                .as_ref()
                .unwrap()
                .multitexture
                .first
                .phase
                .to_bits(),
            water_before
        );
        daytime.advance_daylight(12, 0, sample).unwrap();
        for detail in [0, 1, 2] {
            daytime.apply_normal_star_detail(detail, sample).unwrap();
            assert_eq!(daytime.draws[stars].active_vertices, Some(0));
        }
    }
}

#[cfg(test)]
mod temporal_city_lighting_regressions {
    use super::*;

    #[test]
    fn generated_detail_lighting_follows_day_night_and_descriptor_rotation() {
        // Invented TGA pixels, geometry, marker positions and descriptor yaw.
        // Row offsets and marker byte ranges follow the sun-colour file parser.
        let (width, height) = (400usize, 200usize);
        let mut pixels = vec![0; 18 + width * height * 4];
        pixels[2] = 2;
        pixels[12..14].copy_from_slice(&(width as u16).to_le_bytes());
        pixels[14..16].copy_from_slice(&(height as u16).to_le_bytes());
        pixels[16] = 32;
        pixels[17] = 8;
        for (row, daytime, nighttime) in [(33, 0x908070u32, 0x302040u32), (65, 0x403020, 0x101018)]
        {
            for sample in 0..width {
                let at = 18 + ((height - row) * width + sample) * 4;
                let colour = if sample < 200 { daytime } else { nighttime };
                pixels[at..at + 4].copy_from_slice(&colour.to_le_bytes());
            }
        }
        let markers = 18 + (height - 97) * width * 4;
        pixels[markers + 17 * 4] = 64;
        pixels[markers + 263 * 4] = 192;
        let colors = Arc::new(crate::lighting::SunColors::parse(&pixels).unwrap());
        let normal = [0., 0., 1.];
        let pose = crate::street_furniture::Pose {
            position: [4., 2., 9.],
            yaw: 73.,
        };
        let page = || {
            let mut draw =
                OwnedDraw::texture_page(SurfaceMode::StaticLit, 1, 1, Arc::from([83; 4]));
            draw.vertices = vec![[1., 2., 3., 1., 1., 1., 0., 0.]; 3];
            draw.specular = Some(vec![[0.; 3]; 3]);
            draw
        };
        let mut scene = Scene {
            draws: vec![page(), page()],
            descriptor_spans: Vec::new(),
            camera: [0.; 16],
            world_size: [320., 240.],
            fog: None,
            building_count: 0,
            city_structures: Vec::new(),
            category_model_heights: BTreeMap::new(),
            inspection_buildings: Vec::new(),
            saved_category_owners: None,
            saved_business_catalog: None,
            saved_commodity_rows: None,
            saved_players: Vec::new(),
            vertex_count: 6,
            diagnostics: Vec::new(),
            animation: Some(Animation {
                effects_enabled: true,
                draw_distance_scale: 1.,
                original_fog: None,
                fog_enabled: false,
                width: 320,
                height: 240,
                facades: Vec::new(),
                facade_material: None,
                facade_uv_stamp: None,
                facade_images: None,
                lighting: Vec::new(),
                light_table: LightKeyTable::new(),
                water_meshes: Vec::new(),
                water: crate::water::WaterPhase {
                    previous_tick: 0,
                    phase: 0.,
                },
                multitexture: Phases::fresh(),
                camera: [0.; 3],
                environment_tick: 0,
                sky: None,
                suncolors: Some(colors.clone()),
                daylight_time: Some((8, 0)),
                clouds: None,
            }),
            runtime_patches: None,
            ground_colors: [0; 2],
            street_furniture: Vec::new(),
            street_furniture_era: 0,
            street_furniture_detail: 0,
            halos: None,
            station_details: Vec::new(),
            road_pages: Vec::new(),
            road_era: None,
        };
        let untouched = scene.draws[0].vertices.clone();
        scene
            .retain_detail_lighting(vec![DetailLighting {
                draw: 1,
                normals: vec![normal; 3],
                pose,
            }])
            .unwrap();
        scene.draws.extend([page(), page()]);
        scene.animation.as_mut().unwrap().camera = camera().eye;
        let light = colors.sample(8, 0).unwrap();
        let eye = crate::lighting::eye_direction(camera().eye, [0.; 3]).unwrap();
        let shiny_normal = crate::lighting::specular_half_vector(light.direction, eye);
        let matrix = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]];
        scene
            .retain_model_detail_lighting(vec![
                ModelDetailLighting {
                    draw: 2,
                    start: 0,
                    normals: vec![[0., 1., 0.]; 3],
                    matrix,
                    view_specular: false,
                },
                ModelDetailLighting {
                    draw: 3,
                    start: 0,
                    normals: vec![shiny_normal; 3],
                    matrix,
                    view_specular: true,
                },
            ])
            .unwrap();
        assert_ne!(
            &scene.draws[2].vertices[0][3..6],
            &[1.; 3],
            "new static details must be shaded immediately"
        );
        let static_before = scene.draws[2].vertices.clone();
        scene.advance_daylight(8, 512, camera()).unwrap();
        assert_ne!(
            scene.draws[2].vertices, static_before,
            "static details must change within the hour"
        );
        scene.advance_daylight(8, 0, camera()).unwrap();
        let shine = scene.draws[3].specular.clone();
        let moved = crate::flyby::CameraSample {
            eye: [-600., 400., -600.],
            ..camera()
        };
        scene.reframe(moved).unwrap();
        assert_ne!(
            scene.draws[3].specular, shine,
            "utility highlights must follow the camera at the same clock sample"
        );
        scene.reframe(camera()).unwrap();
        assert_eq!(scene.draws[3].specular, shine);
        let first_day = scene.draws[1].vertices.clone();
        for time in [(8, 0), (21, 0), (21, 37), (8, 0)] {
            let before = scene.draws[1].vertices.clone();
            let changed = scene.advance_daylight(time.0, time.1, camera()).unwrap();
            // A draw is reported exactly when its colours moved.
            assert_eq!(changed.contains(&1), scene.draws[1].vertices != before);
            if time == (21, 0) {
                assert!(changed.contains(&1), "dusk differs from morning");
            }
            let light = colors.sample(time.0, time.1).unwrap();
            let palette = crate::lighting::Palette::new(
                light.diffuse,
                light.ambient,
                light.diffuse,
                0,
                light.scale,
            );
            let expected = palette
                .shade_static(normal, pose.sunlight(light.direction))
                .unwrap();
            for (vertex, specular) in scene.draws[1]
                .vertices
                .iter()
                .zip(scene.draws[1].specular.as_ref().unwrap())
            {
                assert_eq!(vertex[3..6], rgb(expected[0]));
                assert_eq!(*specular, rgb(expected[1]));
                assert_eq!(vertex[..3], untouched[0][..3]);
                assert_ne!(vertex[3..6], [1.; 3]);
            }
            if time == (8, 0) {
                assert_eq!(scene.draws[1].vertices, first_day);
            } else {
                assert_ne!(scene.draws[1].vertices, first_day);
            }
            assert_eq!(scene.draws[0].vertices, untouched);
        }
    }

    fn read(key: &str) -> Vec<u8> {
        std::fs::read(crate::fixtures::path(key)).unwrap()
    }
    fn word(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }
    fn rgb(color: u32) -> [f32; 3] {
        [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
    }
    fn camera() -> crate::flyby::CameraSample {
        crate::flyby::CameraSample {
            eye: [600., 400., 600.],
            target: [0., 0., 0.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        }
    }

    /// Bit patterns of every diffuse and specular colour a draw carries.
    fn lit_colours(draw: &OwnedDraw) -> Vec<[u32; 6]> {
        let specular = draw.specular.as_ref().unwrap();
        draw.vertices
            .iter()
            .zip(specular)
            .map(|(vertex, shine)| {
                [
                    vertex[3].to_bits(),
                    vertex[4].to_bits(),
                    vertex[5].to_bits(),
                    shine[0].to_bits(),
                    shine[1].to_bits(),
                    shine[2].to_bits(),
                ]
            })
            .collect()
    }

    // Expected colors come from retained ORIGINAL 4f2580 output words, never
    // a second modern assembly or modern Palette/shade_static calculation.
    fn assert_native_normal_colors(
        scene: &Scene,
        observations: &[u8],
        row: usize,
        owner: Option<usize>,
    ) -> usize {
        let count = word(observations, 12) as usize;
        let start = 16 + row * (12 + count * 20) + 12;
        let mut matched = 0;
        for span in &scene.animation.as_ref().unwrap().lighting {
            if owner.is_some_and(|owner| !span.runtime.is_some_and(|(slot, _)| slot == owner)) {
                continue;
            }
            if span.runtime.is_some_and(|(_, pose)| pose.scale != [1.; 3]) {
                continue;
            }
            let CityLightingInputs::Normals(normals) = &span.inputs else {
                continue;
            };
            for (offset, &normal) in normals.iter().enumerate() {
                for i in 0..count {
                    let at = start + i * 20;
                    let source = std::array::from_fn::<_, 3, _>(|axis| {
                        f32::from_bits(word(observations, at + axis * 4))
                    });
                    if source != normal {
                        continue;
                    }
                    let draw = &scene.draws[span.draw];
                    assert_eq!(
                        &draw.vertices[span.start + offset][3..6],
                        &rgb(word(observations, at + 12)),
                        "row {row}, draw {}",
                        span.draw
                    );
                    assert_eq!(
                        draw.specular.as_ref().unwrap()[span.start + offset],
                        rgb(word(observations, at + 16)),
                        "row {row}, draw {}",
                        span.draw
                    );
                    matched += 1;
                }
            }
        }
        assert!(
            matched > 0,
            "fixture must contain actual city normals covered by original output"
        );
        matched
    }

    #[test]
    #[ignore = "requires supplied original city inputs and retained native-lighting fixtures"]
    fn retained_city_colors_follow_original_within_hour_observations() {
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let native_path = crate::fixtures::path("NATIVE_LIGHTING");
        let native = std::fs::read(&native_path).unwrap();
        let vertices = std::fs::read(crate::fixtures::path("NATIVE_LIGHTING_VERTICES")).unwrap();
        assert_eq!(&native[..8], b"MTLIGHT3");
        assert_eq!(&vertices[..8], b"MTLITV01");
        assert_eq!(word(&native, 8), word(&vertices, 8));
        let camera = camera();
        let mut scene = assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(20),
            camera: Some(camera),
            width: 1280,
            height: 960,
            animated: true,
        })
        .unwrap();
        // A separately owned precolored surface can share StaticOpaque mode;
        // selection by pipeline alone would incorrectly recolor this sentinel.
        let mut precolored = OwnedDraw::texture_page(
            SurfaceMode::StaticOpaque,
            1,
            1,
            Arc::from([255u8; 4].as_slice()),
        );
        precolored
            .vertices
            .push([1., 2., 3., 0.1, 0.2, 0.3, 0.4, 0.5]);
        precolored.specular.as_mut().unwrap().push([0.; 3]);
        let precolored_index = scene.draws.len();
        scene.draws.push(precolored.clone());
        let original_draws = scene.draws.clone();
        assert!(scene.animation.as_ref().unwrap().lighting.iter().any(|span|
            matches!(span.inputs, CityLightingInputs::Constant { count, .. } if count != 0)),
            "fixture must contain actual constant-color pavement");
        let mut previous = None;
        let mut within_hour_changes = 0;
        let mut reported_colour_moves = 0;
        for row in 0..word(&native, 8) as usize {
            let at = 12 + row * (60 + 768 * 4);
            let time = (word(&native, at), word(&native, at + 4));
            // Colour-only relights report just the draws whose colours moved,
            // so snapshot the lit draws to know which ones must be reported.
            let lit_before = scene
                .animation
                .as_ref()
                .unwrap()
                .lighting
                .iter()
                .filter(|span| !matches!(span.inputs, CityLightingInputs::Constant { .. }))
                .map(|span| (span.draw, lit_colours(&scene.draws[span.draw])))
                .collect::<std::collections::BTreeMap<_, _>>();
            let changed = scene.advance_daylight(time.0, time.1, camera).unwrap();
            assert_native_normal_colors(&scene, &vertices, row, None);
            for (&draw, before) in &lit_before {
                if lit_colours(&scene.draws[draw]) != *before {
                    reported_colour_moves += 1;
                    assert!(
                        changed.contains(&draw),
                        "row {row}: draw {draw} changed colours but was not reported"
                    );
                }
            }
            if previous.is_some_and(|(phase, _)| phase == time.0) {
                within_hour_changes += 1;
            }
            previous = Some(time);
            let state = scene.animation.as_ref().unwrap();
            assert!(
                !state.facades.is_empty(),
                "fixture must exercise facade material ownership"
            );
            for span in &state.lighting {
                let draw = &scene.draws[span.draw];
                match &span.inputs {
                    CityLightingInputs::Normals(_)
                    | CityLightingInputs::OrientedNormals { .. }
                    | CityLightingInputs::ModelNormals { .. } => {
                        // Colours matching the original were checked above;
                        // reporting of moved draws is checked via `lit_before`.
                    }
                    CityLightingInputs::Constant { count, .. } => {
                        let end = span.start + *count;
                        assert_eq!(
                            &draw.vertices[span.start..end],
                            &original_draws[span.draw].vertices[span.start..end]
                        );
                        assert_eq!(
                            &draw.specular.as_ref().unwrap()[span.start..end],
                            &original_draws[span.draw].specular.as_ref().unwrap()[span.start..end]
                        );
                    }
                }
            }
            // Independent original selector instructions 4b7d9f..4b7e3b:
            // low-byte*2, threshold127, night26/255-factor, day0/factor/6.
            let factor = (word(&native, at + 8) & 255) * 2;
            let daytime = factor >= 127;
            let expected = &state.facade_images.as_ref().unwrap()[if daytime { 0 } else { 1 }];
            for (index, inputs) in &state.facades {
                let secondary = scene.draws[*index].secondary.as_ref().unwrap();
                assert_eq!(secondary.rgba, expected.rgba);
                assert_eq!(
                    (secondary.width, secondary.height),
                    (expected.width, expected.height)
                );
                assert_eq!(
                    secondary.diffuse_alpha,
                    if daytime {
                        (factor / 6) as u8
                    } else {
                        (255 - factor) as u8
                    }
                );
                if !daytime {
                    assert_eq!(
                        secondary.uv,
                        inputs.iter().map(|(_, uv)| *uv).collect::<Vec<_>>()
                    );
                }
            }
            assert_eq!(scene.draws[precolored_index].vertices, precolored.vertices);
            assert_eq!(scene.draws[precolored_index].specular, precolored.specular);
            assert!(!changed.contains(&precolored_index));
            for (index, draw) in scene.draws.iter().enumerate() {
                if !matches!(
                    draw.mode,
                    SurfaceMode::StaticOpaque | SurfaceMode::StaticLit | SurfaceMode::FacadeBlend
                ) {
                    continue;
                }
                assert_eq!(draw.vertices.len(), original_draws[index].vertices.len());
                for (after, before) in draw.vertices.iter().zip(&original_draws[index].vertices) {
                    assert_eq!(&after[..3], &before[..3]);
                    assert_eq!(&after[6..], &before[6..]);
                }
                assert!(Arc::ptr_eq(&draw.rgba, &original_draws[index].rgba));
            }
            assert!(
                scene
                    .advance_daylight(time.0, time.1, camera)
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(
            within_hour_changes > 0,
            "must cover real same-phase 0/197 native pairs"
        );
        assert!(
            reported_colour_moves > 0,
            "must cover relights that move the retained colours"
        );
    }

    #[test]
    #[ignore = "requires supplied original save/assets and retained native-lighting fixtures"]
    fn temporal_palette_and_pose_owner_remain_coherent_in_both_orders() {
        let executable = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let save_bytes = read("OPENMT2001_SAVE_ONE");
        let native_path = crate::fixtures::path("NATIVE_LIGHTING");
        let native = std::fs::read(&native_path).unwrap();
        let observations =
            std::fs::read(crate::fixtures::path("NATIVE_LIGHTING_VERTICES")).unwrap();
        let save = crate::save::SaveFile::parse(&save_bytes).unwrap();
        let board = Board::from_v14(&PeImage::parse(&executable).unwrap()).unwrap();
        let file = BuildFile::parse(&build_file).unwrap();
        let mut records = vec![[0u8; 0x394]; 600];
        for saved in save.buildings().unwrap() {
            let building = SceneBuilding::from_saved(&saved, &board, &file).unwrap();
            let record = &mut records[saved.slot];
            record[..0x40].copy_from_slice(saved.bytes);
            record[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
            let category =
                crate::building_geometry::V14_CATEGORY_BASE + saved.category as u32 * 0x17c;
            record[0x40..0x44].copy_from_slice(&category.to_le_bytes());
            record[0x170..0x174].copy_from_slice(&1u32.to_le_bytes());
            for (axis, value) in [building.center[0], 0.5, building.center[1]]
                .into_iter()
                .enumerate()
            {
                record[0x58 + axis * 4..0x5c + axis * 4].copy_from_slice(&value.to_le_bytes());
                record[0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&1f32.to_le_bytes());
            }
        }
        let mut scene = assemble(Request {
            build_file: &build_file,
            source: Source::RuntimeBuildings {
                records: &records,
                category_base: crate::building_geometry::V14_CATEGORY_BASE,
            },
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(20),
            camera: Some(camera()),
            width: 1280,
            height: 960,
            animated: true,
        })
        .unwrap();
        let slot = records.iter().position(|row| row[0x3f] != 0).unwrap();
        let row_for = |phase, counter| {
            (0..word(&native, 8) as usize)
                .find(|&row| {
                    let at = 12 + row * (60 + 768 * 4);
                    (word(&native, at), word(&native, at + 4)) == (phase, counter)
                })
                .unwrap()
        };
        scene.advance_daylight(6, 197, camera()).unwrap();
        let mut moved = records.clone();
        moved[slot][0x58..0x5c].copy_from_slice(&700f32.to_le_bytes());
        let changed = scene
            .patch_runtime_poses(&records, &moved)
            .unwrap()
            .unwrap();
        assert!(!changed.is_empty());
        assert_native_normal_colors(&scene, &observations, row_for(6, 197), Some(slot));
        // A scale update must be retained for the NEXT temporal relight too.
        let mut shrunk = moved.clone();
        for axis in 0..3 {
            shrunk[slot][0x70 + axis * 4..0x74 + axis * 4].copy_from_slice(&0.5f32.to_le_bytes());
        }
        scene.patch_runtime_poses(&moved, &shrunk).unwrap().unwrap();
        for span in &scene.animation.as_ref().unwrap().lighting {
            if let Some((owner, pose)) = span.runtime
                && owner == slot
            {
                assert_eq!(pose.scale, [0.5; 3]);
            }
        }
        scene.advance_daylight(7, 0, camera()).unwrap();
        // Use the retained ORIGINAL palette words and direction, plus the
        // independently traced 4f2390/4f2580 scalar protocol. No modern palette
        // construction or shade_static call supplies these scaled expectations.
        let palette_at = 12 + row_for(7, 0) * (60 + 768 * 4);
        let original_sun: [f32; 3] =
            std::array::from_fn(|axis| f32::from_bits(word(&native, palette_at + 28 + axis * 4)));
        let mut scaled_vertices = 0;
        for span in &scene.animation.as_ref().unwrap().lighting {
            let Some((owner, pose)) = span.runtime else {
                continue;
            };
            if owner != slot {
                continue;
            }
            let CityLightingInputs::Normals(normals) = &span.inputs else {
                continue;
            };
            let mut vector: [f32; 3] = std::array::from_fn(|axis| {
                (f64::from(original_sun[axis]) * f64::from(pose.scale[axis])) as f32
            });
            vector[2] = -vector[2];
            vector = vector.map(|value| (f64::from(value) * 127.) as f32);
            for (offset, normal) in normals.iter().enumerate() {
                let dot = (f64::from(vector[0]) * f64::from(normal[0])
                    + f64::from(vector[1]) * f64::from(normal[1]))
                    + f64::from(vector[2]) * f64::from(normal[2]);
                let index = (dot.round_ties_even() as i32 + 127) as usize;
                let primary = word(&native, palette_at + 60 + index * 4);
                let secondary_index = ((primary as i32 >> 24) + 127) as usize;
                let shine = word(&native, palette_at + 60 + 256 * 4 + secondary_index * 4);
                let draw = &scene.draws[span.draw];
                assert_eq!(&draw.vertices[span.start + offset][3..6], &rgb(primary));
                assert_eq!(
                    draw.specular.as_ref().unwrap()[span.start + offset],
                    rgb(shine)
                );
                scaled_vertices += 1;
            }
        }
        assert!(scaled_vertices > 0);
        scene.patch_runtime_poses(&shrunk, &moved).unwrap().unwrap();
        assert_native_normal_colors(&scene, &observations, row_for(7, 0), Some(slot));
    }
}

#[cfg(test)]
#[path = "render_scene/relight_tests.rs"]
mod relight_tests;

#[cfg(test)]
#[path = "render_scene/owned_draw_tests.rs"]
mod owned_draw_tests;

#[cfg(test)]
#[path = "render_scene/street_furniture_tests.rs"]
mod street_furniture_tests;

#[cfg(test)]
#[path = "render_scene/city_structures_tests.rs"]
mod city_structures_tests;

#[cfg(test)]
#[path = "render_scene/light_halos_tests.rs"]
mod light_halos_tests;

#[cfg(test)]
#[path = "render_scene/road_era_tests.rs"]
mod road_era_tests;

#[cfg(test)]
#[path = "render_scene/draw_distance_tests.rs"]
mod draw_distance_tests;

#[cfg(test)]
#[path = "render_scene/effects_tests.rs"]
mod effects_tests;

#[cfg(test)]
#[path = "render_scene/facade_effects_tests.rs"]
mod facade_effects_tests;

#[cfg(test)]
#[path = "render_scene/static_cache_tests.rs"]
mod static_cache_tests;

#[cfg(any(test, feature = "test-support"))]
impl Scene {
    /// Empty animated scene for CPU lighting and retained-layer regressions.
    pub fn lighting_test_fixture(
        colors: crate::lighting::SunColors,
        phase: u32,
        counter: u32,
        camera: crate::flyby::CameraSample,
    ) -> Result<Self, String> {
        let mut scene = Self::routing_test_fixture();
        scene.world_size = [640., 480.];
        scene.animation = Some(Animation {
            effects_enabled: true,
            draw_distance_scale: 1.,
            original_fog: None,
            fog_enabled: false,
            width: 640,
            height: 480,
            facades: Vec::new(),
            facade_material: None,
            facade_uv_stamp: None,
            facade_images: None,
            lighting: Vec::new(),
            light_table: LightKeyTable::new(),
            water_meshes: Vec::new(),
            water: crate::water::WaterPhase {
                previous_tick: 0,
                phase: 0.,
            },
            multitexture: Phases::fresh(),
            camera: camera.eye,
            environment_tick: 0,
            sky: None,
            suncolors: Some(Arc::new(colors)),
            daylight_time: None,
            clouds: None,
        });
        scene.advance_daylight(phase, counter, camera)?;
        scene.reframe(camera)?;
        Ok(scene)
    }

    pub fn routing_test_fixture() -> Self {
        Self {
            draws: Default::default(),
            descriptor_spans: Default::default(),
            camera: Default::default(),
            world_size: Default::default(),
            fog: Default::default(),
            building_count: Default::default(),
            city_structures: Default::default(),
            category_model_heights: Default::default(),
            inspection_buildings: Default::default(),
            saved_category_owners: Default::default(),
            saved_business_catalog: Default::default(),
            saved_commodity_rows: Default::default(),
            saved_players: Default::default(),
            vertex_count: Default::default(),
            diagnostics: Default::default(),
            animation: Default::default(),
            runtime_patches: Default::default(),
            ground_colors: Default::default(),
            street_furniture: Default::default(),
            street_furniture_era: Default::default(),
            street_furniture_detail: Default::default(),
            halos: Default::default(),
            station_details: Default::default(),
            road_pages: Default::default(),
            road_era: Default::default(),
        }
    }
}
