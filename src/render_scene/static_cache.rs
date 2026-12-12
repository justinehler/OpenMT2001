//! Static assembly caches retained across city scene rebuilds.
//!
//! Building and business changes trigger a full scene rebuild on the worker
//! thread, even though the board, materials, archive index, scenery meshes,
//! FontPanels celestial atlas, sky/star tables, and static halo assets depend
//! only on immutable source files and the board style. Each sub-cache below is
//! keyed independently on its true invariant inputs (including exact byte
//! digests of every archive range it reads) so changing any source file, board
//! style, or panel display width cleanly invalidates and rebuilds that cache,
//! while camera- and hour-dependent state (projections, daylight shading,
//! celestial quads, water, and halo fills) is always computed fresh.

use super::{
    DescriptorId, DescriptorSpan, InspectionObject, ROADS_MESH, dedicated_scenery_mipmaps,
    open_image, park_railings, station_details,
};
use crate::{
    archive::ArchiveIndex,
    board::Board,
    board_style::Style,
    build_file::BuildFile,
    game_data::GameDataStore,
    light_halos::StaticHaloAssets,
    material::BuildingMaterials,
    mesh::CachedMesh,
    panels::FontPanels,
    scene::SceneBuilding,
    street_furniture::{self, Kind, Pose},
    texture::TextureSet,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, OnceLock},
};

const BASE_TEXTURE_PATHS: [&str; 3] = [
    "gamedata2/buildtextures/textures.gtd",
    "gamedata2/rooftextures/textures.gtd",
    "gamedata2/BuildingTextures/textures.gtd",
];

const LANDSCAPE_TEXTURE_PATH: &str = "gamedata2/landscapetextures/textures.gtd";
const RAILING_TEXTURE_PATH: &str = "gamedata2/railingtextures/textures.gtd";
const WATER_TEXTURE_PATH: &str = "gamedata2/WaterTextures/textures.gtd";

const SCENERY_MESH_PATHS: &[&str] = &[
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
    street_furniture::EARLY_LAMP,
    street_furniture::LATE_LAMP,
    street_furniture::BENCH,
    street_furniture::SUBWAY,
    street_furniture::PARKING,
    crate::traffic_lights::EARLY_POST,
    crate::traffic_lights::LATE_POST,
    // The park fences and Reading bridge girders (00686198).
    park_railings::PATH,
];

/// Fast 128-bit content digest over exact byte slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContentDigest {
    len: usize,
    lo: u64,
    hi: u64,
}

impl ContentDigest {
    pub(super) fn from_bytes(bytes: &[u8]) -> Self {
        let mut s = DigestState::new(bytes.len() as u64);
        s.update(bytes);
        s.finish(bytes.len())
    }

    pub(super) fn from_archive_ranges(archive: &[u8], ranges: &[(usize, usize)]) -> Option<Self> {
        let mut s = DigestState::new(archive.len() as u64);
        let mut total = archive.len();
        for &(start, end) in ranges {
            let slice = archive.get(start..end)?;
            s.update_word(start as u64);
            s.update_word(end as u64);
            s.update(slice);
            total = total.wrapping_add(slice.len());
        }
        Some(s.finish(total))
    }
}

struct DigestState {
    a: u64,
    b: u64,
    c: u64,
    d: u64,
}

impl DigestState {
    const M1: u64 = 0x9e37_79b9_7f4a_7c15;
    const M2: u64 = 0xbf58_476d_1ce4_e5b9;
    const M3: u64 = 0x94d0_49bb_1331_11eb;
    const M4: u64 = 0xd6e8_feb8_6659_fd93;

    fn new(seed: u64) -> Self {
        Self {
            a: seed.wrapping_add(Self::M1),
            b: seed.rotate_left(17) ^ Self::M2,
            c: seed.rotate_right(23).wrapping_add(Self::M3),
            d: seed ^ Self::M4,
        }
    }

    #[inline]
    fn update_word(&mut self, word: u64) {
        self.a = (self.a ^ word).wrapping_mul(Self::M1);
        self.b = (self.b.wrapping_add(word)).wrapping_mul(Self::M2);
    }

    fn update(&mut self, bytes: &[u8]) {
        let (blocks, tail) = bytes.as_chunks::<32>();
        for block in blocks {
            let w0 = u64::from_le_bytes(block[0..8].try_into().unwrap());
            let w1 = u64::from_le_bytes(block[8..16].try_into().unwrap());
            let w2 = u64::from_le_bytes(block[16..24].try_into().unwrap());
            let w3 = u64::from_le_bytes(block[24..32].try_into().unwrap());
            self.a = (self.a ^ w0).wrapping_mul(Self::M1);
            self.b = (self.b ^ w1).wrapping_mul(Self::M2);
            self.c = (self.c ^ w2).wrapping_mul(Self::M3);
            self.d = (self.d ^ w3).wrapping_mul(Self::M4);
        }
        let (words, rem) = tail.as_chunks::<8>();
        for word in words {
            let w = u64::from_le_bytes(*word);
            self.a = (self.a ^ w).wrapping_mul(Self::M1);
            self.c = self.c.wrapping_add(w).wrapping_mul(Self::M3);
        }
        if !rem.is_empty() {
            let mut last = [0u8; 8];
            last[..rem.len()].copy_from_slice(rem);
            let w = u64::from_le_bytes(last);
            self.b = (self.b ^ w).wrapping_mul(Self::M2);
            self.d = (self.d ^ (rem.len() as u64)).wrapping_mul(Self::M4);
        }
    }

    fn finish(self, len: usize) -> ContentDigest {
        let mix = |mut x: u64| {
            x ^= x >> 30;
            x = x.wrapping_mul(Self::M2);
            x ^= x >> 27;
            x = x.wrapping_mul(Self::M3);
            x ^ (x >> 31)
        };
        let lo = mix(self.a ^ self.c.rotate_left(31) ^ (len as u64));
        let hi = mix(self.b ^ self.d.rotate_right(29) ^ lo);
        ContentDigest { len, lo, hi }
    }
}

pub(super) fn merge_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if ranges.len() <= 1 {
        return ranges;
    }
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            if end > last.1 {
                last.1 = end;
            }
            continue;
        }
        merged.push((start, end));
    }
    merged
}

/// Hit/miss counters for each of the static assembly sub-caches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StaticAssemblyStats {
    pub setup_board_hits: u64,
    pub setup_board_misses: u64,
    pub font_panels_hits: u64,
    pub font_panels_misses: u64,
    pub sky_stars_hits: u64,
    pub sky_stars_misses: u64,
    pub halos_hits: u64,
    pub halos_misses: u64,
    pub scenery_hits: u64,
    pub scenery_misses: u64,
    pub building_mesh_hits: u64,
    pub building_mesh_misses: u64,
}

#[derive(Clone)]
pub(super) struct CachedTextureRecord {
    pub header: [u32; 14],
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

impl CachedTextureRecord {
    fn from_set(set: &TextureSet<'_>) -> Arc<[Self]> {
        set.textures
            .iter()
            .map(|t| Self {
                header: t.header,
                width: t.width,
                height: t.height,
                rgba: Arc::from(t.texels),
            })
            .collect::<Vec<_>>()
            .into()
    }
}

pub(super) struct CachedPavementQuad {
    pub descriptor: DescriptorId,
    pub base_colour: u32,
    pub vertices: [[f32; 8]; 6],
}

struct CachedOptionalTextureSet {
    directory: ContentDigest,
    range: (usize, usize),
    archive_digest: ContentDigest,
    textures: Arc<[CachedTextureRecord]>,
}

struct CachedFallbackTexture {
    executable: ContentDigest,
    directory: ContentDigest,
    display_width: u32,
    archive_ranges: Vec<(usize, usize)>,
    archive_digest: ContentDigest,
    index: usize,
}

struct CachedSceneBoard {
    executable: ContentDigest,
    build_file: ContentDigest,
    style: Option<Style>,
    styled_board: Arc<Board>,
    city_structures: Arc<Vec<SceneBuilding>>,
    block_pavement_quads: Arc<[CachedPavementQuad]>,
}

struct SetupCoreCache {
    executable: ContentDigest,
    directory: ContentDigest,
    archive_ranges: Vec<(usize, usize)>,
    archive_digest: ContentDigest,
    index: Arc<ArchiveIndex>,
    materials: Arc<BuildingMaterials>,
    base_textures: [Arc<[CachedTextureRecord]>; 3],
}

pub(super) struct SetupBoardSnapshot {
    pub index: Arc<ArchiveIndex>,
    pub materials: Arc<BuildingMaterials>,
    pub base_textures: [Arc<[CachedTextureRecord]>; 3],
    pub styled_board: Arc<Board>,
    pub city_structures: Arc<Vec<SceneBuilding>>,
    pub block_pavement_quads: Arc<[CachedPavementQuad]>,
}

#[derive(Clone, Copy)]
pub(super) struct CachedBillboard {
    pub uv_rect: [f32; 4],
    pub page: usize,
}

pub(super) struct FontPanelsAtlas {
    pub pages: Vec<Arc<[u8]>>,
    pub billboards: Vec<CachedBillboard>,
}

struct FontPanelsAtlasCache {
    executable: ContentDigest,
    directory: ContentDigest,
    display_width: u32,
    archive_ranges: Vec<(usize, usize)>,
    archive_digest: ContentDigest,
    atlas: Arc<FontPanelsAtlas>,
}

pub(super) struct SkyStaticTables {
    pub sky: crate::sky::Sky,
    pub cloud_uvs: Vec<[f32; 4]>,
}

/// Process-wide invariant sky dome geometry and initial cloud UVs.
pub(super) fn original_sky_tables() -> &'static SkyStaticTables {
    static TABLES: OnceLock<SkyStaticTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let sky = crate::sky::Sky::original();
        let cloud_uvs = sky.cloud_coordinates();
        SkyStaticTables { sky, cloud_uvs }
    })
}

pub(super) struct CachedStars {
    pub vertices: Arc<[[f32; 8]]>,
    pub alpha: Arc<[u8]>,
}

struct SkyStarCache {
    executable: ContentDigest,
    stars: Arc<CachedStars>,
}

struct HaloCache {
    executable: ContentDigest,
    directory: ContentDigest,
    archive_ranges: Vec<(usize, usize)>,
    archive_digest: ContentDigest,
    assets: Arc<StaticHaloAssets>,
}

pub(super) struct CachedSceneryPage {
    pub side: u32,
    pub flags: u32,
    pub rgba: Arc<[u8]>,
}

pub(super) struct CachedSceneryTexture {
    pub width: u32,
    pub height: u32,
    pub header_flags: u32,
    pub dedicated_mipmaps: bool,
    pub rgba: Arc<[u8]>,
}

pub(super) struct CachedLitPart {
    pub relative_family: usize,
    pub sub_key: usize,
    pub positions_uvs: Vec<[f32; 5]>,
    pub normal_indices: Vec<u32>,
    pub expanded_normals: Arc<[[f32; 3]]>,
    pub descriptor: Option<(DescriptorId, u32)>,
}

pub(super) enum CachedUnlitKind {
    Water,
    Tinted {
        tint: u32,
        descriptor: Option<DescriptorId>,
    },
}

pub(super) enum CachedSceneryEntry {
    LitInstance {
        pose: Pose,
        normals: Arc<[[f32; 3]]>,
        parts: Vec<CachedLitPart>,
    },
    UnlitPart {
        relative_family: usize,
        sub_key: usize,
        positions_uvs: Vec<[f32; 5]>,
        kind: CachedUnlitKind,
    },
}

pub(super) type WaterMesh = (Vec<[f32; 3]>, Vec<u16>);
pub(super) type FurnitureBatchEntry = ((usize, usize), (Kind, [f32; 3], InspectionObject));
pub(super) type SignalBatchEntry = ((usize, usize), (usize, bool, InspectionObject));

pub(super) struct CachedScenery {
    pub scenery_pages: Vec<CachedSceneryPage>,
    pub textures: Vec<Option<CachedSceneryTexture>>,
    pub scenery_families: Vec<(usize, usize)>,
    pub water_families: Vec<usize>,
    pub water_meshes: Result<Arc<[WaterMesh]>, String>,
    pub road_families: Vec<usize>,
    pub furniture_families: Vec<((usize, usize), Kind)>,
    pub furniture_batches: Vec<FurnitureBatchEntry>,
    pub signal_batches: Vec<SignalBatchEntry>,
    pub station_detail_families: Vec<(usize, usize)>,
    pub batch_vertex_counts: Vec<((usize, usize), usize, bool)>,
    pub entries: Vec<CachedSceneryEntry>,
}

struct SceneryCache {
    executable: ContentDigest,
    directory: ContentDigest,
    style: Option<Style>,
    display_width: u32,
    archive_ranges: Vec<(usize, usize)>,
    archive_digest: ContentDigest,
    scenery: Arc<CachedScenery>,
}

/// Reusable static assembly caches held across city rebuilds.
#[derive(Default)]
pub struct StaticAssemblyCache {
    setup_core: Option<SetupCoreCache>,
    scene_board: Option<CachedSceneBoard>,
    landscape_textures: Option<CachedOptionalTextureSet>,
    railing_textures: Option<CachedOptionalTextureSet>,
    water_textures: Option<CachedOptionalTextureSet>,
    fallback_texture: Option<CachedFallbackTexture>,
    font_panels: Option<FontPanelsAtlasCache>,
    sky_stars: Option<SkyStarCache>,
    halos: Option<HaloCache>,
    scenery: Option<SceneryCache>,
    building_meshes: Option<BuildingMeshCache>,
    stats: StaticAssemblyStats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BuildingMeshKey {
    pub block_id: usize,
    pub lot_endpoints: [u8; 4],
    pub height: u8,
    pub kind: u8,
    pub quality: u8,
    pub variation: u32,
    pub center_bits: [u32; 2],
    pub has_materials: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum BuildingPartBatch {
    Diagnostic,
    Facade(usize),
    FacadeFallback,
    LandscapeFacade(usize),
    Roof(usize),
    LandscapeRoof(usize),
    Railing(usize),
    Ground(usize),
}

pub(super) struct CachedBuildingPart {
    pub batch: BuildingPartBatch,
    pub diagnostic: [f32; 3],
    pub local_positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub secondary_uvs: Option<Vec<[f32; 2]>>,
    pub unique_normals: Vec<[f32; 3]>,
    pub normal_indices: Vec<u32>,
    pub expanded_normals: Arc<[[f32; 3]]>,
}

pub(super) struct CachedBuildingMesh {
    pub block_id: usize,
    pub center: [f32; 2],
    pub lot: [u8; 4],
    pub height: u8,
    pub kind: u8,
    pub quality: u8,
    pub has_landscape: bool,
    pub has_railing: bool,
    pub needs_fallback: bool,
    pub first_entrance: Option<[f32; 3]>,
    pub model_height: f32,
    pub bounds: [[f32; 3]; 8],
    pub model_center: [f32; 3],
    pub radius: f32,
    pub parts: Vec<CachedBuildingPart>,
}

struct BuildingMeshCache {
    executable: ContentDigest,
    directory: ContentDigest,
    build_file: ContentDigest,
    style: Option<Style>,
    railing_range: Option<(usize, usize)>,
    railing_digest: Option<ContentDigest>,
    meshes: HashMap<BuildingMeshKey, Arc<CachedBuildingMesh>>,
    city_structures: Option<Arc<[Arc<CachedBuildingMesh>]>>,
}

/// Per-assembly digests computed once per `assemble_with_static_cache` call so
/// every sub-cache shares the exact same `executable`, `directory`, and
/// `build_file` digests without rehashing them.
pub(super) struct AssemblyDigests {
    pub executable: ContentDigest,
    pub directory: ContentDigest,
    pub build_file: ContentDigest,
}

impl AssemblyDigests {
    pub(super) fn compute(executable: &[u8], directory: &[u8], build_file: &[u8]) -> Self {
        Self {
            executable: ContentDigest::from_bytes(executable),
            directory: ContentDigest::from_bytes(directory),
            build_file: ContentDigest::from_bytes(build_file),
        }
    }
}

impl StaticAssemblyCache {
    /// Hit and miss counts for each of the five static assembly sub-caches.
    pub fn stats(&self) -> StaticAssemblyStats {
        self.stats
    }

    /// Drop every cached entry while preserving cumulative hit/miss counters.
    pub fn clear(&mut self) {
        self.setup_core = None;
        self.scene_board = None;
        self.landscape_textures = None;
        self.railing_textures = None;
        self.water_textures = None;
        self.fallback_texture = None;
        self.font_panels = None;
        self.sky_stars = None;
        self.halos = None;
        self.scenery = None;
        self.building_meshes = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn setup_board(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        directory: &[u8],
        archive: &[u8],
        build_file: &BuildFile<'_>,
        style: Option<&Style>,
        game_data: Option<&GameDataStore>,
    ) -> Result<SetupBoardSnapshot, String> {
        let core_hit = self.setup_core.as_ref().is_some_and(|cached| {
            cached.executable == digests.executable
                && cached.directory == digests.directory
                && ContentDigest::from_archive_ranges(archive, &cached.archive_ranges)
                    == Some(cached.archive_digest)
        });
        let board_hit = self.scene_board.as_ref().is_some_and(|cached| {
            cached.executable == digests.executable
                && cached.build_file == digests.build_file
                && cached.style.as_ref() == style
        });

        if core_hit && board_hit {
            self.stats.setup_board_hits += 1;
        } else {
            self.stats.setup_board_misses += 1;
        }

        if !core_hit {
            let image = open_image(executable, game_data)?;
            let materials = Arc::new(BuildingMaterials::from_image(&image)?);
            let index = Arc::new(
                ArchiveIndex::parse(directory, archive.len() as u64).map_err(|e| e.to_string())?,
            );
            let mut ranges = Vec::with_capacity(3);
            let mut base_vec = Vec::with_capacity(3);
            for path in BASE_TEXTURE_PATHS {
                let entry = index
                    .find(path)
                    .ok_or("missing original texture collection")?;
                let start = entry.offset as usize;
                let end = (entry.offset + entry.length) as usize;
                let slice = archive
                    .get(start..end)
                    .ok_or("original texture collection outside archive")?;
                ranges.push((start, end));
                let set = TextureSet::parse(slice).map_err(|e| e.to_string())?;
                base_vec.push(CachedTextureRecord::from_set(&set));
            }
            let base_textures: [Arc<[CachedTextureRecord]>; 3] = base_vec
                .try_into()
                .map_err(|_| "base texture set count mismatch")?;
            let archive_ranges = merge_ranges(ranges);
            let archive_digest = ContentDigest::from_archive_ranges(archive, &archive_ranges)
                .ok_or("base texture ranges outside archive")?;
            self.setup_core = Some(SetupCoreCache {
                executable: digests.executable,
                directory: digests.directory,
                archive_ranges,
                archive_digest,
                index,
                materials,
                base_textures,
            });
        }

        if !board_hit {
            let image = open_image(executable, game_data)?;
            let unstyled_board = Board::from_v14(&image)?;
            let city_structures = Arc::new(crate::city_structures::buildings(
                &unstyled_board,
                build_file,
            )?);
            let mut styled_board = unstyled_board;
            if let Some(style) = style {
                style.apply_board(&mut styled_board)?;
            }
            let mut quads = Vec::new();
            if let Ok(quad) = image
                .game_data()?
                .get(crate::game_data::presentation::STRATEGIC_GEOMETRY)
            {
                for block in styled_board.blocks.iter().filter(|b| b.flags & 3 == 0) {
                    let rgb = [16, 8, 0]
                        .map(|shift| ((block.pavement_color >> shift) & 255) as f32 / 255.);
                    let indices = [0usize, 1, 2, 0, 2, 3];
                    let vertices = std::array::from_fn(|k| {
                        let index = indices[k];
                        let [x, y, z] = quad.positions[index];
                        let [u, v] = quad.uvs[index];
                        [
                            block.center[0] + x,
                            y,
                            block.center[1] - z,
                            rgb[0],
                            rgb[1],
                            rgb[2],
                            u,
                            v,
                        ]
                    });
                    quads.push(CachedPavementQuad {
                        descriptor: DescriptorId {
                            kind: 4,
                            id: block.id,
                        },
                        base_colour: block.pavement_color,
                        vertices,
                    });
                }
            }
            self.scene_board = Some(CachedSceneBoard {
                executable: digests.executable,
                build_file: digests.build_file,
                style: style.cloned(),
                styled_board: Arc::new(styled_board),
                city_structures,
                block_pavement_quads: quads.into(),
            });
        }

        let core = self.setup_core.as_ref().unwrap();
        let board = self.scene_board.as_ref().unwrap();
        Ok(SetupBoardSnapshot {
            index: Arc::clone(&core.index),
            materials: Arc::clone(&core.materials),
            base_textures: [
                Arc::clone(&core.base_textures[0]),
                Arc::clone(&core.base_textures[1]),
                Arc::clone(&core.base_textures[2]),
            ],
            styled_board: Arc::clone(&board.styled_board),
            city_structures: Arc::clone(&board.city_structures),
            block_pavement_quads: Arc::clone(&board.block_pavement_quads),
        })
    }

    fn optional_texture_set(
        slot: &mut Option<CachedOptionalTextureSet>,
        directory_digest: ContentDigest,
        index: &ArchiveIndex,
        archive: &[u8],
        path: &str,
        missing_error: &str,
    ) -> Result<Arc<[CachedTextureRecord]>, String> {
        if let Some(cached) = slot.as_ref()
            && cached.directory == directory_digest
            && ContentDigest::from_archive_ranges(archive, &[cached.range])
                == Some(cached.archive_digest)
        {
            return Ok(Arc::clone(&cached.textures));
        }
        let entry = index.find(path).ok_or(missing_error)?;
        let start = entry.offset as usize;
        let end = (entry.offset + entry.length) as usize;
        let slice = archive
            .get(start..end)
            .ok_or("texture collection outside archive")?;
        let set = TextureSet::parse(slice).map_err(|e| e.to_string())?;
        let textures = CachedTextureRecord::from_set(&set);
        let range = (start, end);
        let archive_digest = ContentDigest::from_archive_ranges(archive, &[range])
            .ok_or("texture collection range outside archive")?;
        *slot = Some(CachedOptionalTextureSet {
            directory: directory_digest,
            range,
            archive_digest,
            textures: Arc::clone(&textures),
        });
        Ok(textures)
    }

    pub(super) fn landscape_textures(
        &mut self,
        directory_digest: ContentDigest,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Arc<[CachedTextureRecord]>, String> {
        Self::optional_texture_set(
            &mut self.landscape_textures,
            directory_digest,
            index,
            archive,
            LANDSCAPE_TEXTURE_PATH,
            "missing landscape texture collection",
        )
    }

    pub(super) fn railing_textures(
        &mut self,
        directory_digest: ContentDigest,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Arc<[CachedTextureRecord]>, String> {
        Self::optional_texture_set(
            &mut self.railing_textures,
            directory_digest,
            index,
            archive,
            RAILING_TEXTURE_PATH,
            "missing lower-wall texture collection",
        )
    }

    pub(super) fn water_textures(
        &mut self,
        directory_digest: ContentDigest,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Arc<[CachedTextureRecord]>, String> {
        Self::optional_texture_set(
            &mut self.water_textures,
            directory_digest,
            index,
            archive,
            WATER_TEXTURE_PATH,
            "missing original water textures",
        )
    }

    pub(super) fn fallback_texture(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        index: &ArchiveIndex,
        archive: &[u8],
        display_width: u32,
        game_data: Option<&GameDataStore>,
    ) -> Result<usize, String> {
        if let Some(cached) = self.fallback_texture.as_ref()
            && cached.executable == digests.executable
            && cached.directory == digests.directory
            && cached.display_width == display_width
            && ContentDigest::from_archive_ranges(archive, &cached.archive_ranges)
                == Some(cached.archive_digest)
        {
            return Ok(cached.index);
        }
        let image = open_image(executable, game_data)?;
        let mut ranges = Vec::new();
        let selected = crate::scene_assets::initial_facade_fallback_recording(
            &image,
            index,
            archive,
            display_width,
            Some(&mut ranges),
        )?;
        let archive_ranges = merge_ranges(ranges);
        let archive_digest = ContentDigest::from_archive_ranges(archive, &archive_ranges)
            .ok_or("fallback texture ranges outside archive")?;
        self.fallback_texture = Some(CachedFallbackTexture {
            executable: digests.executable,
            directory: digests.directory,
            display_width,
            archive_ranges,
            archive_digest,
            index: selected,
        });
        Ok(selected)
    }

    pub(super) fn font_panels_atlas(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        index: &ArchiveIndex,
        archive: &[u8],
        display_width: u32,
        game_data: Option<&GameDataStore>,
    ) -> Result<Arc<FontPanelsAtlas>, String> {
        if let Some(cached) = self.font_panels.as_ref()
            && cached.executable == digests.executable
            && cached.directory == digests.directory
            && cached.display_width == display_width
            && ContentDigest::from_archive_ranges(archive, &cached.archive_ranges)
                == Some(cached.archive_digest)
        {
            self.stats.font_panels_hits += 1;
            return Ok(Arc::clone(&cached.atlas));
        }
        self.stats.font_panels_misses += 1;
        let image = open_image(executable, game_data)?;
        let mut ranges = Vec::new();
        let panels = FontPanels::from_v14_recording(
            &image,
            index,
            archive,
            display_width,
            Some(&mut ranges),
        )?;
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
        raw_pages.resize_with(layout.page_count(), || vec![0u8; 256 * 256 * 4]);
        let mut rectangles = vec![[0f32; 4]; regions.len()];
        for i in crate::atlas::Layout::packing_order(&atlas_inputs) {
            let region = regions[i];
            let loaded = &panels.textures[i];
            rectangles[i] = crate::texture::write_atlas_region(
                loaded,
                &mut raw_pages[region.page],
                256,
                region.origin,
                1,
            )?;
        }
        let pages: Vec<Arc<[u8]>> = raw_pages.into_iter().map(Arc::from).collect();
        let billboards = panels
            .billboards
            .map(|texture| {
                let &uv_rect = rectangles.get(texture).ok_or("missing celestial image")?;
                Ok(CachedBillboard {
                    uv_rect,
                    page: regions[texture].page,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let atlas = Arc::new(FontPanelsAtlas { pages, billboards });
        let archive_ranges = merge_ranges(ranges);
        let archive_digest = ContentDigest::from_archive_ranges(archive, &archive_ranges)
            .ok_or("panel atlas ranges outside archive")?;
        self.font_panels = Some(FontPanelsAtlasCache {
            executable: digests.executable,
            directory: digests.directory,
            display_width,
            archive_ranges,
            archive_digest,
            atlas: Arc::clone(&atlas),
        });
        Ok(atlas)
    }

    /// Expose resolution-keyed FontPanels atlas lookup for deterministic invalidation tests.
    #[cfg(test)]
    pub(super) fn font_panels_atlas_for_width(
        &mut self,
        executable: &[u8],
        directory: &[u8],
        archive: &[u8],
        display_width: u32,
        game_data: Option<&GameDataStore>,
    ) -> Result<Arc<FontPanelsAtlas>, String> {
        let digests = AssemblyDigests::compute(executable, directory, &[]);
        let index =
            ArchiveIndex::parse(directory, archive.len() as u64).map_err(|e| e.to_string())?;
        self.font_panels_atlas(
            &digests,
            executable,
            &index,
            archive,
            display_width,
            game_data,
        )
    }

    pub(super) fn stars(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        game_data: Option<&GameDataStore>,
    ) -> Result<Arc<CachedStars>, String> {
        if let Some(cached) = self.sky_stars.as_ref()
            && cached.executable == digests.executable
        {
            self.stats.sky_stars_hits += 1;
            return Ok(Arc::clone(&cached.stars));
        }
        self.stats.sky_stars_misses += 1;
        let image = open_image(executable, game_data)?;
        let raw_stars = crate::sky::stars(&image)?;
        let mut vertices = Vec::with_capacity(raw_stars.len());
        let mut alpha = Vec::with_capacity(raw_stars.len());
        for star in raw_stars {
            let [x, y, z] = star.position;
            vertices.push([x, y, z, 1., 1., 1., 0., 0.]);
            alpha.push((star.color >> 24) as u8);
        }
        let stars = Arc::new(CachedStars {
            vertices: vertices.into(),
            alpha: alpha.into(),
        });
        self.sky_stars = Some(SkyStarCache {
            executable: digests.executable,
            stars: Arc::clone(&stars),
        });
        Ok(stars)
    }

    pub(super) fn halos(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        index: &ArchiveIndex,
        archive: &[u8],
        board: &Board,
        game_data: Option<&GameDataStore>,
    ) -> Result<Arc<StaticHaloAssets>, String> {
        if let Some(cached) = self.halos.as_ref()
            && cached.executable == digests.executable
            && cached.directory == digests.directory
            && ContentDigest::from_archive_ranges(archive, &cached.archive_ranges)
                == Some(cached.archive_digest)
        {
            self.stats.halos_hits += 1;
            return Ok(Arc::clone(&cached.assets));
        }
        self.stats.halos_misses += 1;
        let image = open_image(executable, game_data)?;
        let mut ranges = Vec::new();
        let assets = Arc::new(StaticHaloAssets::load(
            &image,
            index,
            archive,
            board,
            &mut ranges,
        )?);
        let archive_ranges = merge_ranges(ranges);
        let archive_digest = ContentDigest::from_archive_ranges(archive, &archive_ranges)
            .ok_or("halo asset ranges outside archive")?;
        self.halos = Some(HaloCache {
            executable: digests.executable,
            directory: digests.directory,
            archive_ranges,
            archive_digest,
            assets: Arc::clone(&assets),
        });
        Ok(assets)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn scenery(
        &mut self,
        digests: &AssemblyDigests,
        executable: &[u8],
        index: &ArchiveIndex,
        archive: &[u8],
        board: &Board,
        style: Option<&Style>,
        display_width: u32,
        game_data: Option<&GameDataStore>,
    ) -> Result<Arc<CachedScenery>, String> {
        if let Some(cached) = self.scenery.as_ref()
            && cached.executable == digests.executable
            && cached.directory == digests.directory
            && cached.style.as_ref() == style
            && cached.display_width == display_width
            && ContentDigest::from_archive_ranges(archive, &cached.archive_ranges)
                == Some(cached.archive_digest)
        {
            self.stats.scenery_hits += 1;
            return Ok(Arc::clone(&cached.scenery));
        }
        self.stats.scenery_misses += 1;
        let image = open_image(executable, game_data)?;
        let mut ranges = Vec::new();
        let scenery = Arc::new(build_cached_scenery(
            &image,
            index,
            archive,
            board,
            display_width,
            &mut ranges,
        )?);
        let archive_ranges = merge_ranges(ranges);
        let archive_digest = ContentDigest::from_archive_ranges(archive, &archive_ranges)
            .ok_or("scenery asset ranges outside archive")?;
        self.scenery = Some(SceneryCache {
            executable: digests.executable,
            directory: digests.directory,
            style: style.cloned(),
            display_width,
            archive_ranges,
            archive_digest,
            scenery: Arc::clone(&scenery),
        });
        Ok(scenery)
    }
}

fn build_cached_scenery(
    image: &crate::pe::PeImage<'_>,
    directory: &ArchiveIndex,
    archive: &[u8],
    board: &Board,
    display_width: u32,
    ranges: &mut Vec<(usize, usize)>,
) -> Result<CachedScenery, String> {
    let scenery_records = crate::scene_assets::static_detail_textures_recording(
        image,
        directory,
        archive,
        display_width,
        ranges,
    )?;
    let (pages, scenery_regions) = crate::scene_assets::cached_scenery_pages(&scenery_records)?;
    let scenery_pages: Vec<CachedSceneryPage> = pages
        .into_iter()
        .map(|page| CachedSceneryPage {
            side: page.side,
            flags: page.flags,
            rgba: Arc::from(page.rgba),
        })
        .collect();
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

    let mut textures: Vec<Option<CachedSceneryTexture>> = Vec::new();
    let mut scenery_families = Vec::new();
    let mut water_families = Vec::new();
    let mut water_meshes_ok = Vec::new();
    let mut water_meshes_err: Option<String> = None;
    let mut road_families = Vec::new();
    let mut furniture_families = BTreeMap::new();
    let mut furniture_batches = BTreeMap::new();
    let mut signal_batches = BTreeMap::new();
    let mut station_detail_families = BTreeSet::new();
    let mut batch_counts = BTreeMap::<(usize, usize), (usize, bool)>::new();
    let mut entries = Vec::new();

    let lookup = directory.lookup();
    for mesh_path in SCENERY_MESH_PATHS
        .iter()
        .copied()
        .chain(station_details::paths())
    {
        let entry = lookup
            .find(mesh_path)
            .ok_or_else(|| format!("missing original city mesh {mesh_path}"))?;
        let start = entry.offset as usize;
        let end = (entry.offset + entry.length) as usize;
        let slice = archive
            .get(start..end)
            .ok_or_else(|| format!("city mesh outside archive {mesh_path}"))?;
        ranges.push((start, end));
        let mesh = CachedMesh::parse(slice)?;
        let positions = mesh.positions(0)?;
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
        let first_rel_family = textures.len();
        let is_water = mesh_path.ends_with("/river.tm") || mesh_path.ends_with("/sea.tm");
        if is_water {
            water_families.extend(first_rel_family..first_rel_family + mesh.texture_names.len());
            if mesh.parts.len() != 1 {
                if water_meshes_err.is_none() {
                    water_meshes_err = Some("unsupported multi-part water mesh".into());
                }
            } else {
                let indices: Vec<_> = mesh.parts[0].vertex_indices().map(|i| i as u16).collect();
                water_meshes_ok.push((positions.clone(), indices));
            }
        }
        let folder = mesh_path.rsplit_once('/').unwrap().0;
        for (material, name) in mesh.texture_names.iter().enumerate() {
            let path = format!("{folder}/{name}");
            let entry = lookup
                .find(&path)
                .or_else(|| lookup.find(name))
                .ok_or_else(|| format!("missing city texture {path}"))?;
            let start = entry.offset as usize;
            let end = (entry.offset + entry.length) as usize;
            let slice = archive
                .get(start..end)
                .ok_or_else(|| format!("city texture outside archive {path}"))?;
            ranges.push((start, end));
            let set = TextureSet::parse(slice).map_err(|e| e.to_string())?;
            textures.push(set.textures.first().map(|t| CachedSceneryTexture {
                width: t.width,
                height: t.height,
                header_flags: t.header[0],
                dedicated_mipmaps: dedicated_scenery_mipmaps(t),
                rgba: Arc::from(t.texels),
            }));
            if let Some(i) = registrations[material] {
                scenery_families.push((first_rel_family + material, scenery_regions[i].page));
            }
        }
        if mesh_path == ROADS_MESH {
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
                .map(|part| first_rel_family + usize::from(part.texture))
                .collect();
        }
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
            for rel_family in first_rel_family..first_rel_family + mesh.texture_names.len() {
                furniture_families.insert((rel_family, 0), kind);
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
            crate::traffic_lights::posts(board)?
                .into_iter()
                .map(|post| (post.mesh_pose(), 0xffffffff))
                .collect()
        } else if mesh_path == street_furniture::PARKING {
            street_furniture::parking(board)?
                .into_iter()
                .map(|pose| (pose, 0xffffffff))
                .collect()
        } else if kind == Some(Kind::Bench) {
            let entry = lookup
                .find(street_furniture::BENCH_LOCATORS)
                .ok_or("missing original bench locators")?;
            let start = entry.offset as usize;
            let end = (entry.offset + entry.length) as usize;
            let bytes = archive
                .get(start..end)
                .ok_or("bench locators outside archive")?;
            ranges.push((start, end));
            street_furniture::benches(&CachedMesh::parse(bytes)?)?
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
        let mesh_normals: Arc<[[f32; 3]]> = if is_water {
            Arc::from([])
        } else {
            mesh.normal_bytes
                .as_chunks::<12>()
                .0
                .iter()
                .map(|b| {
                    std::array::from_fn(|i| {
                        f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())
                    })
                })
                .collect::<Vec<_>>()
                .into()
        };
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
            if is_water || tint != 0xffffffff {
                for part in &mesh.parts {
                    if usize::from(part.texture) >= mesh.texture_names.len() {
                        return Err("city mesh texture index out of bounds".into());
                    }
                    let rel_family = first_rel_family + usize::from(part.texture);
                    let sub_key = if signal || distance_culled {
                        instance + 1
                    } else {
                        0
                    };
                    let rel_key = (rel_family, sub_key);
                    record_part_metadata(
                        rel_key,
                        distance_culled,
                        signal,
                        detail_pose.is_some(),
                        instance,
                        pose,
                        kind,
                        furniture_definition.as_ref(),
                        &mut furniture_families,
                        &mut furniture_batches,
                        &mut signal_batches,
                        &mut station_detail_families,
                    )?;
                    let positions_uvs: Vec<[f32; 5]> = part
                        .vertex_indices()
                        .map(|index| {
                            let p = transform.position(positions[index]);
                            let [u, v] = uvs[index];
                            [p[0], p[1], p[2], u, v]
                        })
                        .collect();
                    let entry_count = batch_counts.entry(rel_key).or_insert((0, !is_water));
                    entry_count.0 += positions_uvs.len();
                    entries.push(CachedSceneryEntry::UnlitPart {
                        relative_family: rel_family,
                        sub_key,
                        positions_uvs,
                        kind: if is_water {
                            CachedUnlitKind::Water
                        } else {
                            CachedUnlitKind::Tinted { tint, descriptor }
                        },
                    });
                }
            } else {
                let mut lit_parts = Vec::with_capacity(mesh.parts.len());
                for part in &mesh.parts {
                    if usize::from(part.texture) >= mesh.texture_names.len() {
                        return Err("city mesh texture index out of bounds".into());
                    }
                    let rel_family = first_rel_family + usize::from(part.texture);
                    let sub_key = if signal || distance_culled {
                        instance + 1
                    } else {
                        0
                    };
                    let rel_key = (rel_family, sub_key);
                    record_part_metadata(
                        rel_key,
                        distance_culled,
                        signal,
                        detail_pose.is_some(),
                        instance,
                        pose,
                        kind,
                        furniture_definition.as_ref(),
                        &mut furniture_families,
                        &mut furniture_batches,
                        &mut signal_batches,
                        &mut station_detail_families,
                    )?;
                    let vertex_count = part.indices.len() / 2;
                    let mut positions_uvs = Vec::with_capacity(vertex_count);
                    let mut normal_indices = Vec::with_capacity(vertex_count);
                    let mut expanded_normals = Vec::with_capacity(vertex_count);
                    for index in part.vertex_indices() {
                        let p = transform.position(positions[index]);
                        let [u, v] = uvs[index];
                        positions_uvs.push([p[0], p[1], p[2], u, v]);
                        let normal = *mesh_normals
                            .get(index)
                            .ok_or("retained scenery normal missing")?;
                        normal_indices.push(index as u32);
                        expanded_normals.push(normal);
                    }
                    let entry_count = batch_counts.entry(rel_key).or_insert((0, true));
                    entry_count.0 += positions_uvs.len();
                    lit_parts.push(CachedLitPart {
                        relative_family: rel_family,
                        sub_key,
                        positions_uvs,
                        normal_indices,
                        expanded_normals: expanded_normals.into(),
                        descriptor: descriptor.map(|d| (d, tint)),
                    });
                }
                entries.push(CachedSceneryEntry::LitInstance {
                    pose,
                    normals: Arc::clone(&mesh_normals),
                    parts: lit_parts,
                });
            }
        }
    }

    let water_meshes = match water_meshes_err {
        Some(err) => Err(err),
        None => Ok(water_meshes_ok.into()),
    };

    Ok(CachedScenery {
        scenery_pages,
        textures,
        scenery_families,
        water_families,
        water_meshes,
        road_families,
        furniture_families: furniture_families.into_iter().collect(),
        furniture_batches: furniture_batches.into_iter().collect(),
        signal_batches: signal_batches.into_iter().collect(),
        station_detail_families: station_detail_families.into_iter().collect(),
        batch_vertex_counts: batch_counts
            .into_iter()
            .map(|(k, (count, has_spec))| (k, count, has_spec))
            .collect(),
        entries,
    })
}

#[allow(clippy::too_many_arguments)]
fn record_part_metadata(
    rel_key: (usize, usize),
    distance_culled: bool,
    signal: bool,
    is_detail: bool,
    instance: usize,
    pose: Pose,
    kind: Option<Kind>,
    furniture_definition: Option<&[u8; 116]>,
    furniture_families: &mut BTreeMap<(usize, usize), Kind>,
    furniture_batches: &mut BTreeMap<(usize, usize), (Kind, [f32; 3], InspectionObject)>,
    signal_batches: &mut BTreeMap<(usize, usize), (usize, bool, InspectionObject)>,
    station_detail_families: &mut BTreeSet<(usize, usize)>,
) -> Result<(), String> {
    if distance_culled {
        let definition = furniture_definition.ok_or("furniture model bounds missing")?;
        let kind = kind.ok_or("furniture kind missing")?;
        furniture_families.insert(rel_key, kind);
        furniture_batches.insert(
            rel_key,
            (
                kind,
                pose.position,
                InspectionObject::from_definition(0, definition, pose),
            ),
        );
    }
    if signal {
        let definition = furniture_definition.ok_or("signal model bounds missing")?;
        let signal_kind = kind.ok_or("signal era missing")?;
        furniture_families.insert(rel_key, signal_kind);
        signal_batches.insert(
            rel_key,
            (
                instance,
                signal_kind == Kind::LateSignal,
                InspectionObject::from_definition(0, definition, pose),
            ),
        );
    }
    if is_detail {
        station_detail_families.insert((rel_key.0, 0));
    }
    Ok(())
}

/// Emit cached block pavement quads into `batches[(3, 1)]` (and specular/descriptors).
pub(super) fn emit_cached_pavement_quads(
    quads: &[CachedPavementQuad],
    has_light: bool,
    batches: &mut BTreeMap<(usize, usize), Vec<[f32; 8]>>,
    specular_batches: &mut BTreeMap<(usize, usize), Vec<[f32; 3]>>,
    descriptor_spans: &mut Vec<((usize, usize), DescriptorSpan)>,
) {
    if quads.is_empty() {
        return;
    }
    let batch = batches.entry((3, 1)).or_default();
    batch.reserve(quads.len() * 6);
    if has_light {
        let specular = specular_batches.entry((3, 1)).or_default();
        specular.reserve(quads.len() * 6);
    }
    for quad in quads {
        let start = batch.len();
        descriptor_spans.push((
            (3, 1),
            DescriptorSpan {
                descriptor: quad.descriptor,
                draw: usize::MAX,
                vertices: start..start + 6,
                base_colour: quad.base_colour,
            },
        ));
        batch.extend_from_slice(&quad.vertices);
        if has_light {
            specular_batches
                .entry((3, 1))
                .or_default()
                .extend_from_slice(&[[0.; 3]; 6]);
        }
    }
}

impl StaticAssemblyCache {
    pub(super) fn prepare_building_mesh_cache(
        &mut self,
        digests: &AssemblyDigests,
        index: &ArchiveIndex,
        archive: &[u8],
        style: Option<&Style>,
    ) {
        let railing_range = index.find(RAILING_TEXTURE_PATH).map(|entry| {
            (
                entry.offset as usize,
                (entry.offset + entry.length) as usize,
            )
        });
        let railing_digest =
            railing_range.and_then(|(s, e)| ContentDigest::from_archive_ranges(archive, &[(s, e)]));
        let hit = self.building_meshes.as_ref().is_some_and(|cached| {
            cached.executable == digests.executable
                && cached.directory == digests.directory
                && cached.build_file == digests.build_file
                && cached.style.as_ref() == style
                && cached.railing_range == railing_range
                && cached.railing_digest == railing_digest
        });
        if !hit {
            self.building_meshes = Some(BuildingMeshCache {
                executable: digests.executable,
                directory: digests.directory,
                build_file: digests.build_file,
                style: style.cloned(),
                railing_range,
                railing_digest,
                meshes: HashMap::new(),
                city_structures: None,
            });
        }
    }

    pub(super) fn get_building_mesh(
        &mut self,
        key: &BuildingMeshKey,
    ) -> Option<Arc<CachedBuildingMesh>> {
        let found = self
            .building_meshes
            .as_ref()
            .and_then(|cache| cache.meshes.get(key))
            .cloned();
        if found.is_some() {
            self.stats.building_mesh_hits += 1;
        }
        found
    }

    pub(super) fn insert_building_mesh(
        &mut self,
        key: BuildingMeshKey,
        mesh: Arc<CachedBuildingMesh>,
    ) {
        self.stats.building_mesh_misses += 1;
        if let Some(cache) = self.building_meshes.as_mut() {
            cache.meshes.insert(key, mesh);
        }
    }

    pub(super) fn get_city_structure_meshes(&mut self) -> Option<Arc<[Arc<CachedBuildingMesh>]>> {
        let found = self
            .building_meshes
            .as_ref()
            .and_then(|cache| cache.city_structures.as_ref())
            .cloned();
        if let Some(list) = &found {
            self.stats.building_mesh_hits += list.len() as u64;
        }
        found
    }

    pub(super) fn set_city_structure_meshes(&mut self, meshes: Arc<[Arc<CachedBuildingMesh>]>) {
        self.stats.building_mesh_misses += meshes.len() as u64;
        if let Some(cache) = self.building_meshes.as_mut() {
            cache.city_structures = Some(meshes);
        }
    }
}

pub(super) fn build_cached_building_mesh(
    building: &SceneBuilding,
    board: &Board,
    materials: Option<&BuildingMaterials>,
    compute_entrance: bool,
    mut railing_len_fn: impl FnMut() -> Result<Option<usize>, String>,
) -> Result<CachedBuildingMesh, String> {
    let kind = building.spec.kind;
    let landscape = kind == 2;
    let layers = crate::geometry::prepare_building(&building.layers, kind);
    let has_railing = layers.iter().any(|layer| {
        layer.flags == 1
            && layer.kind & 0x60 == 0
            && layer.points.windows(2).any(|edge| edge[0].edge > 0)
    });
    let railing_len = if has_railing && materials.is_some() {
        railing_len_fn()?
    } else {
        None
    };
    let selection = materials.map(|m| {
        if landscape {
            crate::material::MaterialSelection::landscape(building.spec.variation)
        } else {
            m.select(building.spec.variation)
        }
    });
    let base = selection.as_ref().and_then(|s| s.facade_base);
    let needs_fallback = selection.is_some() && base.is_none();

    let mut parts = Vec::new();
    let mut push_part = |positions: &[[f32; 3]],
                         uvs: &[[f32; 2]],
                         secondary_uvs: Option<&[[f32; 2]]>,
                         triangles: &[[u32; 3]],
                         batch: BuildingPartBatch,
                         diagnostic: [f32; 3]|
     -> Result<(), String> {
        let part = crate::mesh::RegisteredPart::new(positions, triangles)?;
        if part.triangles.is_empty() {
            return Ok(());
        }
        let vert_count = part.triangles.len() * 3;
        let mut local_positions = Vec::with_capacity(vert_count);
        let mut out_uvs = Vec::with_capacity(vert_count);
        let mut out_sec = secondary_uvs.map(|_| Vec::with_capacity(vert_count));
        let mut unique_normals: Vec<[f32; 3]> = Vec::new();
        let mut normal_map: HashMap<[u32; 3], u32> = HashMap::new();
        let mut normal_indices = Vec::with_capacity(vert_count);
        let mut expanded_normals = Vec::with_capacity(vert_count);
        for triangle in &part.triangles {
            for index in building.local_triangle(*triangle) {
                let index = index as usize;
                let source = part.source_vertices[index];
                local_positions.push(building.local_position(positions[source]));
                out_uvs.push(uvs[source]);
                if let (Some(src), Some(dst)) = (secondary_uvs, out_sec.as_mut()) {
                    dst.push(src[source]);
                }
                let local_n = building.local_normal(part.normals[index]);
                expanded_normals.push(local_n);
                let nkey = [
                    local_n[0].to_bits(),
                    local_n[1].to_bits(),
                    local_n[2].to_bits(),
                ];
                let nidx = *normal_map.entry(nkey).or_insert_with(|| {
                    let id = unique_normals.len() as u32;
                    unique_normals.push(local_n);
                    id
                });
                normal_indices.push(nidx);
            }
        }
        parts.push(CachedBuildingPart {
            batch,
            diagnostic,
            local_positions,
            uvs: out_uvs,
            secondary_uvs: out_sec,
            unique_normals,
            normal_indices,
            expanded_normals: Arc::from(expanded_normals),
        });
        Ok(())
    };

    let facade = crate::geometry::facade_vertices_with_seed(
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
    let facade_diag = if selection.is_some() {
        [1.; 3]
    } else {
        [0.66, 0.53, 0.36]
    };
    for (material, triangles) in facade_parts {
        let batch = if landscape && selection.is_some() {
            BuildingPartBatch::LandscapeFacade(base.unwrap() + material % 16)
        } else if let Some(base) = base {
            BuildingPartBatch::Facade(base + material)
        } else if selection.is_some() {
            BuildingPartBatch::FacadeFallback
        } else {
            BuildingPartBatch::Diagnostic
        };
        push_part(
            &positions,
            &uvs,
            Some(&secondary_uvs),
            &triangles,
            batch,
            facade_diag,
        )?;
    }

    let roof = crate::roof::mesh_with_split_materials(&layers, landscape);
    let roof_diag = if selection.is_some() {
        [1.; 3]
    } else {
        [0.38, 0.32, 0.29]
    };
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
        let batch = selection
            .as_ref()
            .map_or(BuildingPartBatch::Diagnostic, |s| {
                if landscape && !pitched {
                    BuildingPartBatch::LandscapeRoof(if secondary {
                        crate::gameplay_values::render::LANDSCAPE_SECOND_ROOF
                    } else {
                        s.flat_roof
                    })
                } else {
                    BuildingPartBatch::Roof(if pitched { s.pitched_roof } else { s.flat_roof })
                }
            });
        push_part(
            &roof.positions,
            &roof.uvs,
            None,
            triangles,
            batch,
            roof_diag,
        )?;
    }

    let lower = crate::geometry::lower_wall_mesh(&layers, railing_len.unwrap_or(usize::MAX));
    for (&material, triangles) in &lower.parts {
        let batch = if railing_len.is_some() {
            BuildingPartBatch::Railing(material)
        } else {
            BuildingPartBatch::Diagnostic
        };
        push_part(
            &lower.positions,
            &lower.uvs,
            None,
            triangles,
            batch,
            [1.; 3],
        )?;
    }

    let ground = building.ground_mesh();
    let ground_batch = selection
        .as_ref()
        .map_or(BuildingPartBatch::Diagnostic, |s| {
            BuildingPartBatch::Ground(s.ground)
        });
    push_part(
        &ground.positions,
        &ground.uvs,
        None,
        &ground.triangles,
        ground_batch,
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
    let value = |i: usize| f32::from_le_bytes(definition[i * 4..i * 4 + 4].try_into().unwrap());
    let model_height = value(22);
    let first_entrance = if compute_entrance {
        let category = board
            .blocks
            .iter()
            .find(|b| b.id == building.block_id)
            .ok_or("building camera category missing")?;
        building
            .entrance_positions(category.center)?
            .first()
            .copied()
    } else {
        None
    };

    Ok(CachedBuildingMesh {
        block_id: building.block_id,
        center: building.center,
        lot: building.spec.lot,
        height: building.spec.height,
        kind: building.spec.kind,
        quality: building.spec.quality,
        has_landscape: landscape,
        has_railing,
        needs_fallback,
        first_entrance,
        model_height,
        bounds: std::array::from_fn(|i| std::array::from_fn(|j| value(i * 3 + j))),
        model_center: [value(24), value(25), value(26)],
        radius: value(28),
        parts,
    })
}
