use openmt2001::content_path::ContentPath as _;
use openmt2001::stall::SenderExt;
#[path = "intro/connected_start.rs"]
pub(crate) mod connected_start;
use crate::{frame_target::FrameTarget, present::Presenter};

#[path = "intro/attract.rs"]
mod attract;
#[path = "intro/backdrop_audio.rs"]
mod backdrop_audio;
#[path = "intro/camera_keys.rs"]
mod camera_keys;
#[path = "intro/camera_live.rs"]
pub(crate) mod camera_live;
#[path = "intro/camera_producer.rs"]
mod camera_producer;
#[path = "intro/citizen.rs"]
mod citizen;
#[path = "intro/city_click.rs"]
mod city_click;
#[cfg(test)]
#[path = "intro/city_click_pointer_tests.rs"]
mod city_click_pointer_tests;
#[path = "intro/city_keys.rs"]
mod city_keys;
#[path = "intro/city_ui.rs"]
pub(crate) mod city_ui;
#[path = "intro/dialog_keys.rs"]
mod dialog_keys;
#[path = "intro/end_failure.rs"]
mod end_failure;
#[path = "intro/focus.rs"]
pub(crate) mod focus;
#[path = "intro/frontend_draw.rs"]
mod frontend_draw;
#[path = "intro/interim_load_mode.rs"]
mod interim_load_mode;
#[path = "intro/menu_preferences.rs"]
pub(crate) mod menu_preferences;
#[path = "intro/opening.rs"]
mod opening;
#[path = "intro/options_ack.rs"]
mod options_ack;
#[path = "intro/pause_keys.rs"]
mod pause_keys;
#[path = "intro/process_frontend.rs"]
pub(crate) mod process_frontend;
#[path = "intro/quicksave.rs"]
mod quicksave;
#[path = "intro/refresh.rs"]
mod refresh;
#[path = "intro/result_cut_scene.rs"]
mod result_cut_scene;
#[path = "intro/screenshot.rs"]
mod screenshot;
#[cfg(test)]
#[path = "intro/wheel_live_tests.rs"]
mod wheel_live_tests;
use openmt2001::{
    flyby::{CameraSample, Flyby, Playback},
    render::{PreparedScene, Renderer},
    render_scene::{self, OriginalAssets, Request, Scene, Source},
};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Instant,
};

#[path = "construction_scaffold.rs"]
mod construction_scaffold;
#[path = "intro/content_notice.rs"]
mod content_notice;
#[path = "intro/emergency_save.rs"]
mod emergency_save;
use crate::autosave_notice;

// Normal city reset004b9d40 loads53.0 from00545acc into renderer slot14.
const NORMAL_CITY_VERTICAL_FOV: f32 = openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV;

fn fresh_city_camera() -> (CameraSample, openmt2001::camera::BlockCamera) {
    use openmt2001::gameplay_values::camera as camera_values;
    // Normal4b9fa0->4b9d40 selects mode6 and writes4b9e5f..91. Mode6
    // has no pose callback at4e02d0, so it retains these exact floats.
    (
        CameraSample {
            eye: camera_values::WORLD_RESET_EYE,
            target: camera_values::WORLD_RESET_TARGET,
            up: [0., 1., 0.],
            vertical_fov: NORMAL_CITY_VERTICAL_FOV,
        },
        openmt2001::camera::BlockCamera {
            center: camera_values::FRESH_CITY_BLOCK_CENTER,
            angle: camera_values::FRESH_CITY_BLOCK_ANGLE,
            height: camera_values::FRESH_CITY_BLOCK_HEIGHT,
            radius: camera_values::FRESH_CITY_BLOCK_RADIUS,
        },
    )
}

fn update_locator_financial(
    locator: &mut Option<crate::locator::Locator>,
    status: &crate::live_host::Status,
) -> Result<(), String> {
    if let (Some(locator), Some(snapshot)) = (locator, status.financial.as_ref())
        && !locator.activity_watched()
    {
        locator.apply_financial_snapshot(snapshot.clone())?;
    }
    Ok(())
}

// Normal city owners call this after generic updates and BEFORE borrowing any
// draws for prepare/refresh/upload. Full CPU star capacity remains retained.
fn normal_city_scene_updates(
    scene: &mut Scene,
    camera: CameraSample,
    detail: Option<u8>,
    mut changed: Vec<usize>,
) -> Result<Vec<usize>, String> {
    if let Some(detail) = detail {
        changed.extend(scene.apply_normal_star_detail(detail, camera)?);
        changed.extend(scene.set_street_furniture_detail(detail)?);
        changed.extend(scene.set_station_detail_level(detail)?);
    }
    changed.sort_unstable();
    changed.dedup();
    Ok(changed)
}

fn sync_graphics_options(
    scene: &mut Scene,
    renderer: &Renderer,
    prepared: &mut PreparedScene,
    graphics: crate::settings_menu::GraphicsLevels,
    fog_enabled: bool,
) -> Result<(), String> {
    if scene.fog_enabled() != fog_enabled {
        scene.set_fog_enabled(fog_enabled)?;
        let cameras = scene
            .draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(scene.camera))
            .collect::<Vec<_>>();
        renderer.update_cameras(prepared, &cameras, scene.fog)?;
    }
    let mut changed = scene.apply_water_options(graphics.water_effects, graphics.detail)?;
    changed.extend(scene.apply_halo_options(graphics.halos, graphics.detail)?);
    changed.extend(scene.set_signal_distance(graphics.distance)?);
    changed.extend(scene.set_street_furniture_distance(graphics.distance)?);
    let updates = changed
        .into_iter()
        .map(|i| (i, scene.draws[i].borrowed()))
        .collect::<Vec<_>>();
    renderer.update_dynamic_vertices_batch(prepared, &updates)
}

fn city_snapshot_interval(construction_active: bool) -> std::time::Duration {
    if construction_active {
        // Structural refresh only. Per-frame construction presentation reads
        // the independent logic-tick publication (0x4b0cb0).
        std::time::Duration::from_millis(250)
    } else {
        std::time::Duration::from_secs(1)
    }
}

pub struct Paths {
    /// Offline fresh starts sample the clock unless a replay seed is explicit.
    pub offline_seed: Option<u32>,
    pub compatibility: crate::compatibility::Mode,
    pub installer: PathBuf,
    pub ffmpeg: PathBuf,
    pub scene: PathBuf,
    pub executable: PathBuf,
    pub map: PathBuf,
    pub quality: Option<String>,
    pub language: PathBuf,
    pub profile_root: PathBuf,
    pub save_root: PathBuf,
}
pub struct Assets {
    board_name: crate::board_selection::Name,
    //Process lifetime: moved into Intro, retained across city retirement.
    #[allow(dead_code)] // Retained for process lifetime and inspected by construction tests.
    pub(crate) primary_products: camera_live::main_construction::CompletedMainLayout,
    #[allow(dead_code)] // Retained for process lifetime and inspected by construction tests.
    pub(crate) ui_images: camera_live::process_images::Images,
    pub(crate) ui_text: camera_live::ui_text_resources::UiTextResources,
    pub(crate) process_runtime: crate::live_host::process_runtime::Handle,
    pub(crate) activity: crate::live_host::process_runtime::Activity,
    pub cursors: Option<crate::cursor::Images>,
    pub hardware_cursors: Option<crate::cursor::Images>,
    scene: Scene,
    flyby: Playback,
    flyby_hub: Vec<u8>,
    flyby_script: openmt2001::flyby_script::Retained,
    flyby_quality: Option<String>,
    opening: opening::Assets,
    opening_logos: bool,
    menu: Option<crate::menu::Assets>,
    inputs: Arc<SceneInputs>,
    selection: crate::selection::Assets,
    navigation: crate::navigation::Navigation,
    navigator: crate::navigator::Navigator,
    tooltip: crate::tooltip::Tooltip,
    pause_banner: crate::pause_banner::Assets,
    result_actors: crate::auction_scene::Assets,
    result_text: crate::result_presentation::text::Assets,
    result_firework_texture: crate::result_presentation::particles_gpu::FireworkTexture,
    result_medallions: crate::landlord_medallions::Assets,
    result_audio: crate::result_presentation::audio::Assets,
    end_menu_camera: Option<CameraSample>,
    auction_audio: crate::auction_audio::Assets,
    transport_audio: crate::transport_audio::Assets,
    backdrop_random_state: u32,
    era_audio: crate::era_audio::Assets,
    gameplay_sound: crate::gameplay_sound::Assets,
    time_panel: crate::time_panel::Assets,
    cash_arrow: crate::cash_arrow::Assets,
    dust: crate::dust_scene::Assets,
    game_options: crate::game_options::Assets,
    save_dialog: crate::save_dialog::Assets,
    settings_menu: crate::settings_menu::Assets,
    sidewalk_labels: crate::block_sidewalk_labels::Assets,
    tutorial_visual: crate::tutorial_visual::Overlay,
    city_pulse: Option<crate::city_pulse_scene::Assets>,
    strategic_scene: Option<crate::strategic_scene::Assets>,
}
impl Assets {
    pub(crate) fn set_spatial_audio(&mut self, enabled: bool) {
        self.transport_audio.spatial_enabled = enabled;
    }
    pub(crate) fn record_decoder_issue(&self, reason: &str) {
        openmt2001::media_decoder::record_unavailable(&self.inputs.capabilities, reason);
    }
    #[cfg(test)]
    pub fn load(paths: Paths) -> Result<Self, String> {
        Self::load_with_source_options(paths, "")
    }
    pub fn load_with_source_options(paths: Paths, source_options: &str) -> Result<Self, String> {
        Self::load_primary_path(paths, source_options)
    }
    #[cfg(test)]
    pub(crate) fn reordered_main(
        &self,
    ) -> Result<&camera_live::main_construction::CompletedMainLayout, String> {
        Ok(&self.primary_products)
    }
    fn load_primary_path(paths: Paths, source_options: &str) -> Result<Self, String> {
        let capabilities = openmt2001::executable::notice::Report::default();
        let _scope = capabilities.enter();
        let read = |path: PathBuf| {
            openmt2001::stall::read(&path, openmt2001::stall_site!("frontend asset file read"))
                .map_err(|e| e.to_string())
        };
        let build_file = read(paths.scene.content_join("BuildEditorModels/BuildFile.dat"))?;
        let executable = read(paths.executable)?;
        let game_data = Arc::new(openmt2001::executable::game_data::extract(
            &openmt2001::pe::PeImage::parse(&executable)?.with_source_language(
                &openmt2001::packed_language::PackedLanguage::load(
                    &paths.language.content_join("tycoon"),
                )?,
            ),
            capabilities.clone(),
        )?);
        let image = openmt2001::pe::PeImage::with_game_data(&executable, &game_data)?;
        let (process_runtime, activity) =
            crate::live_host::process_runtime::startup_from_data(&game_data, source_options)?;
        // Before any profile is opened: a profile that has not chosen a board
        // starts with the one that matches this copy's language.
        crate::board_selection::use_language_default(&paths.installer, &paths.language);
        let style = crate::block_sidewalk_labels::load_style(&image, &paths.installer)?;
        let directory = read(paths.scene.content_join("archive.DIR"))?;
        let archive = read(paths.scene.content_join("archive.bin"))?;
        let maps = paths.map.parent().ok_or("intro map parent")?.to_path_buf();
        let scripts = maps.parent().ok_or("script directory missing")?;
        let map = read(paths.map)?;
        let index = openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64)
            .map_err(|e| e.to_string())?;
        let mut ui_text = camera_live::ui_text_resources::UiTextResources::load_from_image(
            &image,
            &paths.installer,
            &paths.language,
            &index,
            &archive,
        )?;
        let cursors = Some(crate::cursor::Images::load(&index, &archive)?);
        let hardware_cursors = Some(crate::cursor::Images::load_hardware(&paths.installer)?);
        let mut ui_images = camera_live::process_images::Images::load_from_image(
            &image,
            &index,
            &archive,
            [640, 480],
        )?;
        let navigation = crate::navigation::Navigation::load_shared_with_image(
            &index, &archive, &image, &ui_images,
        )?;
        let mut selection = crate::selection::Assets::load(&image, &index, &archive)?;
        style.apply_blocks(&mut selection.blocks)?;
        let mut navigator = crate::navigator::Navigator::load_from_image(
            &index,
            &archive,
            &selection.blocks,
            &executable,
            &image,
        )?;
        //The current frontend selects the supplied USA board here.
        ui_text.install_usa_board(&executable, &paths.installer)?;
        let primary_products = {
            let mut prefix = Some(camera_live::main_construction::Prefix::load(
                &index,
                &archive,
                [640, 480],
                &mut ui_text,
                navigator.process_primitives_mut(),
                &mut ui_images,
            )?);
            let mut child5 = Some(
                camera_live::main_construction::AwaitingChild5::continue_child1(
                    &mut prefix,
                    &mut ui_text,
                    navigator.process_primitives_mut(),
                    &mut ui_images,
                )?,
            );
            let mut child2 = Some(
                camera_live::main_construction::AwaitingChild2::continue_child5(
                    &mut child5,
                    &mut ui_text,
                    navigator.process_primitives_mut(),
                    &mut ui_images,
                )?,
            );
            let mut parent_tail = Some(
                camera_live::main_construction::AwaitingParentTail::continue_child2(
                    &mut child2,
                    &mut ui_text,
                    navigator.process_primitives_mut(),
                    &mut ui_images,
                )?,
            );

            camera_live::main_construction::CompletedMainLayout::continue_parent_tail(
                &mut parent_tail,
                &mut ui_text,
                navigator.process_primitives_mut(),
                &mut ui_images,
            )?
        };
        let tooltip = crate::tooltip::Tooltip::load_shared(
            &index,
            &archive,
            &paths.installer,
            &paths.language,
            &ui_text,
        )?;
        let pause_banner = crate::pause_banner::Assets::load_shared(&ui_text)?;
        let result_actors = crate::auction_scene::Assets::load_result(&image, &index, &archive)?;
        let result_text = crate::result_presentation::text::Assets::load_shared(
            &index,
            &archive,
            &paths.installer,
            &paths.language,
            &ui_text,
        )?;
        let result_medallions = crate::landlord_medallions::Assets::load(&image, &index, &archive)?;
        let result_audio = crate::result_presentation::audio::Assets::load(
            &image,
            &paths.installer,
            &paths.ffmpeg,
        )?;
        let auction_audio = crate::auction_audio::Assets::load(&image, &paths.installer)?;
        let transport_audio = crate::transport_audio::Assets::load(&image, &paths.installer)?;
        let era_audio = crate::era_audio::Assets::load(&image, &paths.installer, &paths.ffmpeg)?;
        let gameplay_sound = crate::gameplay_sound::Assets::load(&image, &paths.installer)?;
        let time_panel = crate::time_panel::Assets::load_shared(
            &index,
            &archive,
            &paths.installer,
            &paths.language,
            &image,
            &ui_text,
        )?;
        let cash_arrow = crate::cash_arrow::Assets::load(&image, &index, &archive)?;
        let dust = crate::dust_scene::Assets::load(&index, &archive)?;
        let game_options =
            crate::game_options::Assets::load(&index, &archive, &paths.installer, &paths.language)?;
        let mut save_dialog =
            crate::save_dialog::Assets::load(&index, &archive, &paths.installer, &paths.language)?;
        let save_catalog = crate::campaign_store::load_catalog(&image, scripts)?;
        save_dialog.set_level_catalog(&save_catalog);
        let settings_menu = crate::settings_menu::Assets::load(
            &index,
            &archive,
            &paths.installer,
            &paths.language,
        )?;
        let sidewalk_labels = crate::block_sidewalk_labels::Assets::load(
            &index,
            &archive,
            &paths.installer,
            &selection.blocks,
            &style,
        )?;
        let tutorial_visual = crate::tutorial_visual::Overlay::at_city_start();
        let city_pulse = crate::city_pulse_scene::Assets::load_optional(&image, &index, &archive)?;
        let result_firework_texture =
            crate::result_presentation::particles_gpu::FireworkTexture::load(&index, &archive)?;
        let strategic_scene = crate::strategic_scene::Assets::load_optional(
            &image,
            &index,
            &archive,
            &selection.blocks,
        )?;
        let profile_root = paths.profile_root.clone();
        let menu = Some(crate::menu::Assets::load_shared(
            &index,
            &archive,
            &paths.installer,
            &paths.language,
            scripts,
            paths.profile_root,
            paths.save_root,
            &executable,
            &image,
            &ui_text,
        )?);
        let suncols = read(paths.installer.content_join("Standard/SUNCOLS.tga"))?;
        let hub = read(scripts.content_join("FLYBY1/hub.lua"))?;
        // Offline original startup reseeds the static registry from CRT time.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs() as u32;
        let (backdrop, flyby_script) = openmt2001::flyby_script::Retained::start(
            hub.clone(),
            paths.quality.clone(),
            seed,
            process_runtime
                .performance8b26cc()
                .map_err(|e| e.to_string())?,
        )?;
        let track = read(
            paths
                .installer
                .content_join("Standard/Cut_scenes")
                .content_join(&backdrop.track),
        )?;
        let track = Flyby::parse(&track)?;
        let flyby = Playback::new(&track)?;
        let phase = backdrop.hour;
        let opening = opening::Assets::load(&ui_images, &ui_text)?;
        let mut static_assembly = render_scene::StaticAssemblyCache::default();
        let scene = render_scene::assemble_with_static_cache(
            Request {
                build_file: &build_file,
                source: Source::Map(std::str::from_utf8(&map).map_err(|e| e.to_string())?),
                original: Some(OriginalAssets {
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: Some(&suncols),
                phase: Some(phase),
                camera: Some(flyby.sample(0.)?),
                width: crate::frame_target::LOGICAL_SIZE[0],
                height: crate::frame_target::LOGICAL_SIZE[1],
                animated: true,
            },
            Some(&style),
            Some(&game_data),
            Some(&mut static_assembly),
        )?;
        eprintln!(
            "Intro assembled: {} buildings, {} triangle vertices, {} camera samples; {} track / hour {phase}",
            scene.building_count,
            scene.vertex_count,
            flyby.duration_ticks(),
            backdrop.track
        );
        let character_names = crate::fresh_city::character_names(&image, &paths.language)?;
        drop(image);
        let shared_assets = Arc::new(std::sync::Mutex::new(SharedCityAssets::seeded(
            &executable,
            &directory,
            archive.len(),
            &suncols,
            &paths.installer,
            &paths.language,
            static_assembly,
            Arc::new(index),
        )));
        let inputs = Arc::new(SceneInputs {
            offline_seed: paths.offline_seed,
            game_data,
            capabilities,
            compatibility: paths.compatibility,
            style,
            process_runtime: Some(process_runtime.clone()),
            time_runtime: Default::default(),
            profile_root,
            character_names,
            installer: paths.installer,
            language: paths.language,
            build_file,
            executable,
            directory,
            archive,
            suncols,
            maps,
            shared_assets,
        });
        Ok(Self {
            board_name: Default::default(),
            process_runtime,
            activity,
            primary_products,
            ui_images,
            ui_text,
            cursors,
            hardware_cursors,
            inputs,
            scene,
            flyby,
            flyby_hub: hub,
            flyby_script,
            flyby_quality: paths.quality,
            opening,
            opening_logos: backdrop.logos,
            selection,
            navigation,
            navigator,
            tooltip,
            pause_banner,
            result_actors,
            result_text,
            result_firework_texture,
            result_medallions,
            result_audio,
            end_menu_camera: None,
            auction_audio,
            transport_audio,
            backdrop_random_state: openmt2001::startup_rng::Snapshot::from_seed(seed)
                .state(0x8af3ec),
            era_audio,
            gameplay_sound,
            time_panel,
            cash_arrow,
            dust,
            game_options,
            save_dialog,
            settings_menu,
            sidewalk_labels,
            tutorial_visual,
            city_pulse,
            strategic_scene,
            menu,
        })
    }
}

#[cfg(test)]
fn test_game_data(executable: &[u8]) -> Arc<openmt2001::game_data::GameDataStore> {
    Arc::new(
        openmt2001::executable::game_data::extract(
            &openmt2001::pe::PeImage::parse(executable).unwrap(),
            openmt2001::executable::notice::Report::current(),
        )
        .unwrap(),
    )
}

#[derive(Clone, PartialEq, Eq)]
struct SharedAssetsKey {
    executable_len: usize,
    executable_hash: [u64; 2],
    directory_len: usize,
    directory_hash: [u64; 2],
    archive_len: usize,
    suncols_len: usize,
    suncols_hash: [u64; 2],
    installer: PathBuf,
    language: PathBuf,
}

#[derive(Default)]
pub(crate) struct SharedCityAssets {
    key: Option<SharedAssetsKey>,
    static_assembly: Option<openmt2001::render_scene::StaticAssemblyCache>,
    archive_index: Option<Arc<openmt2001::archive::ArchiveIndex>>,
    styled_board: Option<(
        openmt2001::board_style::Style,
        Arc<openmt2001::board::Board>,
    )>,
    road_textures: Option<openmt2001::road_textures::Loader>,
    appearance_assets: Option<Arc<crate::save_appearance::Assets>>,
    static_details: Option<Arc<crate::static_detail::Resources>>,
    trees: Option<Arc<crate::tree_scene::Resources>>,
    people: Option<Arc<crate::people_scene::Resources>>,
    vehicles: Option<Arc<crate::vehicle_scene::Resources>>,
    transport: Option<Arc<crate::transport_scene::Resources>>,
    scaffolds: Option<Arc<construction_scaffold::Resources>>,
    landlord_medallions: Option<Arc<crate::landlord_medallions::Assets>>,
}

#[derive(Clone)]
pub(crate) struct SceneInputs {
    offline_seed: Option<u32>,
    /// Shared by Assets and every session/presentation worker for this source.
    game_data: Arc<openmt2001::game_data::GameDataStore>,
    capabilities: openmt2001::executable::notice::Report,
    process_runtime: Option<crate::live_host::process_runtime::Handle>,
    compatibility: crate::compatibility::Mode,
    style: openmt2001::board_style::Style,
    /// Native560a1c/560a20 persist across level widget reconstruction.
    time_runtime: Arc<std::sync::Mutex<crate::time_panel::Runtime>>,
    profile_root: PathBuf,
    character_names: [Vec<u8>; 10],
    installer: PathBuf,
    language: PathBuf,
    maps: PathBuf,
    build_file: Vec<u8>,
    executable: Vec<u8>,
    directory: Vec<u8>,
    archive: Vec<u8>,
    suncols: Vec<u8>,
    /// Immutable static assets and `StaticAssemblyCache` retained across city
    /// loads and transitions for this `SceneInputs`.
    shared_assets: Arc<std::sync::Mutex<SharedCityAssets>>,
}

struct StaticAppearanceContext<'a, 'b> {
    board: &'a openmt2001::board::Board,
    image: &'a openmt2001::pe::PeImage<'b>,
    hour: u32,
    /// Submit the fixed utility/marina details (004b7bbf). They belong to the
    /// scene, not to any prepared building, so exactly one static pass per
    /// scene assembly may include them.
    fixed_structures: bool,
}

/// Native 4b7fd0 submits pass-3 descriptors only after the building's
/// auxiliary model has reached unit scale. Status 4 receives a unit matrix
/// from 444ff0 even when its saved auxiliary scale bytes are zero.
pub(crate) fn detail_model_at_unit_scale(record: &[u8]) -> bool {
    let status = u32::from_le_bytes(record[0x14..0x18].try_into().unwrap());
    status == 4 || record[0x74..0x78] == 1f32.to_le_bytes()
}

/// The original483dd0 copies49 words into primary camera allocation0093af60.
/// 004e0590 interpolates eye/target; 004b4430 submits their current4c/58 triples.
/// The modern up input is at64. General original restore of that triple into
/// renderer up is unproven; SAVE_ONE matches the renderer's default[0,1,0].
/// Mode-specific orbit controls are not interchangeable, so derive V2's
/// block controls from that visible pose for subsequent human input.
fn saved_viewpoint(
    bytes: &[u8; 196],
    vertical_fov: f32,
) -> Result<(CameraSample, openmt2001::camera::BlockCamera), String> {
    let scalar = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let triple = |at| [scalar(at), scalar(at + 4), scalar(at + 8)];
    let eye = triple(0x4c);
    let target = triple(0x58);
    let up = triple(0x64);
    if eye
        .into_iter()
        .chain(target)
        .chain(up)
        .any(|x| !x.is_finite())
    {
        return Err("saved camera contains non-finite view coordinates".into());
    }
    let dx = eye[0] - target[0];
    let dz = eye[2] - target[2];
    let radius = dx.hypot(dz);
    if radius < 0.001 || up == [0.; 3] {
        return Err("saved camera has an invalid view direction or up vector".into());
    }
    let angle = dz.atan2(dx);
    let controls = openmt2001::camera::BlockCamera {
        center: [
            target[0] - angle.sin() * 25.,
            target[1],
            target[2] + angle.cos() * 25.,
        ],
        angle,
        height: eye[1],
        radius,
    };
    Ok((
        CameraSample {
            eye,
            target,
            up,
            vertical_fov,
        },
        controls,
    ))
}

// Ordinary restore copies tag100 to0093af60; normal reset supplies its FOV.
// Keep the generic saved_viewpoint helper available for other camera owners.
fn normal_saved_city_viewpoint(
    records: &[[u8; 196]; 2],
) -> Result<(CameraSample, openmt2001::camera::BlockCamera), String> {
    saved_viewpoint(&records[0], NORMAL_CITY_VERTICAL_FOV)
}

fn page_height(height: f32, up: bool) -> f32 {
    (height + if up { -10. } else { 10. }).clamp(20., height.max(400.))
}

pub(crate) fn internal_pointer(
    position: [f64; 2],
    size: [u32; 2],
    layout: crate::render_settings::FrameLayout,
) -> Option<[i32; 2]> {
    let [x, y, width, height] = crate::present::ui_rect(size, layout).map(f64::from);
    let scale = [width / 1280., height / 960.];
    if scale[0] <= 0. || scale[1] <= 0. {
        return None;
    }
    let point = [(position[0] - x) / scale[0], (position[1] - y) / scale[1]];
    let inside = if layout.preserves_ui_aspect_over_world() {
        point[0] <= 1280. && point[1] <= 960.
    } else {
        point[0] < 1280. && point[1] < 960.
    };
    if point[0] >= 0. && point[1] >= 0. && inside {
        Some(point.map(|v| v.round() as i32))
    } else {
        None
    }
}

/// Picking retains the full-window stretch mapping in aspect and widescreen modes.
pub(crate) fn world_pointer(
    position: [f64; 2],
    size: [u32; 2],
    layout: crate::render_settings::FrameLayout,
) -> Option<[i32; 2]> {
    internal_pointer(
        position,
        size,
        if layout.preserves_ui_aspect_over_world() {
            crate::render_settings::FrameLayout::Stretch
        } else {
            layout
        },
    )
}

/// Saved non-block views may start outside the normal block pan clamp.
/// Preserve their recorded pose during manual inspection; the arithmetic
/// mirrors BlockCamera::tick before its final ±500 center clamp.
fn saved_camera_tick(
    controls: &mut openmt2001::camera::BlockCamera,
    keys: [bool; 4],
) -> ([f32; 3], [f32; 3]) {
    let angle = f64::from(controls.angle);
    let sin = f64::from(angle.sin() as f32);
    let cos = f64::from(angle.cos() as f32);
    let target_x = f64::from(controls.center[0]) + sin * 25.;
    let target_z = (f64::from(controls.center[2]) - cos * 25.) as f32;
    let target = [target_x as f32, controls.center[1], target_z];
    let eye = [
        (angle.cos() * f64::from(controls.radius) + target_x) as f32,
        controls.height,
        (angle.sin() * f64::from(controls.radius) + f64::from(target_z)) as f32,
    ];
    for (enabled, dx, dz) in [
        (keys[0], -sin * 2., cos * 2.),
        (keys[1], sin * 2., -cos * 2.),
        (keys[2], cos * 2., sin * 2.),
        (keys[3], -cos * 2., -sin * 2.),
    ] {
        if enabled {
            controls.center[0] = (f64::from(controls.center[0]) + dx) as f32;
            controls.center[2] = (f64::from(controls.center[2]) + dz) as f32;
        }
    }
    (eye, target)
}

/// Mode 12's 50 Hz callback: emit the current keyboard pose, then apply the
/// right-button mouse delta. The horizontal orbit appears on the next tick.
#[cfg(test)]
fn mode12_input_tick(
    controls: &mut openmt2001::camera::BlockCamera,
    saved_camera: bool,
    keys: [bool; 4],
    drag: [i32; 2],
    sensitivity: i32,
    invert_vertical: bool,
) -> Result<([f32; 3], [f32; 3]), String> {
    mode12_input_tick_with_height(
        controls,
        saved_camera,
        keys,
        drag,
        sensitivity,
        invert_vertical,
        false,
    )
}
fn mode12_input_tick_with_height(
    controls: &mut openmt2001::camera::BlockCamera,
    saved_camera: bool,
    keys: [bool; 4],
    drag: [i32; 2],
    sensitivity: i32,
    invert_vertical: bool,
    low_height: bool,
) -> Result<([f32; 3], [f32; 3]), String> {
    let mut pose = if saved_camera {
        saved_camera_tick(controls, keys)
    } else {
        controls.tick(keys)
    };
    if drag != [0; 2] {
        controls.right_drag(
            &mut pose,
            drag,
            sensitivity,
            invert_vertical,
            false,
            low_height,
        )?;
    }
    Ok(pose)
}

/// The player's input to one legacy camera callback.
#[derive(Clone, Copy, Debug, Default)]
struct CameraCallbackInput {
    keys: [bool; 4],
    drag: [i32; 2],
    buttons: [bool; 2],
}
impl CameraCallbackInput {
    /// Tutorial `Interface.DisableCameraControl` (and DisableAllControls)
    /// remove the player's input but leave the callback running.
    fn gated(self, disabled: bool) -> Self {
        if disabled { Self::default() } else { self }
    }
}

/// The independent script-owned camera gate (0x920889). Prompt activation
/// and `DisableAllControls` disable UI trees, leaving camera callbacks and
/// physical input admitted.
fn camera_input_disabled(tutorial: Option<crate::live_host::TutorialControls>) -> bool {
    tutorial.is_some_and(crate::live_host::TutorialControls::camera_input_disabled)
}

/// The legacy camera state one callback advances.
struct LegacyCamera<'a> {
    controls: &'a mut openmt2001::camera::BlockCamera,
    building_angle: &'a mut f32,
    building_camera: bool,
    build_visible: bool,
    saved_camera: bool,
    inertia: &'a mut openmt2001::camera::BlockCameraInertia,
}

/// One 50 Hz legacy camera callback: steer the block or building controls by
/// the input, then ease the inertia toward the resulting pose (0x4e03c9).
fn legacy_camera_callback(
    camera: LegacyCamera,
    input: CameraCallbackInput,
    sensitivity: i32,
    invert_vertical: bool,
    low_height: bool,
) -> Result<(), String> {
    // 0x482620 excludes Build from translation only, including its clamp.
    let translation_blocked = camera.build_visible && !camera.building_camera;
    let input = if translation_blocked {
        CameraCallbackInput {
            keys: [false; 4],
            drag: if input.buttons == [false, true] {
                input.drag
            } else {
                [0; 2]
            },
            ..input
        }
    } else {
        input
    };
    let (eye, target) = if input.buttons == [true, true] && !translation_blocked {
        crate::navigation::pan_tick(
            camera.controls,
            camera.building_camera.then_some(camera.building_angle),
            input.keys,
            input.drag,
            sensitivity,
        )?
    } else if camera.building_camera {
        crate::navigation::building_tick_with_height(
            camera.controls,
            camera.building_angle,
            input.keys,
            input.drag,
            sensitivity,
            invert_vertical,
            low_height,
        )?
    } else {
        mode12_input_tick_with_height(
            camera.controls,
            camera.saved_camera || translation_blocked,
            input.keys,
            input.drag,
            sensitivity,
            invert_vertical,
            low_height,
        )?
    };
    camera.inertia.tick(eye, target);
    Ok(())
}

#[derive(Clone)]
struct DetailSpan {
    category: usize,
    center: [f32; 2],
    draw: usize,
    start: usize,
    positions: Vec<[f32; 3]>,
    pivot_y: f32,
    presentation: Option<(bool, u32)>,
}

#[derive(Clone, Default)]
struct DetailVisibility {
    spans: Vec<DetailSpan>,
}
impl DetailVisibility {
    fn add(
        &mut self,
        scene: &Scene,
        category: usize,
        center: [f32; 2],
        draw: usize,
        vertices: std::ops::Range<usize>,
        pivot_y: f32,
    ) -> Result<(), String> {
        let source = scene.draws.get(draw).ok_or("detail span draw missing")?;
        let slice = source
            .vertices
            .get(vertices.clone())
            .ok_or("detail span leaves draw")?;
        if !slice.is_empty() {
            self.spans.push(DetailSpan {
                category,
                center,
                draw,
                start: vertices.start,
                positions: slice
                    .iter()
                    .map(|vertex| [vertex[0], vertex[1], vertex[2]])
                    .collect(),
                pivot_y,
                presentation: None,
            });
        }
        Ok(())
    }

    /// Original 4b7fd0 pass3 scales each descriptor's Y axis through the
    /// 50-unit depth band, then skips category details past far. Ordinary
    /// pass1 building materials remain submitted at every setting.
    fn reframe(
        &mut self,
        scene: &mut Scene,
        camera: CameraSample,
        distance: u8,
    ) -> Result<Vec<usize>, String> {
        let factor = crate::people_scene::Policy::distance_factor(u32::from(distance))?;
        let fade = crate::category_distance::Fade::from_factor(factor)
            .with_distance_scale(scene.draw_distance_scale());
        let view = openmt2001::camera::scene_view_with_up(camera.eye, camera.target, camera.up);
        let frustum = crate::selection::CategoryFrustum::with_distance_scale(
            camera,
            scene.draw_distance_scale(),
            scene.world_size,
        )?;
        let mut visibility = std::collections::BTreeMap::new();
        let mut changed = Vec::new();
        for span in &mut self.spans {
            let scale = if let Some(&scale) = visibility.get(&span.category) {
                scale
            } else {
                let depth = openmt2001::camera::translated_scene_view(
                    view,
                    [span.center[0], 0., span.center[1]],
                )[11];
                let scale = if frustum.visible(
                    span.category,
                    span.center,
                    scene.category_model_heights.get(&span.category).copied(),
                )? {
                    fade.detail_scale(depth)
                } else {
                    None
                };
                visibility.insert(span.category, scale);
                scale
            };
            let presentation = (scale.is_some(), scale.unwrap_or(0.).to_bits());
            if span.presentation == Some(presentation) {
                continue;
            }
            let draw = scene
                .draws
                .get_mut(span.draw)
                .ok_or("detail span draw missing")?;
            let vertices = draw
                .vertices
                .get_mut(span.start..span.start + span.positions.len())
                .ok_or("detail span leaves draw")?;
            let hidden = span.positions[0];
            for (vertex, &position) in vertices.iter_mut().zip(&span.positions) {
                if let Some(scale) = scale {
                    vertex[..3].copy_from_slice(&[
                        position[0],
                        span.pivot_y + (position[1] - span.pivot_y) * scale,
                        position[2],
                    ]);
                } else {
                    vertex[..3].copy_from_slice(&hidden);
                }
            }
            span.presentation = Some(presentation);
            changed.push(span.draw);
        }
        changed.sort_unstable();
        changed.dedup();
        Ok(changed)
    }
}

/// Incremental city snapshot payload when the worker reuses the retained city
/// geometry/layout without cloning or shipping the full `Scene`.
struct RetainedCityUpdate {
    saved_business_catalog: Option<openmt2001::business_pool::BusinessCatalog>,
    saved_commodity_rows: Option<[[u8; 0x1c]; 32]>,
    inspection_buildings: Vec<openmt2001::render_scene::InspectionBuilding>,
    /// Current game hour; when it differs from `Inspection::relight_hour`, the
    /// draw thread runs `Scene::relight_for_hour(hour, camera)` (sampling
    /// counter 0 and re-baking inactive fallback water) before `advance_daylight`.
    hour: u32,
    /// Active 64x64 night window texture `(revision, pixels)` if present.
    window_texture: Option<(u64, Arc<[u8]>)>,
    /// Updated scaffold draws (same count as `scaffold_range`) when active or
    /// transitioning back to idle.
    scaffold_draws: Option<Vec<openmt2001::render_scene::OwnedDraw>>,
    /// Scaffold draw range in the retained scene.
    scaffold_range: std::ops::Range<usize>,
    /// Building count of the retained city (for assertions and diagnostics).
    #[cfg(test)]
    building_count: usize,
    /// Total draw count of the retained city + overlays before draw-side pulse/smoke.
    draw_count: usize,
}

enum LoadedScene {
    /// Initial load, structural rebuild, or overlay/texture layout change.
    Full(Box<Scene>),
    /// Unchanged city geometry/layout: draw thread keeps `previous.scene` and
    /// `previous.prepared` and applies only this small delta in place.
    Retained(Box<RetainedCityUpdate>),
}

#[cfg(test)]
impl LoadedScene {
    fn full(&self) -> &Scene {
        match self {
            Self::Full(scene) => scene,
            Self::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }

    fn full_mut(&mut self) -> &mut Scene {
        match self {
            Self::Full(scene) => scene,
            Self::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }

    fn into_full(self) -> Scene {
        match self {
            Self::Full(scene) => *scene,
            Self::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }
}

struct LoadedInspection {
    tutorial_session: bool,
    navigator_input: Option<crate::live_host::navigator_input::Ui>,
    camera_epoch: Option<openmt2001::level_startup::SourceEpoch>,
    camera_publisher: Option<crate::save_menu::camera_source::Publisher>,
    camera_inbox: Option<crate::live_host::camera_bridge::Inbox>,
    camera_script_inbox: Option<crate::live_host::camera_bridge::Inbox>,
    save_profile_root: Option<PathBuf>,
    logic_tick: Option<u32>,
    construction_active: bool,
    construction: Option<construction_scaffold::Layer>,
    music_era: Option<u32>,
    environment_time: Option<(u32, u32)>,
    /// Game hour at the time of snapshot (used to track `relight_for_hour` on
    /// the draw thread across retained refreshes).
    snapshot_hour: Option<u32>,
    /// Active night window texture revision at the time of snapshot.
    window_texture_revision: Option<u64>,
    /// Monotonic layout version bumped whenever a `LoadedScene::Full` is emitted.
    layout_version: u64,
    /// Shared with the worker's `SnapshotCache`: the draw thread stores
    /// `layout_version` on commit so retries after a deferred full refresh
    /// automatically resend `LoadedScene::Full`.
    committed_layout: Option<Arc<std::sync::atomic::AtomicU64>>,
    // Import provenance only. A later live owner must move across refresh;
    // never export this stale pair as current state after camera movement.
    imported_cameras: Option<openmt2001::camera::bank::Capture>,
    saved_viewpoint: Option<(CameraSample, openmt2001::camera::BlockCamera)>,
    saved_prior_mode: Option<u32>,
    interim_load_mode: interim_load_mode::Pending,
    saved_auction: Option<crate::session_save::AuctionContinuation>,
    restored_presentation: Vec<openmt2001::session::restore::Presentation>,
    auction_requests: Option<mpsc::Receiver<crate::auction_bridge::Request>>,
    auction_audio_requests: Option<mpsc::Receiver<crate::auction_audio::Request>>,
    transport_audio_requests: Option<mpsc::Receiver<crate::transport_audio::Request>>,
    era_audio_requests: Option<mpsc::Receiver<crate::era_audio::Request>>,
    gameplay_sound_requests: Option<mpsc::Receiver<crate::gameplay_sound::Request>>,
    reuse_city: bool,
    player_info: Option<crate::player_info::State>,
    navigator_owners: Vec<Option<crate::navigator::Owner>>,
    block_information: Option<crate::block_information::Report>,
    city_people: Option<crate::city_people::Report>,
    runtime_locator: Option<crate::locator::RuntimeInputs>,
    consumer_polls: Option<[crate::consumer_polls::Poll; 52]>,
    city_ownership: Option<crate::city_ownership::Ownership>,
    city_rights: Option<crate::city_rights::Rights>,
    city_prestige: Option<crate::city_prestige::Prestige>,
    comparison: Option<crate::comparison::Data>,
    trees: Option<crate::tree_scene::Layer>,
    people: Option<crate::people_scene::Layer>,
    vehicles: Option<crate::vehicle_scene::Layer>,
    transport: Option<crate::transport_scene::Layer>,
    // Dropping this channel releases the worker's thread-affine Lua VM/world.
    fresh_session: Option<mpsc::Sender<FreshRequest>>,
    scene: LoadedScene,
    detail_visibility: DetailVisibility,
    /// Retained material draws whose initialized building pose changed.
    updated_city_draws: Vec<usize>,
    /// Scene draws holding the 4b3230 landlord corner medallions.
    landlord_medallion_draws: std::ops::Range<usize>,
    status: Option<(String, u32, u32)>,
}

#[cfg(test)]
impl LoadedInspection {
    fn is_retained(&self) -> bool {
        matches!(self.scene, LoadedScene::Retained(_))
    }

    fn commit_layout(&self) {
        if let Some(committed) = &self.committed_layout {
            committed.store(self.layout_version, std::sync::atomic::Ordering::Release);
        }
    }

    fn full_scene(&self) -> &Scene {
        match &self.scene {
            LoadedScene::Full(scene) => scene,
            LoadedScene::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }

    fn full_scene_mut(&mut self) -> &mut Scene {
        match &mut self.scene {
            LoadedScene::Full(scene) => scene,
            LoadedScene::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }

    fn into_full_scene(self) -> Scene {
        match self.scene {
            LoadedScene::Full(scene) => *scene,
            LoadedScene::Retained(_) => panic!("expected full Scene, got RetainedCityUpdate"),
        }
    }
}

type ResolvedAppearanceBuilding = (
    openmt2001::scene::SceneBuilding,
    Result<openmt2001::save::appearance::ModelIdentity, String>,
);

#[derive(Default)]
struct SnapshotCache {
    /// Converted era road textures for the retained city's road pages.
    road_textures: openmt2001::road_textures::Loader,
    /// Cached styled board (deterministic from executable + style).
    styled_board: Option<Arc<openmt2001::board::Board>>,
    /// Exact renderer inputs, compared directly; simulation remains authoritative.
    buildings: Vec<[u8; 0x394]>,
    /// Linked business+6c values consumed by the category detail renderer.
    appearance_business_states: std::collections::BTreeMap<usize, u32>,
    hour: u32,
    /// Hour `city` itself was last relit to; may lag `hour` on retained
    /// refreshes and is caught up lazily only when `city` is cloned for a full
    /// scene delivery.
    city_hour: u32,
    /// Game era (decade) last applied to `city`.
    era: Option<u32>,
    /// Last 4b3230 landlord medallion ownership table sent in a full scene.
    landlord_medallion_characters: Option<[Option<u8>; 52]>,
    scaffold_range: std::ops::Range<usize>,
    landlord_medallion_draws: std::ops::Range<usize>,
    snapshot_draw_count: usize,
    has_trees: bool,
    layout_version: u64,
    committed_layout: Arc<std::sync::atomic::AtomicU64>,
    #[cfg(test)]
    city_clone_count: usize,
    city: Option<Scene>,
    base_watermark: Option<openmt2001::render_scene::BaseCityWatermark>,
    base_camera: Option<CameraSample>,
    detail_visibility: DetailVisibility,
    appearance_assets: Option<Arc<crate::save_appearance::Assets>>,
    appearance_cache: crate::save_appearance::AppearanceCache,
    static_details: Option<Arc<crate::static_detail::Resources>>,
    static_detail_cache: crate::static_detail::StaticDetailCache,
    resolved_appearance_buildings:
        std::collections::HashMap<(usize, [u8; 0x40]), ResolvedAppearanceBuilding>,
    fixed_detail_templates: Option<Vec<Vec<openmt2001::save::appearance::RendererTemplate>>>,
    #[cfg(test)]
    static_detail_ranges: Vec<std::ops::Range<usize>>,
    /// Test-only: rebuild as before the retained game-data store was passed to
    /// the assembler (each PE image extracts the executable's data itself).
    #[cfg(test)]
    cold_extraction: bool,
    /// Test-only: bypass static assembly caches to compare against the
    /// uncached rebuild path in the same binary.
    #[cfg(test)]
    cold_static_assembly: bool,
    /// Reusable static assembly caches (setup/board, FontPanels atlas,
    /// sky/star tables, static halo assets, and scenery meshes).
    static_assembly: openmt2001::render_scene::StaticAssemblyCache,
    /// Fixed-structure vertex spans (draw, vertices), drawn without the
    /// category visibility gate.
    #[cfg(test)]
    fixed_detail_spans: Vec<(usize, std::ops::Range<usize>)>,
    trees: Option<std::sync::Arc<crate::tree_scene::Resources>>,
    tree_instances: Option<(u64, std::sync::Arc<crate::tree_scene::Instances>)>,
    people: Option<Arc<crate::people_scene::Resources>>,
    vehicles: Option<Arc<crate::vehicle_scene::Resources>>,
    transport: Option<Arc<crate::transport_scene::Resources>>,
    scaffolds: Option<Arc<construction_scaffold::Resources>>,
    construction_source: construction_scaffold::Source,
    scaffolds_active: bool,
    landlord_medallions: Option<Arc<crate::landlord_medallions::Assets>>,
}
enum WorkerStart {
    Connected(Box<connected_start::Prepared>),
    Skirmish(crate::menu::skirmish_route::Request),
    Fresh(crate::singleplayer::Setup),
    Saved(PathBuf, Option<PathBuf>),
}
struct ResultSnapshot {
    presentation: crate::fresh_city::result::ResultPresentation,
    tick: u32,
    hour: u32,
    counter: u32,
}
struct PendingPropertyInspection {
    category: u32,
    reply: mpsc::Receiver<Result<crate::fresh_city::property::Inspection, String>>,
}
struct PendingRightsInspection {
    category: u32,
    reply: mpsc::Receiver<Result<openmt2001::property_rights::Inspection, String>>,
}
/// Original 4c39ed chooses Block Information for building+1c == -1;
/// 4c39f3 chooses the building controller once a business is linked.
pub(crate) fn building_has_management_link(
    building: &openmt2001::render_scene::InspectionBuilding,
) -> bool {
    building.business().is_some() || building.initialized_apartment.is_some()
}
/// The notice list's left-press hit test (0x420a70 event 4). Every active row is
/// tested in every view mode, City View included. `None` means no row is under
/// the pointer; `Some(None)` is a hit on a notice whose block is not presented.
/// The result is an index into `blocks`.
fn notice_click_block(
    notices: &[openmt2001::notifications::Notice],
    pointer: Option<[f32; 2]>,
    blocks: &[openmt2001::board::Block],
) -> Option<Option<usize>> {
    let category = crate::notice_panel::View::category(notices, pointer)?;
    Some(blocks.iter().position(|b| b.id == category as usize))
}
/// Main-panel mode0 is restored on deselection (41eb40/41f290).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InformationTarget {
    Welcome,
    Block(crate::selection::Hit),
    Business,
}
fn information_target(
    selected: Option<crate::selection::Hit>,
    buildings: &[openmt2001::render_scene::InspectionBuilding],
) -> InformationTarget {
    match selected {
        None => InformationTarget::Welcome,
        Some(hit)
            if hit
                .building
                .is_some_and(|i| building_has_management_link(&buildings[i])) =>
        {
            InformationTarget::Business
        }
        Some(hit) => InformationTarget::Block(hit),
    }
}

#[cfg(test)]
#[test]
fn no_city_selection_restores_welcome_information() {
    assert_eq!(information_target(None, &[]), InformationTarget::Welcome);
    let hit = crate::selection::Hit {
        category: 0,
        building: None,
    };
    assert_eq!(
        information_target(Some(hit), &[]),
        InformationTarget::Block(hit)
    );
    assert_eq!(information_target(None, &[]), InformationTarget::Welcome);
}

/// Picking returns a geometry-vector index; reports and transactions use the
/// native category ID. The original board omits inactive slots 40 and 45.
pub(crate) fn utility_report_category(
    selected: Option<crate::selection::Hit>,
    blocks: &[openmt2001::board::Block],
    report: Option<&crate::block_information::Report>,
) -> Option<usize> {
    let selected = selected?;
    let category = blocks.get(selected.category)?.id;
    let report = report?;
    (selected.building.is_none()
        && (report.categories.get(category)?.is_some()
            || report.utility_categories.contains(&category)
            || report.railroads.is_some() && report.railroad_categories.contains(&category)))
    .then_some(category)
}

/// Scene buildings and report hyperlinks retain native IDs; Hit addresses the
/// active geometry vector, which omits original category slots 40 and 45.
pub(crate) fn inspection_hit(
    blocks: &[openmt2001::board::Block],
    native_category: usize,
    building: Option<usize>,
) -> Option<crate::selection::Hit> {
    Some(crate::selection::Hit {
        category: blocks
            .iter()
            .position(|block| block.id == native_category)?,
        building,
    })
}
#[cfg(test)]
struct DispatchProbe {
    pause: [u8; 9],
    tasks: Vec<openmt2001::timers::Task>,
    frequency: (f32, Option<usize>, Option<usize>),
}
enum FreshRequest {
    TutorialLink,
    Chat(Vec<u8>, openmt2001::network::chat::Recipients),
    #[cfg(test)]
    DispatchProbe(mpsc::Sender<DispatchProbe>),
    CameraTurn {
        turn: camera_producer::Turn,
        reply: mpsc::Sender<Result<camera_producer::Payload, String>>,
    },
    PickedCameraTurn {
        picks: Vec<crate::tutorial_two_interaction::Pick>,
        turn: camera_producer::Turn,
        reply: mpsc::Sender<Result<camera_producer::Payload, String>>,
    },
    UiCameraReady {
        reply: mpsc::Sender<Result<(), String>>,
    },
    PropertyRights {
        category: u32,
        panel_mode: u8,
        activate: bool,
        reply: mpsc::Sender<Result<openmt2001::property_rights::Inspection, String>>,
    },
    PropertyOffer {
        request: crate::utility_report::PropertyRequest,
        reply: mpsc::Sender<Result<crate::fresh_city::property::Inspection, String>>,
    },
    SaveSelected {
        target: crate::save_menu::Target,
        camera: CameraSample,
        // Event-thread by-value cut; Some is supplied only by the live owner.
        capture: Option<Box<openmt2001::camera::bank::Capture>>,
        game_mode: u32,
        interface_mode: u32,
        reply: mpsc::Sender<Result<PathBuf, String>>,
    },
    /// A stopping game's last save of this city (see `emergency_save.rs`).
    /// Unlike `SaveSelected` it does not need Options to be open.
    EmergencySave {
        camera: CameraSample,
        game_mode: u32,
        interface_mode: u32,
        reply: mpsc::Sender<Result<PathBuf, String>>,
    },
    /// Instant F5 quick-save to the active profile's `quicksave.sav`.
    QuickSave {
        camera: CameraSample,
        game_mode: u32,
        interface_mode: u32,
        reply: mpsc::Sender<Result<PathBuf, String>>,
    },
    DeleteSave {
        id: String,
        reply: mpsc::Sender<Result<(), String>>,
    },
    ResultState {
        reply: mpsc::Sender<Result<ResultSnapshot, String>>,
    },
    ResultCredits {
        reply: mpsc::Sender<Result<crate::fresh_city::result::ResultPresentation, String>>,
    },
    ResultEvent {
        name: &'static str,
        reply: mpsc::Sender<Result<crate::fresh_city::result::ResultPresentation, String>>,
    },
    ResultComplete {
        reply: mpsc::Sender<Result<crate::live_host::Status, String>>,
    },
    InspectOperations {
        building: usize,
        bounds: [f32; 4],
        reply: mpsc::Sender<Result<crate::business_operations::Inspection, String>>,
    },
    BusinessOperation {
        building: usize,
        action: openmt2001::business_controls::Action,
        reply: mpsc::Sender<Result<bool, String>>,
    },
    Card(crate::fresh_city::cards::Action),
    AuctionButton(u32),
    Stats(openmt2001::stats_panel::Action),
    ScenarioReminder,
    DismissMarketShare,
    HumanDialog(
        crate::human_dialog::Reply,
        mpsc::Sender<Vec<crate::prompt::Request>>,
    ),
    ResidentMarkers {
        reply: mpsc::Sender<Result<Vec<openmt2001::people_markers::Marker>, String>>,
    },
    Residents {
        reply: mpsc::Sender<Result<crate::people_scene::Layer, String>>,
    },
    Citizen {
        query: citizen::Query,
        reply: mpsc::Sender<Result<Option<citizen::Snapshot>, String>>,
    },
    ResidentReport {
        query: openmt2001::primary_report_activity::ResidentQuery,
        reply: mpsc::Sender<Result<openmt2001::citizen::Report, String>>,
    },
    CitizenShortcutGate {
        reply: mpsc::Sender<u8>,
    },
    NextCitizen {
        after: Option<usize>,
        reply: mpsc::Sender<Result<Option<citizen::Snapshot>, String>>,
    },
    Vehicles {
        reply: mpsc::Sender<Result<crate::vehicle_scene::Layer, String>>,
    },
    Transport {
        reply: mpsc::Sender<Result<crate::transport_scene::Layer, String>>,
    },
    EditBusiness {
        target: crate::business_edit::Target,
        action: crate::business_edit::Action,
        /// Identical repeat pulses of a held arrow, applied in one round trip.
        steps: u32,
        reply: mpsc::Sender<Result<[u8; 544], String>>,
    },
    ReportActivity(openmt2001::business_report::activity::Subscription),
    WatchOperations(openmt2001::primary_report_activity::OperationsWatch),
    WatchResidentReport(openmt2001::primary_report_activity::ResidentWatch),
    WatchAuctionMap(
        std::sync::Weak<std::sync::Mutex<openmt2001::auction_panel::map_hover::Activity>>,
    ),
    #[cfg(test)]
    Run(bool),
    Focus(focus::Event),
    Options {
        open: bool,
        reply: mpsc::Sender<Result<(), String>>,
    },
    ToggleSpeed,
    StepSpeed {
        action: crate::live_host::turbo_speed::Action,
        turbo_enabled: bool,
    },
    ComparisonMode(usize),
    PropertyReportCompletion {
        category: usize,
        today: bool,
    },
    DismissPrompt(u32, Option<mpsc::Sender<Vec<crate::prompt::Request>>>),
    TutorialControl(u32),
    TutorialProducer {
        control: u32,
        event: u32,
    },
    TutorialPick(crate::tutorial_two_interaction::Pick),
    WindowTexturePublished(u64),
    Status {
        camera: [f32; 3],
        reply: mpsc::Sender<crate::live_host::Status>,
    },
    LogicTick(mpsc::Sender<crate::time_panel::ClockSample>),
    Planning {
        category: usize,
        reply: mpsc::Sender<Result<crate::build_panel::Context, String>>,
    },
    WatchStrategic(std::sync::Weak<std::sync::Mutex<crate::locator::activity::Activity>>),
    WatchPlanning(std::sync::Weak<std::sync::Mutex<crate::build_panel::Activity>>),
    BuildDrag {
        category: usize,
        reply: mpsc::Sender<crate::build_panel::PlacementReply>,
    },
    ClearBuildPreview,
    Build {
        form: crate::build_panel::Request,
        submit: bool,
        reply: mpsc::Sender<crate::fresh_city::BuildReply>,
    },
    Inspect {
        camera: CameraSample,
        reply: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
    },
}
#[path = "intro/scene_inputs.rs"]
mod scene_inputs;
type ToolbarCacheKey = (
    bool,
    Option<usize>,
    [Option<crate::locator::toolbar_collapse::Backing>; 3],
    u64,
);
type CardPanelCacheKey = (crate::card_panel::Panel, [u8; 4], u64);
type PromptCacheKey = (u64, crate::prompt::Request, [u8; 4], [u32; 2], u64);
type PulseCacheKey = (u64, u8, CameraSample, [f32; 16]);
type SmokeCacheKey = (
    u64,
    u8,
    u32,
    CameraSample,
    [f32; 16],
    Option<openmt2001::render::EyeFog>,
);

/// Retained GPU overlay scenes and city-effect upload keys for live inspection.
/// Avoids recreating and immediately dropping temporary `PreparedScene` Metal/GPU
/// buffers every rendered frame when HUD controls and overlays are unchanged.
#[derive(Default)]
pub(in crate::intro) struct HudOverlayCache {
    pub(in crate::intro) ordinary_transition: Option<((usize, u64), PreparedScene)>,
    pub(in crate::intro) ordinary_toolbar: Option<(ToolbarCacheKey, PreparedScene)>,
    pub(in crate::intro) planning_entry: Option<((bool, u64), PreparedScene)>,
    pub(in crate::intro) card_entry: Option<((usize, u64), PreparedScene)>,
    pub(in crate::intro) card_panel: Option<(CardPanelCacheKey, PreparedScene)>,
    pub(in crate::intro) prompt_panel: Option<(PromptCacheKey, PreparedScene)>,
    pub(in crate::intro) business_panel: Option<(u64, Vec<crate::ui::Surface>, PreparedScene)>,
    pub(in crate::intro) pulse_key: Option<PulseCacheKey>,
    pub(in crate::intro) smoke_key: Option<SmokeCacheKey>,
    pub(in crate::intro) mr_monopoly_camera:
        Option<([f32; 16], Option<openmt2001::render::EyeFog>)>,
}

impl HudOverlayCache {
    pub(in crate::intro) fn invalidate_city_effects(&mut self) {
        self.pulse_key = None;
        self.smoke_key = None;
        self.mr_monopoly_camera = None;
    }
}

pub(crate) struct Inspection {
    navigator_input: Option<crate::live_host::navigator_input::Ui>,
    citizen: citizen::State,
    tutorial_start: camera_producer::TutorialStart,
    music_admission: Option<focus::MusicAdmission>,
    camera_epoch: Option<openmt2001::level_startup::SourceEpoch>,
    camera_turns: std::collections::VecDeque<camera_producer::Pending>,
    camera_producer: Option<camera_producer::Producer>,
    camera_ready: Option<mpsc::Receiver<Result<(), String>>>,
    ui_graph: Option<camera_live::ui_graph::UiGraphState>,
    camera_navigation: Option<camera_live::navigation::State>,
    camera_focus: camera_live::focus::Focus,
    navigation_click_latched: bool,
    camera_endpoint: Option<camera_live::endpoint::Endpoint>,
    camera_script_inbox: Option<crate::live_host::camera_bridge::Inbox>,
    camera_capture_pending: Option<(
        crate::save_menu::Target,
        mpsc::Receiver<Result<openmt2001::camera::bank::Capture, String>>,
    )>,
    camera_ui: Option<camera_live::State>,
    save_profile_root: Option<PathBuf>,
    saved_camera: bool,
    result_pending: Option<mpsc::Receiver<Result<ResultSnapshot, String>>>,
    result: Option<ResultView>,
    auction_requests: Option<mpsc::Receiver<crate::auction_bridge::Request>>,
    auction_audio_requests: Option<mpsc::Receiver<crate::auction_audio::Request>>,
    auction_audio_player: crate::auction_audio::Player,
    transport_audio_requests: Option<mpsc::Receiver<crate::transport_audio::Request>>,
    transport_audio_player: crate::transport_audio::Player,
    era_audio_requests: Option<mpsc::Receiver<crate::era_audio::Request>>,
    era_audio_player: crate::era_audio::Player,
    gameplay_sound_requests: Option<mpsc::Receiver<crate::gameplay_sound::Request>>,
    gameplay_sound_player: crate::gameplay_sound::Player,
    auction: crate::auction_bridge::View,
    auction_panel: crate::auction_panel::View,
    notifications: crate::notice_panel::View,
    planning: Option<crate::build_view::State>,
    planning_pending: Option<mpsc::Receiver<Result<crate::build_panel::Context, String>>>,
    planning_pressed: bool,
    live_status: Option<crate::live_host::Status>,
    time_panel: crate::time_panel::View,
    cash_arrow: crate::cash_arrow::View,
    dust: crate::dust_scene::View,
    time_pressed: Option<crate::time_panel::Button>,
    game_options: crate::game_options::View,
    save_dialog: crate::save_dialog::View,
    /// Secondary-group panel fade behind the 88c0d4 confirmations.
    secondary_fade: crate::modal_frame::GroupFade,
    save_pending: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    quicksave_pending: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    connected: bool,
    options_ack: options_ack::Gate,
    save_delete_pending: Option<mpsc::Receiver<Result<(), String>>>,
    settings_menu: crate::settings_menu::View,
    pulse_draw: Option<usize>,
    pulse_state: Option<openmt2001::pulse_lights::PulseLights>,
    smoke_draw: Option<usize>,
    smoke_state: Option<openmt2001::chimney_smoke::Smoke>,
    effects_revision: u64,
    status_pending: Option<mpsc::Receiver<crate::live_host::Status>>,
    pending_input_admission: Option<(bool, bool)>,
    environment_pending: Option<mpsc::Receiver<crate::time_panel::ClockSample>>,
    environment_tick: u32,
    environment_time: Option<(u32, u32)>,
    last_status_query: Instant,
    last_snapshot: Instant,
    construction_active: bool,
    construction: Option<construction_scaffold::Layer>,
    snapshot_tick: u32,
    snapshot_needed: bool,
    build_submitted_tick: Option<u32>,
    hud_cache: HudOverlayCache,
    card_input: crate::card_panel::Input,
    card_selection: Option<(i32, i32)>,
    prompts: crate::prompt::SharedState,
    event_list: crate::event_list::View,
    stats_panel: crate::stats_panel::View,
    market_share_panel: crate::market_share_panel::View,
    stats_requested: bool,
    tutorial_camera_seen: usize,
    auction_notice: crate::auction_notice::State,
    prompt_reply: Option<mpsc::Receiver<Vec<crate::prompt::Request>>>,
    block_information: Option<crate::block_information::Report>,
    utility_report: crate::utility_report::View,
    property_pending: Option<PendingPropertyInspection>,
    rights_pending: Option<PendingRightsInspection>,
    comparison: Option<crate::comparison::View>,
    chat_panel: crate::chat_panel::Panel,
    trees: Option<crate::tree_scene::Layer>,
    people: Option<crate::people_scene::Layer>,
    people_pending: Option<mpsc::Receiver<Result<crate::people_scene::Layer, String>>>,
    people_tick: Option<u32>,
    /// Opt-in Smooth Animations clocks (visual only). Resident and transport
    /// replies land in different frames, so each layer follows the snapshots
    /// of its own clock; `pulse_clock` follows the logic tick.
    people_motion_clock: crate::smooth_motion::Smooth,
    transport_motion_clock: crate::smooth_motion::Smooth,
    pulse_clock: crate::smooth_motion::Smooth,
    marker_updates: draw::world_sessions::MarkerUpdates,
    vehicles: Option<crate::vehicle_scene::Layer>,
    vehicles_pending: Option<mpsc::Receiver<Result<crate::vehicle_scene::Layer, String>>>,
    transport: Option<crate::transport_scene::Layer>,
    transport_pending: Option<mpsc::Receiver<Result<crate::transport_scene::Layer, String>>>,
    transport_tick: Option<u32>,
    _fresh_session: Option<mpsc::Sender<FreshRequest>>,
    adjustment: Option<crate::business_adjustment::State>,
    retiring_adjustments: Vec<crate::business_adjustment::State>,
    operations: crate::business_view::View,
    locator: Option<crate::locator::Locator>,
    locator_blocked: bool,
    scene: Scene,
    /// Layout version matching the worker's last committed `LoadedScene::Full`.
    layout_version: u64,
    /// Last hour `Scene::relight_for_hour` was applied to `scene`.
    relight_hour: Option<u32>,
    /// Last published 64x64 night window texture revision on `scene`.
    window_texture_revision: Option<u64>,
    /// Scene draws holding the normal-city 4b3230 landlord medallions.
    landlord_medallion_draws: std::ops::Range<usize>,
    detail_visibility: DetailVisibility,
    prepared: PreparedScene,
    markers: PreparedScene,
    marker_state: Option<crate::selection::MarkerState>,
    hover_colour: crate::selection::hover_colour::State,
    navigator: PreparedScene,
    navigator_owners: Vec<Option<crate::navigator::Owner>>,
    navigator_bounds: [f32; 4],
    navigator_hover: crate::navigator::CaptionHover,
    navigator_pressed: bool,
    tutorial_go_to_block_pressed: bool,
    tooltip: Option<PreparedScene>,
    tooltip_state: Option<(u32, [i32; 2])>,
    world_tooltip: Option<PreparedScene>,
    world_tooltip_state: Option<(Vec<u8>, [i32; 2])>,
    pause_banner: crate::pause_banner::View,
    icon_tooltip_dwell: crate::tooltip::IconDwell,
    navigation: [PreparedScene; 3],
    navigation_bounds: [f32; 4],
    navigation_pressed: bool,
    double_click: crate::navigation::DoubleClick,
    strategic: bool,
    return_camera: Option<camera_producer::Controls>,
    reframe_pending: bool,
    information: Option<(PreparedScene, [f32; 4])>,
    details_visible: bool,
    details_transition: crate::ui::PanelTransition,
    details_pressed: bool,
    toolbar_input: crate::locator::toolbar_collapse::Input,
    city_click: city_click::Input,
    // Physical Right events delivered to inspection, sampled before routing.
    // Separate from camera/drag mouse_buttons, which modal handlers may swallow.
    toolbar_right_held: bool,
    toolbar_bounds: [[f32; 4]; 3],
    toolbar_regions: [Option<[f32; 4]>; 3],
    detail_icons: [PreparedScene; 6],
    detail_bounds: [f32; 4],
    camera: CameraSample,
    controls: openmt2001::camera::BlockCamera,
    building_angle: f32,
    building_camera: bool,
    inertia: openmt2001::camera::BlockCameraInertia,
    keys: [bool; 4],
    taps: [bool; 4],
    cursor: Option<[f64; 2]>,
    mouse_buttons: [bool; 2],
    drag: [i32; 2],
    pointer: Option<[i32; 2]>,
    /// Whole-window coordinates in the opt-in aspect layout, for world picking.
    world_pointer: Option<[i32; 2]>,
    hovered: Option<crate::selection::Hit>,
    selected: Option<crate::selection::Hit>,
    title_state: Option<(Option<crate::selection::Hit>, Option<crate::selection::Hit>)>,
    started: Instant,
    tick: usize,
}

fn update_city_pulse(
    assets: &Option<crate::city_pulse_scene::Assets>,
    renderer: &Renderer,
    submission: (
        Option<usize>,
        Option<&openmt2001::pulse_lights::PulseLights>,
        u8,
    ),
    camera: CameraSample,
    scene: &mut Scene,
    prepared: &mut PreparedScene,
) -> Result<(), String> {
    if let (Some(assets), (Some(index), Some(state), detail)) = (assets, submission) {
        let draw = &mut scene.draws[index];
        assets.fill(draw, state, detail, camera)?;
        renderer.update_surface(prepared, index, &draw.borrowed(), scene.camera, None)?;
    }
    Ok(())
}
fn update_city_smoke(
    renderer: &Renderer,
    submission: (Option<usize>, Option<&openmt2001::chimney_smoke::Smoke>, u8),
    trees: Option<&crate::tree_scene::Layer>,
    camera: CameraSample,
    scene: &mut Scene,
    prepared: &mut PreparedScene,
) -> Result<(), String> {
    if let (Some(index), Some(state), detail) = submission {
        let draw = scene.draws.get_mut(index).ok_or("smoke draw missing")?;
        // 004b60d0 reads the lit white that 004b6370 left in the foliage
        // palette, which is still zero before the first foliage pass.
        let lit_white = trees
            .and_then(crate::tree_scene::Layer::palette)
            .map_or(0, |palette| palette[8]);
        crate::chimney_smoke_scene::fill(draw, state, detail, lit_white, camera)?;
        // 004b60d0 draws before the city pass switches fog off at 004b3bd4.
        renderer.update_surface(prepared, index, &draw.borrowed(), scene.camera, scene.fog)?;
    }
    Ok(())
}

enum ResultPhase {
    Flyby,
    CutScene,
}
struct ResultView {
    state: crate::fresh_city::result::ResultPresentation,
    fireworks: Option<crate::result_presentation::fireworks::Fireworks>,
    fireworks_draw: Option<usize>,
    music: Option<crate::result_presentation::audio::Playback>,
    flyby: Playback,
    flyby_step: Option<openmt2001::flyby::route::Step>,
    started: Instant,
    phase: ResultPhase,
    controller: crate::result_controller::Controller,
    serviced_ticks: usize,
    bypass: result_cut_scene::BypassInputs,
    pending: Option<mpsc::Receiver<Result<crate::fresh_city::result::ResultPresentation, String>>>,
    credit_pending:
        Option<mpsc::Receiver<Result<crate::fresh_city::result::ResultPresentation, String>>>,
    cutscene_pending:
        Option<mpsc::Receiver<Result<crate::fresh_city::result::ResultPresentation, String>>>,
    completed: Option<mpsc::Receiver<Result<crate::live_host::Status, String>>>,
    actor_light: openmt2001::lighting::SceneLight,
    actors: PreparedScene,
    actor_draws: usize,
    title: Option<(Option<u64>, Option<usize>, u8, PreparedScene)>,
    logo: Option<(openmt2001::opening_sequence::Card, u8, PreparedScene)>,
    letterbox: Option<(u8, PreparedScene)>,
}
#[path = "intro/inspection.rs"]
mod inspection;

/// Mode 15 keeps the flyby camera's current triples when 4952f0 selects the
/// menu. Each 4e02d0 interface tick runs 483750, then moves those triples a
/// tenth of the remaining distance toward the new orbit endpoint. 4e0590
/// interpolates one more tenth by the presentation phase.
struct MenuCamera {
    eye_start: [f32; 3],
    target_start: [f32; 3],
    eye_endpoint: [f32; 3],
    target_endpoint: [f32; 3],
    angle: f32,
    target_height: f32,
    tick: usize,
}
impl MenuCamera {
    fn new(flyby: CameraSample) -> Self {
        use openmt2001::gameplay_values::camera as camera_values;
        Self {
            eye_start: flyby.eye,
            target_start: flyby.target,
            eye_endpoint: flyby.eye,
            target_endpoint: flyby.target,
            angle: camera_values::MENU_ORBIT_INITIAL_ANGLE,
            target_height: camera_values::MENU_ORBIT_TARGET_HEIGHT,
            tick: 0,
        }
    }
    fn step(&mut self) {
        use openmt2001::gameplay_values::camera as camera_values;
        let angle = f64::from(self.angle);
        let [center_x, center_z] = camera_values::MENU_ORBIT_CENTER_XZ;
        let radius = f64::from(camera_values::MENU_ORBIT_RADIUS);
        self.eye_endpoint = [
            (f64::from(center_x) + angle.cos() * radius) as f32,
            camera_values::MENU_ORBIT_EYE_HEIGHT,
            (f64::from(center_z) + angle.sin() * radius) as f32,
        ];
        self.target_endpoint = [center_x, self.target_height, center_z];
        self.angle = (angle + f64::from(camera_values::MENU_ORBIT_YAW_STEP)) as f32;
        let advance = |start: &mut [f32; 3], endpoint: [f32; 3]| {
            for (current, desired) in start.iter_mut().zip(endpoint) {
                *current = (f64::from(*current)
                    + (f64::from(desired) - f64::from(*current))
                        / camera_values::MENU_ORBIT_FOLLOW_DIVISOR)
                    as f32;
            }
        };
        advance(&mut self.eye_start, self.eye_endpoint);
        advance(&mut self.target_start, self.target_endpoint);
        self.tick += 1;
    }
    fn sample(&mut self, tick: usize, phase: f32) -> CameraSample {
        use openmt2001::gameplay_values::camera as camera_values;
        while self.tick < tick {
            self.step();
        }
        let interpolate = |start: [f32; 3], endpoint: [f32; 3]| {
            std::array::from_fn(|axis| {
                (f64::from(start[axis])
                    + (f64::from(endpoint[axis]) - f64::from(start[axis])) * f64::from(phase)
                        / camera_values::MENU_ORBIT_FOLLOW_DIVISOR) as f32
            })
        };
        CameraSample {
            eye: interpolate(self.eye_start, self.eye_endpoint),
            target: interpolate(self.target_start, self.target_endpoint),
            up: [0., 1., 0.],
            vertical_fov: camera_values::MENU_VERTICAL_FOV,
        }
    }
}

// Kept separate from the renderer so retirement can be exercised with the
// real city/audio owners on an in-memory output.
fn take_retired_inspection(inspection: &mut Option<Inspection>) -> Option<Inspection> {
    let mut view = inspection.take()?;
    retire_city_audio(&mut view.transport_audio_player);
    Some(view)
}

fn retire_city_audio(transport: &mut crate::transport_audio::Player) {
    // 49e940 -> 4ba1d0 -> 4ad5f0 -> 4a9b30 stops/releases every cached
    // and streamed effect. Dropping the city's output alone leaves the shared
    // allocator's retained loops occupied. Reset also clears transport handles;
    // music has its own owner and must survive this effect-only boundary.
    transport.apply(crate::transport_audio::Operation::Reset);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PresenterUpdate {
    pub frame_layout: Option<crate::render_settings::FrameLayout>,
    pub msaa: Option<u8>,
    pub present_filter: Option<crate::render_settings::PresentFilter>,
    pub reprepare_scenes: bool,
}

impl PresenterUpdate {
    pub(crate) fn merge(&mut self, other: Self) {
        if let Some(layout) = other.frame_layout {
            self.frame_layout = Some(layout);
        }
        if let Some(msaa) = other.msaa {
            self.msaa = Some(msaa);
        }
        if let Some(filter) = other.present_filter {
            self.present_filter = Some(filter);
        }
        self.reprepare_scenes |= other.reprepare_scenes;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.frame_layout.is_none()
            && self.msaa.is_none()
            && self.present_filter.is_none()
            && !self.reprepare_scenes
    }
}

pub struct Intro {
    software_cursor: Option<crate::cursor::Software>,
    camera_worker: Option<camera_producer::WorkerExit>,
    camera_worker_failure: Option<String>,
    end_failure: Option<PreparedScene>,
    /// For a notice about the player's files: whether the player has pressed
    /// since it appeared. A release alone (the end of the click that skipped
    /// the intro) must not dismiss it. `None` when no such notice is up.
    notice_armed: Option<bool>,
    focus: focus::Route,
    pub(crate) process_frontend: Option<process_frontend::Owner>,
    camera_physical: camera_live::PhysicalInput,
    pause_keys: pause_keys::Input,
    screenshot: screenshot::Input,
    camera_keys: camera_keys::Input,
    camera_parked: Option<camera_live::owner::Owner>,
    assets: Assets,
    renderer: Renderer,
    prepared: PreparedScene,
    mr_monopoly: PreparedScene,
    mr_monopoly_draws: usize,
    sidewalk_labels: PreparedScene,
    sidewalk_shading: crate::block_sidewalk_labels::FadeState,
    sidewalk_camera: CameraSample,
    strategic_scene: crate::strategic_scene::View,
    /// The presented frame; Alt+F5 reads it back (0x458af0).
    frame_target: FrameTarget,
    render_scale: crate::render_settings::RenderScale,
    frame_layout: crate::render_settings::FrameLayout,
    ui_filter: crate::render_settings::UiFilter,
    post_aa: crate::render_settings::PostAa,
    fog_enabled: bool,
    turbo_speed_enabled: bool,
    smooth_animations: bool,
    world_size: [f32; 2],
    content_notice: content_notice::Overlay,
    autosave_notice: autosave_notice::Overlay,
    save_failure_notice: autosave_notice::SaveFailureOverlay,
    connection_notice: autosave_notice::ConnectionOverlay,
    quicksave_notice: autosave_notice::QuickSaveOverlay,
    quicksave_banner: autosave_notice::QuickSaveBanner,
    engine_settings_ui: crate::engine_settings_ui::EngineSettingsUi,
    /// Visible way into Engine Settings on the menu and Options screens only.
    engine_button: crate::engine_settings_button::EngineSettingsButton,
    engine_store: crate::render_settings::storage::Store,
    texture_override_directory: Option<PathBuf>,
    audio_mixer: crate::audio_bus::AudioMixer,
    pending_window_mode: Option<crate::render_settings::WindowMode>,
    pending_window_size: Option<Option<(u32, u32)>>,
    pending_fps_cap: Option<crate::render_settings::FpsCap>,
    pending_audio_mixer: Option<crate::audio_bus::AudioMixer>,
    pending_presenter_update: Option<PresenterUpdate>,
    pending_controller_config: Option<crate::gamepad::Config>,
    controller_active: bool,
    controller_hints_mode: crate::render_settings::ControllerHintsMode,
    controller_hints_tracker: crate::controller_hints::HintTracker,
    controller_hints_overlay: crate::controller_hints::ControllerHintsOverlay,
    fps_overlay: crate::fps_overlay::FpsOverlay,
    screenshot_toast: crate::screenshot_toast::ScreenshotToast,
    screenshot_toast_overlay: crate::screenshot_toast::ScreenshotToastOverlay,
    spectator_overlay: crate::spectator_overlay::SpectatorOverlay,
    started: Instant,
    city_ui_clock: crate::menu::front_main::Clock,
    city_ui_updated: Instant,
    last_sample: Option<usize>,
    ended: bool,
    opening: openmt2001::opening_sequence::Controller,
    backdrop_audio: backdrop_audio::Backdrop,
    credit_rows: Vec<crate::fresh_city::result::CreditRow>,
    /// Prepared 3D intro logo/caption and credit overlays (see `opening::Overlays`).
    opening_overlays: opening::Overlays,
    pub(crate) restart_intro_music: bool,
    attract_menu: Option<crate::menu::Menu>,
    attract_input: attract::Input,
    menu_clock: crate::menu::front_main::Clock,
    menu_updated: Instant,
    menu_focused: bool,
    pub menu: Option<crate::menu::Menu>,
    menu_camera: Option<MenuCamera>,
    loading: Option<mpsc::Receiver<Result<LoadedInspection, crate::load::Failure>>>,
    loading_from_setup: bool,
    pending_connected: Option<connected_start::Pending>,
    loading_connected: bool,
    loading_skirmish: bool,
    pending_quicksave_load: Option<(PathBuf, Option<PathBuf>)>,
    loading_quicksave: bool,
    refreshing_fresh: bool,
    refresh_retry: refresh::Retry,
    /// Actor layers replaced this frame whose scene draws still await a rebuild.
    actor_reframes: draw::world_sessions::ActorReframes,
    inspection: Option<Inspection>,
    audio_levels: crate::settings_menu::Levels,
    graphics_levels: crate::settings_menu::GraphicsLevels,
    gameplay_levels: crate::settings_menu::GameplayLevels,
    settings_profile: Option<std::path::PathBuf>,
    saved_settings: crate::profile_settings::Snapshot,
    settings_save_error: Option<String>,
    dialog_keys: dialog_keys::Input,
    city_keys: city_keys::Input,
}
impl Drop for Intro {
    fn drop(&mut self) {
        // Window close/error teardown must cross the same source retirement
        // boundary before fields drop assets or the Session lease.
        self.retire_inspection();
    }
}
impl Intro {
    pub(crate) fn window_focus(&mut self, focused: bool) -> Result<(), String> {
        let now = Instant::now();
        if !self.menu_focused && self.attract_menu.is_some() {
            self.started += now.saturating_duration_since(self.menu_updated);
        }
        self.menu_focused = focused;
        self.menu_updated = now;
        self.camera_physical.set_focused(focused);
        self.dialog_keys.focus(focused);
        if !focused {
            self.city_keys.unfocus();
        }
        self.service_camera_turns();
        if let Some(process) = &self.process_frontend {
            process.borrow_mut().observe(focused)?;
        }
        self.focus.observe(focused)?;
        if let Some(process) = &self.process_frontend {
            process.borrow_mut().note_sent(self.focus.sent());
        }
        Ok(())
    }
    /// A modal that owns every key and click until it is answered: the Engine
    /// Settings panel or a notice about the player's own files.
    pub(crate) fn engine_modal_open(&self) -> bool {
        self.engine_settings_ui.visible() || self.end_failure.is_some()
    }
    /// While a modal is open its input never reaches the game underneath: a new
    /// press, click or motion is dropped. Releases and focus loss still pass, so
    /// nothing that was already held can stay held.
    pub(crate) fn modal_drops_sample(&self, sample: process_frontend::PhysicalSample) -> bool {
        use process_frontend::PhysicalSample;
        self.engine_modal_open()
            && matches!(
                sample,
                PhysicalSample::Key { down: true, .. }
                    | PhysicalSample::SyntheticKey { down: true, .. }
                    | PhysicalSample::Button { down: true, .. }
                    | PhysicalSample::Motion(_)
            )
    }
    /// Let go of everything already held, as a focus loss does but without the
    /// window losing focus: the camera, the Return and Backspace edges, the
    /// city keys, drags and every pressed control. A modal calls this as it
    /// opens, so the key that opened it (`Cmd+,`) is not left behind as a tap.
    pub(crate) fn release_held_input(&mut self) {
        use process_frontend::PhysicalSample;
        // Only a motion sample can fail; focus loss cleanup never does.
        let _ = self.camera_physical_sample(PhysicalSample::Unfocus);
        self.dialog_physical_sample(PhysicalSample::Unfocus);
        self.city_keys.unfocus();
        Self::unfocus_inspection(self.inspection.as_mut());
    }
    pub(crate) fn dialog_physical_sample(&mut self, sample: process_frontend::PhysicalSample) {
        self.attract_input.sample(sample);
        self.dialog_keys.physical(sample);
    }
    pub(crate) fn dialog_ui_event1(&mut self) -> Result<(), String> {
        self.navigator_pointer_pass()?;
        self.advance_panel_transitions();
        let active = !self.focus_pending() && self.loading.is_none();
        let Some(view) = self.inspection.as_mut().filter(|view| {
            active
                && view._fresh_session.is_some()
                && !view.save_visible()
                && !view.stats_requested
                && view.result.is_none()
                && view.result_pending.is_none()
                && view
                    .live_status
                    .as_ref()
                    .is_none_or(|s| s.stats.is_none() && s.result_request.is_none())
        }) else {
            // Consume the edge even when no dialog can take it.
            self.dialog_keys.event1(None);
            return Ok(());
        };
        if view.game_options.quit_prompt.request().is_some() {
            self.dialog_keys
                .event1(Some(&mut view.game_options.quit_prompt));
        } else if view.options_visible() {
            // 0x49e860 switches to UI mode 4, which stops the city's interface
            // group: a prompt left under Options gets no Return or Backspace.
            self.dialog_keys.event1(None);
        } else {
            view.dialog_key_event1(&mut self.dialog_keys)?;
        }
        Ok(())
    }
    /// Drain before modal/loading early returns and every dependent worker poll.
    /// No call in this service can request work from the suspended Session.
    fn service_camera_turns(&mut self) {
        if let Some(view) = &mut self.inspection {
            view.service_camera_turns(
                &self.assets.selection,
                self.menu.as_ref().map(|menu| menu.adjustment_assets()),
            );
            if let Err(error) = view.service_controller(
                &self.assets,
                self.menu.as_ref(),
                self.camera_physical.left_shift(),
            ) {
                view.save_dialog.fail(error);
            }
            if let Err(error) = view.service_navigator_input(&self.assets.selection) {
                view.save_dialog.fail(error);
            }
        }
    }
    /// Full default activation waits for the real audio prefix provider.
    /// Install only before starting a World; installation is not cold attach.
    pub(crate) fn install_focus_effects(
        &mut self,
        effects: Box<dyn focus::Effects>,
    ) -> Result<(), String> {
        if self.inspection.is_some() || self.loading.is_some() {
            return Err("Focus effects must be installed before World loading".into());
        }
        self.focus.install(effects)
    }
    pub(crate) fn service_focus(&mut self) -> Result<(), String> {
        self.service_camera_turns();
        let result: Result<(), String> = (|| {
            self.focus.poll()?;
            if let Some(process) = &self.process_frontend {
                process
                    .borrow_mut()
                    .complete_physical(self.focus.completed());
            }
            // A single prefix: release its typed suffix before the next prefix.
            self.focus.service_one()?;
            if let Some(reason3) = self.focus.take_player_pause_reason()
                && let Some(view) = &mut self.inspection
            {
                let suppressed = self
                    .assets
                    .process_runtime
                    .byte(crate::live_host::process_runtime::Byte::Suppressed8b0700)
                    .map_err(|error| error.to_string())?
                    != 0;
                view.apply_player_pause_reason(reason3, suppressed);
            }
            self.focus.poll()?;
            if let Some(process) = &self.process_frontend {
                process
                    .borrow_mut()
                    .complete_physical(self.focus.completed());
            }
            Ok(())
        })();
        if let Err(error) = &result
            && let Some(process) = &self.process_frontend
        {
            process.borrow_mut().fail(error.clone());
        }
        result
    }
    pub fn request_process_exit(
        &self,
        writer: crate::live_host::process_runtime::QuitWriter,
    ) -> Result<(), String> {
        self.assets
            .process_runtime
            .request_quit(writer)
            .map_err(|e| e.to_string())
    }
    pub fn process_exit_ready(&self) -> Result<bool, String> {
        self.assets
            .process_runtime
            .exit_ready()
            .map_err(|e| e.to_string())
    }

    pub(crate) fn birth_process_frontend(
        &mut self,
        window: winit::window::WindowId,
    ) -> Result<(), String> {
        self.sync_profile_settings()?;
        let receipt = self.assets.activity.take_frontend_startup()?;
        let process = process_frontend::ProcessFrontend::new(
            receipt,
            self.assets.process_runtime.clone(),
            window,
            self.audio_levels,
        )?;
        process.borrow().audio.set_engine_mixer(self.audio_mixer);
        self.install_focus_effects(Box::new(process_frontend::Provider(process.clone())))?;
        self.process_frontend = Some(process);
        Ok(())
    }
    pub(crate) fn physical_sample(
        &mut self,
        window: winit::window::WindowId,
        sample: process_frontend::PhysicalSample,
    ) -> Result<(), String> {
        if let Some(process) = &self.process_frontend {
            process.borrow_mut().sample(
                window,
                sample,
                self.focus.sent(),
                self.focus.completed(),
            )?;
        }
        Ok(())
    }
    fn process_start_ready(&self) -> bool {
        camera_producer::startup_ready(&self.camera_worker, &self.camera_worker_failure)
            && !self.focus_pending()
            && self
                .process_frontend
                .as_ref()
                .is_none_or(|p| p.borrow().phase == process_frontend::Phase::Menu)
    }
    fn start_custody(
        &mut self,
        fresh: bool,
    ) -> Result<Option<crate::process_dispatch::DispatchCustody>, String> {
        self.process_frontend
            .as_ref()
            .map(|p| p.borrow_mut().take_custody(fresh))
            .transpose()
    }
    pub(crate) fn focus_pending(&self) -> bool {
        self.focus.sent() != self.focus.completed()
    }

    fn settings_snapshot(&self) -> crate::profile_settings::Snapshot {
        crate::profile_settings::Snapshot {
            audio: self.audio_levels,
            graphics: self
                .inspection
                .as_ref()
                .map_or(self.graphics_levels, |view| view.settings_menu.graphics),
            gameplay: self
                .inspection
                .as_ref()
                .map_or(self.gameplay_levels, |view| view.settings_menu.gameplay),
        }
    }

    fn persist_settings(&mut self) {
        let snapshot = self.settings_snapshot();
        menu_preferences::Cells {
            profile: &mut self.settings_profile,
            saved: &mut self.saved_settings,
            error: &mut self.settings_save_error,
            audio: &mut self.audio_levels,
            graphics: &mut self.graphics_levels,
            gameplay: &mut self.gameplay_levels,
        }
        .persist(snapshot);
    }
    fn sync_profile_settings(&mut self) -> Result<(), String> {
        menu_preferences::Cells {
            profile: &mut self.settings_profile,
            saved: &mut self.saved_settings,
            error: &mut self.settings_save_error,
            audio: &mut self.audio_levels,
            graphics: &mut self.graphics_levels,
            gameplay: &mut self.gameplay_levels,
        }
        // The presentation retains the selected profile while its menu is hidden.
        .sync_profile(
            self.menu.as_mut().or(self.attract_menu.as_mut()),
            self.process_frontend.as_ref(),
        )?;
        self.sync_board_names()
    }
    /// App invokes this once after EVERY synchronous window-event dispatch,
    /// including inner early returns, before any following OS focus prefix.
    pub(crate) fn commit_menu_settings(&mut self) -> Result<(), String> {
        if self.inspection.is_none()
            && let Some(menu) = &mut self.menu
        {
            menu_preferences::Cells {
                profile: &mut self.settings_profile,
                saved: &mut self.saved_settings,
                error: &mut self.settings_save_error,
                audio: &mut self.audio_levels,
                graphics: &mut self.graphics_levels,
                gameplay: &mut self.gameplay_levels,
            }
            .commit_menu(menu, self.process_frontend.as_ref())?;
        } else {
            self.sync_profile_settings()?;
            self.persist_settings();
        }
        self.sync_board_names()?;
        Ok(())
    }

    fn retire_inspection(&mut self) {
        if let Some(inbox) = self
            .inspection
            .as_mut()
            .and_then(|view| view.camera_script_inbox.take())
        {
            inbox.retire();
        }
        openmt2001::stall::end_session();
        self.focus.detach();
        if let Some(view) = &mut self.inspection
            && let Err(error) = view.close_citizen()
        {
            eprintln!("Citizen inspection exit failed: {error}");
        }
        if let Some(process) = &self.process_frontend {
            process.borrow_mut().draining();
        }
        if let Some(producer) = self
            .inspection
            .as_mut()
            .and_then(|view| view.camera_producer.take())
        {
            let (owner, result) = producer.retire();
            assert!(
                self.camera_parked.is_none(),
                "camera Owner has one process custodian"
            );
            self.camera_parked = Some(owner);
            if let Err(error) = result {
                eprintln!("Camera source retirement failed: {error}");
            }
        }
        if let Some(view) = &mut self.inspection {
            camera_producer::cancel_pending(&mut view.camera_turns);
        }
        if let Err(error) = refresh::retire(
            &mut self.refresh_retry,
            &mut self.refreshing_fresh,
            &mut self.loading,
            self.inspection
                .as_mut()
                .map(|view| &mut view.camera_endpoint),
            &mut self.camera_parked,
        ) {
            eprintln!("Property source retirement failed (latched in parked Owner): {error}");
        }
        if let Some(view) = take_retired_inspection(&mut self.inspection) {
            self.graphics_levels = view.settings_menu.graphics;
            self.gameplay_levels = view.settings_menu.gameplay;
            if let Some(menu) = &mut self.menu {
                menu.settings_audio = self.audio_levels;
                menu.settings.graphics = self.graphics_levels;
                menu.settings.gameplay = self.gameplay_levels;
            }
        }
    }
    fn apply_audio_levels(
        process: &Option<process_frontend::Owner>,
        levels: crate::settings_menu::Levels,
    ) {
        if let Some(process) = process {
            process.borrow_mut().commit_levels(levels);
        }
    }
    fn draw_tutorial_visual(
        assets: &Assets,
        menu: &Option<crate::menu::Menu>,
        renderer: &Renderer,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        view: &Inspection,
    ) -> Result<(), String> {
        let Some(target) = view
            .live_status
            .as_ref()
            .and_then(|status| status.tutorial_arrows.last())
        else {
            return Ok(());
        };
        let origin = menu
            .as_ref()
            .ok_or("tutorial prompt assets missing")?
            .prompt_assets()
            .arrow_origin();
        let offset = view.live_status.as_ref().map_or([0.; 2], |status| {
            status.tutorial_interaction.prompt_offset()
        });
        if let Some(overlay) = assets.tutorial_visual.prepare(
            renderer,
            origin,
            [target[0] as f32, target[1] as f32],
            offset,
        )? {
            renderer.draw_overlay(color_view, depth_view, &overlay);
        }
        Ok(())
    }
    #[cfg(all(test, target_os = "linux"))]
    pub fn new(
        presenter: &Presenter,
        assets: Assets,
        texture_override_directory: Option<std::path::PathBuf>,
        settings: &crate::render_settings::RenderSettings,
    ) -> Result<Self, String> {
        let store =
            crate::render_settings::storage::Store::Profile(assets.inputs.profile_root.clone());
        Self::new_with_engine_store(
            presenter,
            assets,
            texture_override_directory,
            settings,
            &store,
        )
    }
    pub fn new_with_engine_store(
        presenter: &Presenter,
        mut assets: Assets,
        texture_override_directory: Option<std::path::PathBuf>,
        settings: &crate::render_settings::RenderSettings,
        engine_store: &crate::render_settings::storage::Store,
    ) -> Result<Self, String> {
        let window = presenter.window.inner_size();
        assets.scene.world_size = crate::frame_target::world_logical_size(
            [window.width, window.height],
            settings.frame_layout,
        );
        let sidewalk_camera = assets.flyby.sample(0.)?;
        if settings.draw_distance_scale != 1. {
            assets
                .scene
                .set_draw_distance_scale(settings.draw_distance_scale)?;
            assets.scene.reframe(sidewalk_camera)?;
        }
        if !settings.fog {
            assets.scene.set_fog_enabled(false)?;
        }
        let mut renderer = Renderer::from_device_with_scaled_stars(
            presenter.device.clone(),
            presenter.queue.clone(),
            "native surface device".into(),
            (settings.render_scale != crate::render_settings::RenderScale::Fixed)
                .then_some(crate::frame_target::LOGICAL_SIZE),
            presenter.sample_count(),
        );
        // Original passes settings.texture_overrides == false, so the override
        // directory is never listed unless enabled.
        renderer.set_texture_overrides(
            settings
                .texture_overrides
                .then(|| texture_override_directory.clone())
                .flatten()
                .map(openmt2001::texture_override::OverrideIndex::new),
        );
        renderer.set_surface_anisotropy(settings.anisotropy);
        // One command encoder and queue submission for all of a frame's UI
        // overlay passes. OPENMT2001_BATCH_OVERLAYS=0 restores one per pass.
        renderer
            .set_batching(std::env::var_os("OPENMT2001_BATCH_OVERLAYS").is_none_or(|v| v != "0"));
        if let Some(profile) = &presenter.frame_profile {
            renderer.submission_profile = Some(profile.renderer_hook());
        }
        renderer.set_aspect_ui(settings.frame_layout.preserves_ui_aspect_over_world());
        renderer.set_ui_mmpx(settings.ui_filter == crate::render_settings::UiFilter::Mmpx2x);
        let software_cursor = assets
            .cursors
            .as_ref()
            .map(|images| crate::cursor::Software::new(images, &renderer))
            .transpose()?;
        let draws: Vec<_> = assets.scene.draws.iter().map(|d| d.borrowed()).collect();
        let mut prepared = renderer.prepare_city(&draws, assets.scene.camera, assets.scene.fog)?;
        renderer.sync_light_table(
            &mut prepared,
            assets.scene.light_table(),
            assets.scene.light_table_generation(),
        )?;
        // Original normal city render 4b3870 calls 4b3130; the executable's
        // initial 5455e8/5455ec pair is 10/10, selecting the Park Mr.
        // Monopoly mesh at the menu orbit's focus. Keep its texture pages
        // resident and submit it after the city with the shared depth.
        let actor = crate::auction_scene::result_layout((10, 10))?;
        let actor_draws = assets.result_actors.draws(&actor)?;
        let mr_monopoly = renderer.prepare(
            &actor_draws
                .iter()
                .map(|draw| draw.borrowed())
                .collect::<Vec<_>>(),
            assets.scene.camera,
            assets.scene.fog,
        )?;
        let (sidewalk_labels, _) = assets.sidewalk_labels.prepare(&renderer, &assets.scene)?;
        let window = presenter.window.inner_size();
        let mut frame_target = FrameTarget::for_scale(
            presenter,
            &renderer,
            settings.render_scale,
            settings.frame_layout,
            [window.width, window.height],
        );
        frame_target.set_post_aa(&renderer, settings.post_aa);
        // Seed the panel from saved preferences, not the effective settings, so that
        // --preset/--render overrides are never written back to the file.
        let engine_settings_ui =
            crate::engine_settings_ui::EngineSettingsUi::new(engine_store.load(), settings.clone());
        let fps_overlay = crate::fps_overlay::FpsOverlay::new(settings.show_fps_overlay);
        let mut camera_physical = camera_live::PhysicalInput::default();
        camera_physical.set_modern_camera(settings.modern_camera);
        camera_physical.set_camera_speed(settings.camera_speed);
        camera_physical.set_edge_scroll(settings.edge_scroll);
        let audio_mixer = crate::audio_bus::AudioMixer::from_settings(settings);
        Ok(Self {
            software_cursor,
            camera_worker: None,
            camera_worker_failure: None,
            end_failure: None,
            notice_armed: None,
            focus: focus::Route::default(),
            process_frontend: None,
            assets,
            renderer,
            prepared,
            mr_monopoly,
            mr_monopoly_draws: actor_draws.len(),
            sidewalk_labels,
            sidewalk_shading: crate::block_sidewalk_labels::FadeState::default(),
            sidewalk_camera,
            strategic_scene: crate::strategic_scene::View::default(),
            frame_target,
            render_scale: settings.render_scale,
            frame_layout: settings.frame_layout,
            ui_filter: settings.ui_filter,
            post_aa: settings.post_aa,
            fog_enabled: settings.fog,
            turbo_speed_enabled: settings.turbo_speed,
            smooth_animations: settings.smooth_animations,
            world_size: crate::frame_target::world_logical_size(
                [window.width, window.height],
                settings.frame_layout,
            ),
            content_notice: Default::default(),
            autosave_notice: Default::default(),
            save_failure_notice: Default::default(),
            connection_notice: Default::default(),
            quicksave_notice: Default::default(),
            quicksave_banner: Default::default(),
            engine_settings_ui,
            engine_button: Default::default(),
            engine_store: engine_store.clone(),
            texture_override_directory,
            audio_mixer,
            pending_window_mode: None,
            pending_window_size: None,
            pending_fps_cap: None,
            pending_audio_mixer: None,
            pending_presenter_update: None,
            pending_controller_config: None,
            controller_active: false,
            controller_hints_mode: settings.controller_hints,
            controller_hints_tracker: crate::controller_hints::HintTracker::new(
                settings.controller_hints_seen,
            ),
            controller_hints_overlay: Default::default(),
            fps_overlay,
            screenshot_toast: Default::default(),
            screenshot_toast_overlay: Default::default(),
            spectator_overlay: crate::spectator_overlay::SpectatorOverlay::new(),
            started: Instant::now(),
            city_ui_clock: Default::default(),
            city_ui_updated: Instant::now(),
            last_sample: None,
            ended: false,
            opening: Default::default(),
            backdrop_audio: Default::default(),
            credit_rows: Vec::new(),
            opening_overlays: Default::default(),
            restart_intro_music: false,
            attract_menu: None,
            attract_input: Default::default(),
            menu_clock: Default::default(),
            menu_updated: Instant::now(),
            menu_focused: true,
            menu: None,
            menu_camera: None,
            loading: None,
            loading_from_setup: false,
            pending_connected: None,
            loading_connected: false,
            loading_skirmish: false,
            pending_quicksave_load: None,
            loading_quicksave: false,
            refreshing_fresh: false,
            refresh_retry: refresh::Retry::default(),
            actor_reframes: Default::default(),
            inspection: None,
            camera_physical,
            pause_keys: pause_keys::Input::default(),
            screenshot: screenshot::Input::default(),
            camera_keys: camera_keys::Input::default(),
            camera_parked: Some(camera_producer::new_process_owner()?),
            audio_levels: crate::settings_menu::Levels::default(),
            graphics_levels: crate::settings_menu::GraphicsLevels::default(),
            gameplay_levels: crate::settings_menu::GameplayLevels::default(),
            settings_profile: None,
            saved_settings: crate::profile_settings::Snapshot::default(),
            settings_save_error: None,
            dialog_keys: dialog_keys::Input::default(),
            city_keys: city_keys::Input::default(),
        })
    }
    pub fn resize(&mut self, presenter: &Presenter, window: [u32; 2]) {
        // A minimised window reports 0x0, which Presenter::resize also ignores.
        // Keep the current target, projection and star size until it is restored.
        if window.contains(&0) {
            return;
        }
        self.frame_target.resize(
            presenter,
            &self.renderer,
            self.render_scale,
            self.frame_layout,
            window,
        );
        self.world_size = crate::frame_target::world_logical_size(window, self.frame_layout);
    }

    pub fn open_menu(&mut self) {
        if let Some(mut menu) = self.attract_menu.take() {
            menu.return_from_attract();
            self.menu = Some(menu);
            self.menu_camera = Some(MenuCamera::new(self.assets.flyby.current()));
            self.started = Instant::now();
            self.menu_updated = self.started;
            self.menu_clock = Default::default();
            self.last_sample = None;
            return;
        }
        if let Some(assets) = self.assets.menu.take() {
            self.menu_camera = Some(MenuCamera::new(self.assets.flyby.current()));
            self.menu = Some(crate::menu::Menu::new(assets));
            self.started = Instant::now();
            self.menu_updated = self.started;
            self.last_sample = None;
        }
    }
    pub(crate) fn launch_multiplayer(&mut self, options: crate::multiplayer_launch::Options) {
        // Port/name alone configure later manual entry without skipping the intro.
        if options.mode.is_some() {
            self.open_menu();
        }
        if let Some(menu) = &mut self.menu {
            menu.launch_multiplayer(options);
        } else if let Some(assets) = &mut self.assets.menu {
            assets.configure_multiplayer(options);
        }
    }
    pub fn skip_opening(&mut self, key: winit::keyboard::NamedKey) {
        if self.attract_menu.is_some() {
            // Attract uses admitted physical held samples and the controller's
            // closing animation, rather than the startup convenience shortcut.
            return;
        }
        if opening::skip_key(key) {
            self.open_menu();
        }
    }
    pub(crate) fn take_pending_window_mode(
        &mut self,
    ) -> Option<crate::render_settings::WindowMode> {
        self.pending_window_mode.take()
    }
    pub(crate) fn take_pending_window_size(&mut self) -> Option<Option<(u32, u32)>> {
        self.pending_window_size.take()
    }
    pub(crate) fn take_pending_fps_cap(&mut self) -> Option<crate::render_settings::FpsCap> {
        self.pending_fps_cap.take()
    }
    pub(crate) fn take_pending_audio_mixer(&mut self) -> Option<crate::audio_bus::AudioMixer> {
        self.pending_audio_mixer.take()
    }
    pub(crate) fn take_pending_presenter_update(&mut self) -> Option<PresenterUpdate> {
        self.pending_presenter_update.take()
    }

    pub(crate) fn take_pending_controller_config(&mut self) -> Option<crate::gamepad::Config> {
        self.pending_controller_config.take()
    }

    pub(crate) fn set_controller_status(&mut self, device: Option<&str>, active: bool) {
        self.controller_active = active;
        self.engine_settings_ui
            .set_controller_status(device, active);
        if active {
            // Virtual cursor positioning must never trigger mouse edge-scrolling.
            self.camera_physical.set_edge_pointer(None, [0, 0]);
        } else {
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
        }
    }

    /// True when the virtual cursor is over any interactive button, slider,
    /// menu item, block, or building so controller magnetism slows movement.
    pub(crate) fn controller_hovering_interactive(&self) -> bool {
        self.inspection_cursor_kind().is_some_and(|kind| kind != 0)
    }

    /// True when the Right Stick should scroll lists instead of panning the 3D city camera.
    pub(crate) fn controller_allow_right_stick_scroll(&self) -> bool {
        if self.engine_settings_ui.visible() || !self.inspecting() {
            return true;
        }
        self.inspection.as_ref().is_some_and(|view| {
            view.save_visible()
                || view.options_visible()
                || view.settings_visible()
                || view.auction_visible()
                || view.planning.as_ref().is_some_and(|p| !p.is_grid_step())
                || view.adjustment.is_some()
                || view.prompts.blocks_controls()
        })
    }

    pub(crate) fn controller_hint_context(&self) -> crate::controller_hints::HintContext {
        use crate::controller_hints::HintContext;
        if let Some(view) = &self.inspection {
            let paused = view.pause_blocks_options();
            // Highest priority: Options quit prompt, then Options / Settings / Save modals
            // (which can sit on top of city prompts, auctions, planning, or adjustment).
            if view.game_options.quit_prompt.request().is_some() {
                return HintContext::Dialog { paused };
            }
            if view.options_visible() || view.settings_visible() || view.save_visible() {
                return HintContext::MainMenu;
            }
            if view.prompts.visible() {
                return HintContext::Dialog { paused };
            }
            if view.auction_visible() {
                return HintContext::Auction;
            }
            if let Some(planning) = &view.planning {
                return HintContext::BuildPlanner {
                    grid_step: planning.is_grid_step(),
                    can_confirm: planning.can_confirm(),
                    paused,
                };
            }
            if view.adjustment.is_some() {
                return HintContext::BusinessAdjustment { paused };
            }
            if view.strategic {
                return HintContext::StrategicMap { paused };
            }
            return HintContext::CityView { paused };
        }
        if self.menu.is_some() {
            HintContext::MainMenu
        } else {
            HintContext::SplashOrIntro
        }
    }

    /// Finish applying live display settings after `App` has updated `Presenter`
    /// (frame layout, MSAA sample count, present filter) and re-prepare active
    /// GPU scenes so changes take visual effect on the very next frame.
    pub(crate) fn finish_live_graphics_update(
        &mut self,
        presenter: &impl crate::frame_target::FramePresenter,
        window: [u32; 2],
        frame_layout: Option<crate::render_settings::FrameLayout>,
        effective_msaa: Option<u32>,
        present_filter_changed: bool,
        reprepare_scenes: bool,
    ) -> Result<(), String> {
        let mut rebuild_target = present_filter_changed;
        let mut needs_reprepare = reprepare_scenes;
        if let Some(sample_count) = effective_msaa
            && self.renderer.sample_count() != sample_count
        {
            self.renderer.set_sample_count(sample_count);
            rebuild_target = true;
            needs_reprepare = true;
        }
        if let Some(layout) = frame_layout {
            self.frame_layout = layout;
            self.renderer
                .set_aspect_ui(layout.preserves_ui_aspect_over_world());
            if !window.contains(&0) {
                self.world_size = crate::frame_target::world_logical_size(window, layout);
                self.assets.scene.world_size = self.world_size;
                self.renderer.set_star_logical_size(self.world_size);
                if let Some(view) = &mut self.inspection {
                    view.scene.world_size = self.world_size;
                    view.reframe_pending = true;
                }
            }
            rebuild_target = true;
            needs_reprepare = true;
        }
        if rebuild_target && !window.contains(&0) {
            self.frame_target = FrameTarget::for_scale(
                presenter,
                &self.renderer,
                self.render_scale,
                self.frame_layout,
                window,
            );
            self.frame_target.set_post_aa(&self.renderer, self.post_aa);
        }
        if needs_reprepare {
            self.reprepare_active_scenes()?;
        }
        Ok(())
    }

    fn reprepare_active_scenes(&mut self) -> Result<(), String> {
        let draws: Vec<_> = self
            .assets
            .scene
            .draws
            .iter()
            .map(|d| d.borrowed())
            .collect();
        let mut prepared =
            self.renderer
                .prepare_city(&draws, self.assets.scene.camera, self.assets.scene.fog)?;
        self.renderer.sync_light_table(
            &mut prepared,
            self.assets.scene.light_table(),
            self.assets.scene.light_table_generation(),
        )?;
        self.prepared = prepared;
        let actor = crate::auction_scene::result_layout((10, 10))?;
        let actor_draws = self.assets.result_actors.draws(&actor)?;
        self.mr_monopoly = self.renderer.prepare(
            &actor_draws
                .iter()
                .map(|draw| draw.borrowed())
                .collect::<Vec<_>>(),
            self.assets.scene.camera,
            self.assets.scene.fog,
        )?;
        let (sidewalk_labels, _) = self
            .assets
            .sidewalk_labels
            .prepare(&self.renderer, &self.assets.scene)?;
        self.sidewalk_labels = sidewalk_labels;
        self.software_cursor = self
            .assets
            .cursors
            .as_ref()
            .map(|images| crate::cursor::Software::new(images, &self.renderer))
            .transpose()?;
        self.strategic_scene = crate::strategic_scene::View::default();
        if let Some(menu) = &mut self.menu {
            menu.invalidate();
        }
        if let Some(menu) = &mut self.attract_menu {
            menu.invalidate();
        }
        if let Some(view) = &mut self.inspection {
            let city_draws: Vec<_> = view.scene.draws.iter().map(|d| d.borrowed()).collect();
            let mut city_prepared =
                self.renderer
                    .prepare_city(&city_draws, view.scene.camera, view.scene.fog)?;
            self.renderer.sync_light_table(
                &mut city_prepared,
                view.scene.light_table(),
                view.scene.light_table_generation(),
            )?;
            view.prepared = city_prepared;
            view.reframe_pending = true;
            view.hud_cache = Default::default();
            if let Some(planning) = &mut view.planning {
                planning.dirty = true;
                planning.reset_preview();
            }
        }
        Ok(())
    }
    /// Whether the main menu or an Options screen (from the menu or in a game)
    /// is showing with nothing modal over it, so the Engine Settings button is
    /// drawn and clickable. Live city frames, results and every other screen
    /// are not on this list, which keeps them as the original draws them.
    pub(crate) fn engine_button_available(&self) -> bool {
        if self.engine_settings_ui.visible()
            || self.loading.is_some()
            || self.end_failure.is_some()
            || self.attract_menu.is_some()
        {
            return false;
        }
        match (&self.inspection, &self.menu) {
            (Some(view), _) => {
                view.result.is_none()
                    && !view.save_visible()
                    && !view.secondary_confirmation_open()
                    && (view.options_visible() || view.settings_visible())
            }
            (None, Some(menu)) => menu.offers_engine_settings(),
            (None, None) => false,
        }
    }
    fn draw_engine_page(&mut self) -> Result<(), String> {
        let available = self.engine_button_available();
        self.engine_button.draw(
            available,
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target.color_view,
            &self.frame_target.depth_view,
        )?;
        self.engine_settings_ui.draw(
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target.color_view,
            &self.frame_target.depth_view,
        )
    }
    pub(crate) fn capabilities(&self) -> openmt2001::executable::notice::Report {
        self.assets.inputs.capabilities.clone()
    }
    pub(crate) fn frame_layout(&self) -> crate::render_settings::FrameLayout {
        self.frame_layout
    }
    pub(crate) fn ui_filter(&self) -> crate::render_settings::UiFilter {
        self.ui_filter
    }
    pub(crate) fn queue_screenshot(&mut self) {
        self.screenshot.request();
    }
    pub(crate) fn any_text_focused(&self) -> bool {
        self.text_focused()
            || self
                .menu
                .as_ref()
                .is_some_and(crate::menu::Menu::is_editing)
    }
    pub(crate) fn is_spectating(&self) -> bool {
        self.inspection
            .as_ref()
            .and_then(|view| view.live_status.as_ref())
            .is_some_and(|status| status.is_spectating)
    }
    fn present_frame(&mut self, presenter: &Presenter) -> Result<(), String> {
        // 0x458af0 captures the fully painted frame, interface included, strictly
        // BEFORE engine HUD toasts are drawn so the toast is never in the capture.
        if self.screenshot.take_pending() {
            self.renderer.flush_batch();
            let _ = crate::screenshot_toast::capture_then_toast(
                &mut self.screenshot_toast,
                Instant::now,
                || screenshot::capture(presenter, &self.frame_target.binding),
            );
        }
        self.content_notice.draw(
            &self.assets.inputs.capabilities,
            self.started.elapsed().as_secs(),
            self.inspection
                .as_ref()
                .and_then(|view| view.live_status.as_ref())
                .and_then(|status| status.autosave.as_ref()),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.autosave_notice.draw(
            self.inspection
                .as_ref()
                .filter(|view| !view.options_visible() && view.result.is_none())
                .and_then(|view| view.live_status.as_ref())
                .and_then(|status| status.autosave.as_ref()),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.connection_notice.draw(
            self.inspection
                .as_ref()
                .filter(|view| !view.options_visible() && view.result.is_none())
                .and_then(|view| view.live_status.as_ref())
                .and_then(|status| status.connection_lost.clone()),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.save_failure_notice.draw(
            self.inspection
                .as_ref()
                .filter(|view| view.save_dialog.visible)
                .and_then(|view| view.save_dialog.failure.as_deref()),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.quicksave_notice.draw(
            &self.quicksave_banner,
            Instant::now(),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.fps_overlay.draw(
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.screenshot_toast_overlay.draw(
            &self.screenshot_toast,
            Instant::now(),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        self.spectator_overlay.draw(
            self.is_spectating(),
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        let hint_context = self.controller_hint_context();
        let can_show_hints = !self.engine_settings_ui.visible() && self.end_failure.is_none();
        let hints_visible = if can_show_hints {
            let (tracker_visible, newly_seen_mask) = self.controller_hints_tracker.update(
                self.controller_hints_mode,
                self.controller_active,
                hint_context,
                Instant::now(),
            );
            if let Some(mask) = newly_seen_mask {
                self.engine_settings_ui
                    .persist_controller_hints_seen(mask, &self.engine_store);
            }
            tracker_visible
        } else {
            false
        };
        self.controller_hints_overlay.draw(
            hints_visible,
            hint_context,
            &self.assets.settings_menu,
            &self.renderer,
            &self.frame_target,
        )?;
        let size = presenter.window.inner_size();
        let pointer = presenter.cursor_pointer.get().and_then(|point| {
            crate::cursor::pointer(point, [size.width, size.height], self.frame_layout)
        });
        if let crate::cursor::Presentation::Software(kind) = crate::cursor::presentation(
            self.hardware_cursor(),
            presenter.window.has_focus(),
            pointer,
            self.inspection_cursor_kind(),
        ) && let (Some(cursor), Some(pointer)) = (&self.software_cursor, pointer)
        {
            if self.frame_layout == crate::render_settings::FrameLayout::Widescreen {
                cursor.draw_widescreen(
                    &mut self.renderer,
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    kind,
                    pointer,
                    self.frame_target.physical_size(),
                )?;
            } else {
                cursor.draw(
                    &self.renderer,
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    kind,
                    pointer,
                )?;
            }
        }

        // Recorded overlay passes must reach the queue before the presenter's own submit.
        self.renderer.flush_batch();
        presenter
            .present_binding(&self.frame_target.binding)
            .map_err(|e| e.to_string())
    }
    pub fn inspection_cursor_presented(&mut self) {
        if let Some(state) = self
            .inspection
            .as_mut()
            .and_then(|view| view.camera_ui.as_mut())
        {
            state.cursor_presented();
        }
    }
    /// The active profile's Hardware Cursor option. Off (the default) means the
    /// original's software cursor, drawn in 640x480 UI space.
    pub fn hardware_cursor(&self) -> bool {
        if self.controller_active {
            return false;
        }
        match (&self.inspection, &self.menu) {
            (Some(view), _) => view.settings_menu.gameplay.hardware_cursor,
            (None, Some(menu)) => menu.settings.gameplay.hardware_cursor,
            (None, None) => self.gameplay_levels.hardware_cursor,
        }
    }
    pub fn inspection_cursor_kind(&self) -> Option<usize> {
        if self.engine_settings_ui.visible() {
            return Some(crate::cursor::control_kind(
                self.engine_settings_ui.hovering_interactive(),
            ));
        }
        if self.engine_button.hovered(self.engine_button_available()) {
            return Some(crate::cursor::control_kind(true));
        }
        if self.inspection.is_none() {
            // Keep the existing city indices; appended index3 is original cursor1.
            let hover = self.loading.is_none()
                && self
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.enabled_cursor_hover());
            return Some(crate::cursor::control_kind(hover));
        }
        self.inspection.as_ref().map(|view| {
            if view.cursor_paused() {
                return 0;
            }
            if let Some(state) = &view.camera_ui {
                return state.cursor_index();
            }
            if let Some(hover) = view.modal_control_cursor(&self.assets.game_options) {
                return crate::cursor::control_kind(hover);
            }
            if view
                .auction
                .scene
                .as_ref()
                .is_some_and(|(_, active)| *active)
                && view
                    .live_status
                    .as_ref()
                    .and_then(|s| s.auction.as_ref())
                    .is_some_and(|a| a.visible)
                && view.auction_panel.map_hover().reset_cursor
            {
                return 0;
            }
            if view.secondary_enabled()
                && let Some(page) = view.settings_menu.page
            {
                let blocked = view.toolbar_right_held
                    || view.save_visible()
                    || view.stats_requested
                    || view
                        .live_status
                        .as_ref()
                        .is_some_and(|status| status.stats.is_some());
                let pointer = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
                return if !blocked
                    && self
                        .assets
                        .settings_menu
                        .action_cursor_hover(page, pointer, false)
                {
                    3
                } else {
                    0
                };
            }
            if view.hud_control_cursor_hover(&self.assets.time_panel, self.menu.as_ref())
                || self.menu.as_ref().is_some_and(|menu| {
                    view.control_cursor_hover(menu, &self.assets.selection.blocks)
                })
            {
                return 3;
            }
            // Original mode12/13 use cursor2 for right-only and cursor3 for both buttons.
            if view.mouse_buttons[1] {
                // The pick-status pass (4c2f80) does not run while right is held.
                return if view.strategic {
                    0
                } else if view.mouse_buttons[0] {
                    2
                } else {
                    1
                };
            }
            // Otherwise the pass shows what the cached world pick holds; a
            // pointer over a panel leaves that pick empty.
            if view.navigator_input.is_some() {
                let paused = view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.running && status.script_paused);
                // The controller's cursor belongs to the city under the pointer.
                // Over a panel background (or an open planner's view) the
                // original shows the plain arrow, never the last pick's image.
                let over_city = view
                    .world_caption_pointer(&self.assets.time_panel, self.menu.as_ref())
                    .is_some();
                return view.controller_cursor(over_city, paused);
            }
            let pick = if view
                .pick_policy()
                .hover_mode()
                .person_pool(view.strategic, self.camera_physical.left_shift())
            {
                view.world_caption_pointer(&self.assets.time_panel, self.menu.as_ref())
                    .and_then(|point| {
                        crate::selection::person_pick(
                            view.people.as_ref(),
                            view.camera,
                            &view.scene,
                            u32::from(view.settings_menu.graphics.distance),
                            point,
                            self.camera_physical.left_shift(),
                        )
                        .ok()
                        .flatten()
                    })
                    .map(camera_live::WorldPick::from_target)
            } else {
                view.scene_pointer()
                    .and(view.hovered)
                    .map(camera_live::WorldPick::from_hit)
            };
            let choosing_footprint = view.planning.as_ref().is_some_and(|form| form.step == 2);
            camera_live::pick_status_host_index(pick, choosing_footprint, false)
        })
    }
    /// Submit or inspect a form on the thread that owns the retained Lua/world state.
    /// Submission queues the original command; it does not advance a paused simulation.
    pub fn request_build_form(
        &self,
        form: crate::build_panel::Request,
        submit: bool,
    ) -> Result<mpsc::Receiver<crate::fresh_city::BuildReply>, String> {
        let sender = self
            .inspection
            .as_ref()
            .and_then(|view| view._fresh_session.as_ref())
            .ok_or("construction requires a retained fresh city")?;
        let (reply, result) = mpsc::channel();
        sender
            .stall_send(
                FreshRequest::Build {
                    form,
                    submit,
                    reply,
                },
                openmt2001::stall_site!("channel send"),
            )
            .map_err(|e| e.to_string())?;
        Ok(result)
    }
    /// Refresh authoritative scene/report records after the worker has executed a command.
    pub fn refresh_fresh_city(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            view.snapshot_needed = false;
        }
        camera_producer::request_refresh(
            self.inspection.as_mut(),
            &self.assets.selection,
            self.menu.as_ref().map(|menu| menu.adjustment_assets()),
            &mut self.loading,
            &mut self.refreshing_fresh,
            &mut self.refresh_retry,
        )
    }
    pub fn inspecting(&self) -> bool {
        self.inspection.is_some()
    }
    /// `F11` / `Alt+Enter` switched the window itself; show that in the panel.
    pub(crate) fn sync_window_mode(&mut self, mode: crate::render_settings::WindowMode) {
        self.engine_settings_ui
            .sync_window_mode(mode, &self.engine_store);
    }
    pub(crate) fn set_modern_camera(&mut self, enabled: bool) {
        self.camera_physical.set_modern_camera(enabled);
    }

    pub(crate) fn set_camera_speed(&mut self, speed: u8) {
        self.camera_physical.set_camera_speed(speed);
    }

    pub(crate) fn set_edge_scroll(&mut self, enabled: bool) {
        self.camera_physical.set_edge_scroll(enabled);
    }

    pub(crate) fn set_audio_mixer(&mut self, mixer: crate::audio_bus::AudioMixer) {
        self.audio_mixer = mixer;
        self.pending_audio_mixer = Some(mixer);
        if let Some(process) = &self.process_frontend {
            process.borrow().audio.set_engine_mixer(mixer);
        }
    }

    pub(crate) fn set_turbo_speed_enabled(&mut self, enabled: bool) {
        self.turbo_speed_enabled = enabled;
        if !enabled
            && let Some(view) = &self.inspection
            && let Some(sender) = &view._fresh_session
        {
            let _ = sender.send(FreshRequest::StepSpeed {
                action: crate::live_host::turbo_speed::Action::ClampStandard,
                turbo_enabled: false,
            });
        }
    }

    /// Map a fresh city key press to an opt-in turbo speed action when enabled.
    fn turbo_hotkey_action(
        &self,
        code: winit::keyboard::KeyCode,
    ) -> Option<crate::live_host::turbo_speed::Action> {
        use crate::live_host::turbo_speed::Action;
        use winit::keyboard::KeyCode;
        if !self.turbo_speed_enabled {
            return None;
        }
        match code {
            KeyCode::Digit4 if self.camera_physical.shift_held() => Some(Action::CycleTurbo),
            KeyCode::Equal | KeyCode::NumpadAdd => Some(Action::Faster),
            KeyCode::Minus | KeyCode::NumpadSubtract => Some(Action::Slower),
            _ => None,
        }
    }

    pub(crate) fn camera_physical_sample(
        &mut self,
        sample: process_frontend::PhysicalSample,
    ) -> Result<(), process_frontend::PhysicalInputError> {
        // Handle opt-in quick toggles & turbo speed hotkeys on fresh presses
        // before mutating physical key state, gated off during text entry or modals.
        if let process_frontend::PhysicalSample::Key {
            key: winit::keyboard::PhysicalKey::Code(code),
            down: true,
            repeat: false,
        } = sample
            && !self.engine_settings_ui.visible()
            && !self.focus_pending()
            && self.loading.is_none()
            && let Some(view) = &self.inspection
        {
            let blocked = view.modern_camera_blocked();
            if blocked {
                self.camera_physical.clear_modern_transient();
            } else if code == winit::keyboard::KeyCode::KeyM
                && self.camera_physical.alt_held()
                && !self.camera_physical.shift_held()
            {
                // Same persisted toggle as the panel row, so the panel and
                // the saved settings never disagree with the live camera.
                self.engine_settings_ui
                    .toggle_modern_camera(&self.engine_store);
                self.set_modern_camera(self.engine_settings_ui.settings.modern_camera);
            } else if let Some(action) = self.turbo_hotkey_action(code)
                && let Some(sender) = &view._fresh_session
            {
                let _ = sender.send(FreshRequest::StepSpeed {
                    action,
                    turbo_enabled: self.turbo_speed_enabled,
                });
            }
        }
        let mut gates = pause_keys::Gates::default();
        if matches!(
            sample,
            process_frontend::PhysicalSample::Key {
                key: winit::keyboard::PhysicalKey::Code(
                    winit::keyboard::KeyCode::F1 | winit::keyboard::KeyCode::KeyP
                ),
                down: true,
                repeat: false,
            }
        ) && let Some(view) = &self.inspection
            && view._fresh_session.is_some()
        {
            gates.active = true;
            gates.poll = (
                view.camera_epoch.map_or(0, |epoch| epoch.serial()),
                self.assets
                    .process_runtime
                    .count822d38()
                    .map_err(|e| e.to_string())?,
            );
            gates.modal = view.options_visible()
                || view.save_visible()
                || view.stats_requested
                || view.result.is_some()
                || view.result_pending.is_some()
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.stats.is_some() || s.result_request.is_some())
                || view
                    .camera_navigation
                    .as_ref()
                    .is_some_and(|n| n.mode() == 4);
            if !matches!(
                sample,
                process_frontend::PhysicalSample::Key {
                    key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::F1),
                    ..
                }
            ) && let Some(graph) = &view.ui_graph
            {
                // This read has no side effects: reject only this press when
                // the chat gate is unavailable; releases and later input live on.
                gates.text_entry = graph.chat_guard57e794_plus345().map_err(|cause| {
                    process_frontend::PhysicalInputError::GateRead {
                        gate: "pause text-entry",
                        cause,
                    }
                })? != 0;
            }
            gates.text_entry |= view.chat_panel.open;
            gates.suppressed = pause_keys::suppressed(&self.assets.process_runtime)?;
        }
        self.dispatch_camera_shortcut(sample)?;
        self.pause_keys.dispatch(sample, gates, &mut self.focus)?;
        // 0x4ba88d: Alt+F5 has only the city and media/sequence gates.
        let capture_active = screenshot::Input::is_f5_press(sample)
            && self
                .inspection
                .as_ref()
                .is_some_and(|view| view._fresh_session.is_some())
            && !pause_keys::suppressed(&self.assets.process_runtime)?;
        self.screenshot.sample(sample, capture_active);
        process_frontend::project_camera_sample(
            &mut self.camera_physical,
            self.inspection.as_mut(),
            sample,
        )?;
        if matches!(sample, process_frontend::PhysicalSample::Unfocus) {
            // Releasing held input is not always a focus loss (a modal opening,
            // a suffix overflow): the window's own focus decides edge scroll.
            self.camera_physical.set_focused(self.menu_focused);
        }
        Ok(())
    }
    fn dispatch_camera_shortcut(
        &mut self,
        sample: process_frontend::PhysicalSample,
    ) -> Result<(), process_frontend::PhysicalInputError> {
        use process_frontend::{PhysicalInputError, PhysicalSample};
        if matches!(sample, PhysicalSample::Unfocus)
            && let Some(view) = &mut self.inspection
        {
            view.citizen.shortcut_input.clear();
        }
        if let PhysicalSample::Key {
            key:
                winit::keyboard::PhysicalKey::Code(
                    winit::keyboard::KeyCode::KeyG | winit::keyboard::KeyCode::Tab,
                ),
            down,
            repeat,
        } = sample
            && !self.focus_pending()
            && let Some(view) = &mut self.inspection
            && let Some(sender) = &view._fresh_session
        {
            let query = if down && !repeat {
                let (reply, result) = mpsc::channel();
                sender
                    .send(FreshRequest::CitizenShortcutGate { reply })
                    .map_err(|e| PhysicalInputError::GateRead {
                        gate: "resident selected-level",
                        cause: e.to_string(),
                    })?;
                Some(result)
            } else {
                None
            };
            view.citizen.shortcut_input.push(sample, query);
            return self.poll_resident_shortcuts();
        }
        self.apply_camera_shortcut(sample, None)
    }
    fn poll_resident_shortcuts(&mut self) -> Result<(), process_frontend::PhysicalInputError> {
        while let Some((sample, busy)) = self
            .inspection
            .as_mut()
            .and_then(|v| v.citizen.shortcut_input.poll())
        {
            // This value was captured from the Session's actual selected record
            // before polling the edge; later UI callbacks cannot replace it.
            let busy = busy.map_err(|cause| process_frontend::PhysicalInputError::GateRead {
                gate: "resident selected-level",
                cause,
            })?;
            self.apply_camera_shortcut(sample, Some(busy))?;
        }
        Ok(())
    }
    fn apply_camera_shortcut(
        &mut self,
        sample: process_frontend::PhysicalSample,
        resident_busy: Option<u8>,
    ) -> Result<(), process_frontend::PhysicalInputError> {
        if camera_keys::is_tab(sample) {
            let active = !self.focus_pending()
                && self.loading.is_none()
                && !self.engine_settings_ui.visible();
            let suppressed =
                pause_keys::suppressed(&self.assets.process_runtime).map_err(|cause| {
                    process_frontend::PhysicalInputError::GateRead {
                        gate: "strategic shortcut",
                        cause,
                    }
                })?;
            self.camera_keys.dispatch_tab(
                sample,
                self.inspection.as_mut(),
                active,
                resident_busy.unwrap_or(0),
                suppressed,
                self.assets.navigation.camera,
            );
            return Ok(());
        }
        let mut gates = camera_keys::Gates::default();
        if matches!(
            sample,
            process_frontend::PhysicalSample::Key {
                key: winit::keyboard::PhysicalKey::Code(
                    winit::keyboard::KeyCode::Tab
                        | winit::keyboard::KeyCode::Home
                        | winit::keyboard::KeyCode::KeyF
                        | winit::keyboard::KeyCode::KeyG
                ),
                down: true,
                repeat: false,
            }
        ) && let Some(view) = &self.inspection
        {
            gates.active = !self.focus_pending() && self.loading.is_none();
            gates.modal = camera_live::flight::modal(view);
            gates.tutorial = view.live_status.as_ref().is_some_and(|s| {
                s.tutorial_controls.all_disabled || s.tutorial_controls.camera_disabled
            });
            gates.free_camera = !view.strategic
                && !self.engine_settings_ui.visible()
                && view.camera_ui.is_none()
                && (view.pointer.is_none()
                    || view
                        .world_caption_pointer(&self.assets.time_panel, self.menu.as_ref())
                        .is_some())
                && pause_keys::suppressed(&self.assets.process_runtime)
                    .is_ok_and(|blocked| !blocked);
            gates.city_view = !self.engine_settings_ui.visible()
                && view
                    .camera_navigation
                    .as_ref()
                    .is_none_or(|n| n.mode() != 1)
                && (view.ui_graph.is_none() || view.graph_input(camera_live::ui_graph::PanelId::E));
            // 0x4ba7c9 requires ordinary frame mode0; camera sequences and
            // media suppression bypass central keyboard dispatch entirely.
            gates.resident_cycle = camera_live::flight::resident_cycle_view_gate(view)
                && !self.engine_settings_ui.visible()
                && resident_busy == Some(0)
                && pause_keys::suppressed(&self.assets.process_runtime)
                    .is_ok_and(|blocked| !blocked);
            if resident_busy.is_some() {
                // The ordinary presentation owns chat's requested-open state.
                // A supplied native graph uses its own actual installed +345;
                // neither route substitutes key focus or the panel's body vote.
                let chat = view
                    .ui_graph
                    .as_ref()
                    .map_or_else(
                        || Ok(view.chat_panel.chat_guard57e794_plus345()),
                        |graph| graph.chat_guard57e794_plus345(),
                    )
                    .map_err(|cause| process_frontend::PhysicalInputError::GateRead {
                        gate: "resident chat",
                        cause,
                    })?;
                gates.resident_cycle &= chat == 0;
            }
            if let Some(graph) = &view.ui_graph {
                // The installed UI owns text focus on this route, including
                // chat. The native continuation is not the live input route.
                gates.text_entry = graph.body(camera_live::ui_graph::PanelId::OtherPrimary(3))
                    || [
                        camera_live::navigation::Group::Primary,
                        camera_live::navigation::Group::Secondary,
                        camera_live::navigation::Group::Tertiary,
                    ]
                    .into_iter()
                    .any(|group| graph.group(group).key_target.is_some());
            }
        }
        gates.text_entry |= self
            .inspection
            .as_ref()
            .is_some_and(|view| view.chat_panel.open);
        if let Some(action) = self.camera_keys.sample(sample, gates)
            && let Some(view) = &mut self.inspection
        {
            view.apply_camera_action(
                action,
                self.assets.navigation.camera,
                &self.assets.selection,
            );
        }
        Ok(())
    }
    fn refresh_inspection_projection(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            if !view.reframe_pending {
                return Ok(());
            }
            let mut changed = view.scene.reframe(view.camera)?;
            if let Some(trees) = &mut view.trees {
                changed.extend(trees.reframe(
                    &mut view.scene,
                    view.camera,
                    view.settings_menu.graphics.detail,
                )?);
            }
            changed.extend(view.detail_visibility.reframe(
                &mut view.scene,
                view.camera,
                view.settings_menu.graphics.distance,
            )?);
            if let Some(locator) = &mut view.locator {
                locator.dirty = true;
            }
            let draw_distance = u32::from(view.settings_menu.graphics.distance);
            let resident_draws = if let Some(people) = &view.people {
                people.reframe(&mut view.scene, view.camera, draw_distance)?
            } else {
                0..0
            };
            changed.extend(resident_draws.clone());
            if let Some(vehicles) = &view.vehicles {
                changed.extend(vehicles.reframe(&mut view.scene, view.camera, draw_distance)?);
            }
            if let Some(transport) = &view.transport {
                changed.extend(transport.reframe(&mut view.scene, view.camera, draw_distance)?);
            }
            let star_detail = view.normal_star_detail();
            let changed =
                normal_city_scene_updates(&mut view.scene, view.camera, star_detail, changed)?;
            for index in changed {
                self.renderer.update_dynamic_vertices(
                    &mut view.prepared,
                    index,
                    &view.scene.draws[index].borrowed(),
                )?;
            }
            self.renderer.sync_light_table(
                &mut view.prepared,
                view.scene.light_table(),
                view.scene.light_table_generation(),
            )?;
            let cameras = view
                .scene
                .draws
                .iter()
                .map(|draw| draw.view_projection.unwrap_or(view.scene.camera))
                .collect::<Vec<_>>();
            self.renderer
                .update_cameras(&view.prepared, &cameras, view.scene.fog)?;
            view.reframe_pending = false;
        }
        Ok(())
    }
    fn inspection_update(&mut self) -> Result<(), String> {
        if let Err(error) = self.poll_resident_shortcuts() {
            eprintln!("Resident shortcut gate: {error:?}");
        }
        if self
            .inspection
            .as_ref()
            .is_some_and(|view| view.camera_ui.is_some())
        {
            return self.refresh_inspection_projection();
        }
        if let Some(view) = &mut self.inspection {
            if !view.camera_turns.is_empty() {
                return Ok(());
            }
            let callback_time = view.started.elapsed().as_secs_f64() * 50.;
            let tick = callback_time.floor() as usize;
            if view.resident_camera_runs() {
                while view.tick <= tick {
                    let disabled = camera_input_disabled(
                        view.live_status
                            .as_ref()
                            .map(|status| status.tutorial_controls),
                    );
                    let settings = view.settings_menu.gameplay;
                    let (keys, buttons, drag) = self.camera_physical.camera_snapshot(
                        view.modern_camera_blocked() || self.engine_settings_ui.visible(),
                        settings.invert_vertical,
                    )?;
                    let mut input = camera_producer::script::input(
                        CameraCallbackInput {
                            keys,
                            buttons,
                            drag,
                        },
                        !disabled,
                        i32::from(settings.mouse_sensitivity),
                        settings.invert_vertical,
                        self.assets
                            .process_runtime
                            .performance_nonzero()
                            .map_err(|e| e.to_string())?,
                    )
                    .mode12;
                    input.build_visible = view.planning.is_some();
                    view.update_citizen_camera(&self.assets.selection, 0., input)?;
                    self.camera_physical.consumed();
                    view.tick += 1;
                }
                if let Some(producer) = &mut view.camera_producer {
                    view.camera = producer.sample_citizen(callback_time.fract() as f32)?;
                }
                view.reframe_pending = true;
                return self.refresh_inspection_projection();
            }
            let previous = view.camera;
            // Interface.DisableCameraControl clears the camera-input byte at
            // 0x920889, but the camera callback keeps running: it still eases
            // toward a scripted pose such as Tutorial 1's BlockCam on Pacific
            // Avenue. Only the independent script gate removes physical input.
            let input_disabled = camera_input_disabled(
                view.live_status
                    .as_ref()
                    .map(|status| status.tutorial_controls),
            );
            while view.tick <= tick {
                if input_disabled {
                    view.keys = [false; 4];
                    view.taps = [false; 4];
                    view.drag = [0; 2];
                    view.mouse_buttons = [false; 2];
                }
                if !view.camera_producer.as_ref().map_or(!view.strategic, |p| {
                    p.legacy_callback_enabled(view.strategic)
                        || p.raw_camera_enabled(view.strategic)
                }) {
                    // Passive kinds still finish the physical poll. Otherwise
                    // entering flight replays mouse motion from the old view.
                    self.camera_physical.consumed();
                    view.tick = tick + 1;
                    view.drag = [0; 2];
                    break;
                }
                let gameplay = view.settings_menu.gameplay;
                // Preserve short host key taps until one original callback consumes them.
                let mut keys = std::array::from_fn(|i| view.keys[i] || view.taps[i]);
                // Sample the SAME process word once for this combined callback.
                let low_height = self
                    .assets
                    .process_runtime
                    .performance_nonzero()
                    .map_err(|e| e.to_string())?;
                let mut buttons = if self.process_frontend.is_some() {
                    self.camera_physical.snapshot()?.1
                } else {
                    view.mouse_buttons
                };
                let mut drag = view.drag;
                let mut modern_pan_keys = [false; 4];
                let mut extra_pan_steps = 0u8;
                if self.camera_physical.modern_camera()
                    && !self.engine_settings_ui.visible()
                    && !view.modern_camera_blocked()
                {
                    let (modern_keys, modern_buttons, _) = self
                        .camera_physical
                        .camera_snapshot(false, gameplay.invert_vertical)?;
                    let wheel_dy = self
                        .camera_physical
                        .wheel_zoom_delta(false, gameplay.invert_vertical);
                    modern_pan_keys = self.camera_physical.modern_pan_keys(false);
                    let pan_steps = self.camera_physical.modern_pan_steps();
                    extra_pan_steps = pan_steps.saturating_sub(1);
                    for i in 0..4 {
                        keys[i] |= modern_keys[i];
                    }
                    if buttons == [false, false] && modern_buttons != [false, false] {
                        buttons = modern_buttons;
                        drag = self.camera_physical.scale_modern_delta(drag);
                        if buttons == [false, true] {
                            drag[1] = drag[1].saturating_add(wheel_dy);
                        }
                    } else if buttons == [false, true] {
                        drag[1] = drag[1].saturating_add(wheel_dy);
                    }
                }
                let input = CameraCallbackInput {
                    keys,
                    drag,
                    buttons,
                }
                .gated(input_disabled);
                if let Some(producer) = &mut view.camera_producer
                    && producer.kind() == 0
                {
                    // The raw owner runs exactly once at the existing 50-Hz boundary.
                    let flight = camera_live::flight::input(view, &self.camera_physical)?;
                    view.camera_producer
                        .as_mut()
                        .ok_or("Flight camera owner retired")?
                        .flight_central(flight)?;
                    self.camera_physical.consumed();
                    view.drag = [0; 2];
                    view.taps = [false; 4];
                    view.tick += 1;
                    continue;
                }
                if let Some(producer) = &mut view.camera_producer
                    && producer.raw_camera_enabled(view.strategic)
                {
                    let mut raw_input = camera_producer::script::input(
                        input,
                        !input_disabled,
                        i32::from(gameplay.mouse_sensitivity),
                        gameplay.invert_vertical,
                        low_height,
                    );
                    raw_input.mode13.district_keys = self.camera_physical.district_keys();
                    producer.raw_central(raw_input)?;
                    if !input_disabled && extra_pan_steps > 0 {
                        for _ in 0..extra_pan_steps {
                            producer.apply_extra_key_pan(modern_pan_keys)?;
                        }
                    }
                    self.camera_physical.consumed();
                    view.drag = [0; 2];
                    view.taps = [false; 4];
                    view.tick += 1;
                    continue;
                }
                legacy_camera_callback(
                    LegacyCamera {
                        controls: &mut view.controls,
                        building_angle: &mut view.building_angle,
                        building_camera: view.building_camera,
                        build_visible: view.planning.is_some(),
                        saved_camera: view.saved_camera,
                        inertia: &mut view.inertia,
                    },
                    input,
                    i32::from(gameplay.mouse_sensitivity),
                    gameplay.invert_vertical,
                    low_height,
                )?;
                if !input_disabled
                    && extra_pan_steps > 0
                    && !view.building_camera
                    && view.planning.is_none()
                {
                    for _ in 0..extra_pan_steps {
                        view.controls.pan_keys_extra(modern_pan_keys);
                    }
                }
                view.drag = [0; 2];
                view.taps = [false; 4];
                if self.process_frontend.is_some() {
                    self.camera_physical.consumed();
                }
                view.tick += 1;
            }
            // Original4b9c94 samples4e0590 using the camera scheduler's remainder
            // fraction (4eb7f0). Host monotonic time supplies the50Hz interval.
            if view.camera_producer.as_ref().map_or(!view.strategic, |p| {
                p.legacy_callback_enabled(view.strategic) || p.raw_camera_enabled(view.strategic)
            }) {
                if let Some(producer) = &mut view.camera_producer
                    && producer.raw_camera_enabled(view.strategic)
                {
                    producer.sample_camera(&mut view.camera, callback_time.fract() as f32)?;
                } else {
                    let (eye, target) = view.inertia.sample(callback_time.fract() as f32)?;
                    view.camera.eye = eye;
                    view.camera.target = target;
                }
            }
            view.commit_camera();
            if !view.reframe_pending
                && previous.eye == view.camera.eye
                && previous.target == view.camera.target
            {
                return Ok(());
            }
            view.reframe_pending = false;
            let mut changed = view.scene.reframe(view.camera)?;
            if let Some(trees) = &mut view.trees {
                changed.extend(trees.reframe(
                    &mut view.scene,
                    view.camera,
                    view.settings_menu.graphics.detail,
                )?);
            }
            changed.extend(view.detail_visibility.reframe(
                &mut view.scene,
                view.camera,
                view.settings_menu.graphics.distance,
            )?);
            if let Some(locator) = &mut view.locator {
                locator.dirty = true;
            }
            let draw_distance = u32::from(view.settings_menu.graphics.distance);
            let resident_draws = if let Some(people) = &view.people {
                people.reframe(&mut view.scene, view.camera, draw_distance)?
            } else {
                0..0
            };
            changed.extend(resident_draws.clone());
            if let Some(vehicles) = &view.vehicles {
                changed.extend(vehicles.reframe(&mut view.scene, view.camera, draw_distance)?);
            }
            if let Some(transport) = &view.transport {
                changed.extend(transport.reframe(&mut view.scene, view.camera, draw_distance)?);
            }
            let star_detail = view.normal_star_detail();
            let changed =
                normal_city_scene_updates(&mut view.scene, view.camera, star_detail, changed)?;
            for index in changed {
                self.renderer.update_dynamic_vertices(
                    &mut view.prepared,
                    index,
                    &view.scene.draws[index].borrowed(),
                )?;
            }
            self.renderer.sync_light_table(
                &mut view.prepared,
                view.scene.light_table(),
                view.scene.light_table_generation(),
            )?;
            let cameras = view
                .scene
                .draws
                .iter()
                .map(|draw| draw.view_projection.unwrap_or(view.scene.camera))
                .collect::<Vec<_>>();
            self.renderer
                .update_cameras(&view.prepared, &cameras, view.scene.fog)?;
        }
        Ok(())
    }
    fn draw_frontend(
        &mut self,
        presenter: &Presenter,
        review: Option<crate::live_host::ResultReview>,
    ) -> Result<(), String> {
        if self.menu.is_some() && self.last_sample.is_none() {
            eprintln!("Main menu: original mode15 orbit and seven original buttons");
        }
        // Original startup registers camera callback4ba580 at50Hz; presentation
        // cadence is independent. Frame0 is a basis record and is never shown.
        let prepare_started = presenter.profile_started();
        let time = self.started.elapsed().as_secs_f64() * 50.;
        let tick = time as usize;
        let sample = tick.min(self.assets.flyby.duration_ticks() - 1);
        let mut opening_ended = false;
        let mut flyby_changes = Vec::new();
        let camera = if self.menu.is_some() {
            // 4952f0 -> 4836e0/483750; 4e02d0 updates the start pose
            // at 50 Hz and 4e0590 presents its fractional phase. Wall
            // fraction stands in for the native scheduler's render phase.
            let phase = (time - tick as f64) as f32;
            self.menu_camera
                .as_mut()
                .ok_or("menu camera missing")?
                .sample(tick, phase)
        } else {
            let progress = attract::advance_flyby(
                &mut self.assets.flyby,
                &mut self.assets.opening_logos,
                &mut self.opening,
                tick,
                || {
                    self.assets.flyby_script.ended(
                        self.assets
                            .process_runtime
                            .performance8b26cc()
                            .map_err(|e| e.to_string())?,
                    )
                },
                |name| {
                    fs::read(
                        self.assets
                            .inputs
                            .installer
                            .content_join("Standard/Cut_scenes")
                            .content_join(name),
                    )
                    .map_err(|e| e.to_string())
                },
            )?;
            opening_ended = progress.ended;
            if let Some(hour) = progress.hour {
                flyby_changes =
                    self.assets
                        .scene
                        .advance_daylight(hour, 0, self.assets.flyby.current())?;
            }
            self.assets.flyby.sample((time - tick as f64) as f32)?
        };
        if self.inspection.is_none() && self.loading.is_none() {
            let audio_camera = if let Some(orbit) = &mut self.menu_camera {
                orbit.sample(tick, 0.)
            } else {
                self.assets.flyby.current()
            };
            self.backdrop_audio.service(
                &self.assets,
                self.process_frontend.as_ref(),
                audio_camera,
                tick as u32,
                self.audio_levels.effects,
            );
        }
        self.sidewalk_camera = camera;
        let mut changed = self.assets.scene.reframe(camera)?;
        changed.extend(flyby_changes);
        if let Some(menu) = &self.menu {
            changed.extend(
                self.assets
                    .scene
                    .apply_normal_star_detail(menu.settings.graphics.detail, camera)?,
            );
            changed.sort_unstable();
            changed.dedup();
        }
        let updates = changed
            .into_iter()
            .map(|index| (index, self.assets.scene.draws[index].borrowed()))
            .collect::<Vec<_>>();
        self.renderer
            .update_dynamic_vertices_batch(&mut self.prepared, &updates)?;
        self.renderer.sync_light_table(
            &mut self.prepared,
            self.assets.scene.light_table(),
            self.assets.scene.light_table_generation(),
        )?;
        let cameras = self
            .assets
            .scene
            .draws
            .iter()
            .map(|draw| draw.view_projection.unwrap_or(self.assets.scene.camera))
            .collect::<Vec<_>>();
        self.renderer
            .update_cameras(&self.prepared, &cameras, self.assets.scene.fog)?;
        self.last_sample = Some(sample);
        // The shared actor is also drawn by live city inspections. Restore
        // its intro matrix even when the flyby sample has not advanced.
        for index in 0..self.mr_monopoly_draws {
            self.renderer.update_camera(
                &self.mr_monopoly,
                index,
                self.assets.scene.camera,
                self.assets.scene.fog,
            )?;
        }
        self.assets.sidewalk_labels.update(
            &self.renderer,
            &mut self.sidewalk_labels,
            &mut self.sidewalk_shading,
            &self.assets.scene,
            self.sidewalk_camera,
            35,
        )?;

        if opening_ended && !self.ended && self.menu.is_none() {
            self.ended = true;
            self.open_menu();
            eprintln!("FlybyEnded: main menu");
        }
        let submit_started = presenter.profile_menu_prepare(prepare_started);
        for layer in frontend_draw::layers(review) {
            match layer {
                frontend_draw::Layer::Background => {
                    self.renderer.draw_city_with_pavement_labels(
                        &self.frame_target.world_color_view,
                        &self.frame_target.world_depth_view,
                        &self.prepared,
                        &self.sidewalk_labels,
                        None,
                        &self.assets.scene.city_light_passes(),
                    );
                    self.renderer.draw_world_overlay(
                        &self.frame_target.world_color_view,
                        &self.frame_target.world_depth_view,
                        &self.mr_monopoly,
                    );
                    self.frame_target.finish_world(&self.renderer);
                    if self.menu.is_none() && self.assets.opening_logos {
                        // The overlays only change with the card, its fade alpha,
                        // the bar height or the renderer's settings: steady frames
                        // reuse the prepared scenes instead of cloning surfaces and
                        // uploading buffers and textures every frame.
                        let generation = self.renderer.settings_generation();
                        let overlay = self.opening_overlays.sequence.get_or_prepare(
                            opening::sequence_key(&self.opening, generation),
                            || self.assets.opening.prepare(&self.renderer, &self.opening),
                        )?;
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            overlay,
                        );
                        if let Some((row, alpha)) = self.opening.credit_row()
                            && let Some(overlay) = self
                                .opening_overlays
                                .credit
                                .get_or_prepare((row, alpha, generation), || {
                                    self.assets.result_text.prepare_credit_rows(
                                        &self.renderer,
                                        &self.credit_rows,
                                        row,
                                        alpha,
                                    )
                                })?
                                .as_ref()
                        {
                            self.renderer.draw_overlay(
                                &self.frame_target.color_view,
                                &self.frame_target.depth_view,
                                overlay,
                            );
                        }
                    }
                }
                frontend_draw::Layer::Menu => {
                    if let Some(menu) = &mut self.menu {
                        menu.draw(
                            &self.renderer,
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                        )?;
                    }
                }
                frontend_draw::Layer::Statistics => {
                    let menu = self.menu.as_ref().ok_or("Final statistics menu missing")?;
                    let view = self
                        .inspection
                        .as_mut()
                        .ok_or("Final statistics view missing")?;
                    view.stats_panel.update(
                        menu.stats_assets(),
                        &self.renderer,
                        view.live_status.as_ref().and_then(|s| s.stats.as_ref()),
                    )?;
                    if let Some(panel) = &view.stats_panel.prepared {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            panel,
                        );
                    }
                }
            }
        }
        self.draw_engine_page()?;
        self.show_user_notice()?;
        if let Some(error) = &self.end_failure {
            self.renderer.draw_overlay(
                &self.frame_target.color_view,
                &self.frame_target.depth_view,
                error,
            );
        }
        presenter.profile_menu_submit(submit_started);
        self.present_frame(presenter)
    }
}
#[path = "intro/controller.rs"]
mod controller;
#[path = "intro/draw.rs"]
mod draw;
#[path = "intro/input.rs"]
mod input;
#[path = "intro/locator_input.rs"]
pub(crate) mod locator_input;
#[path = "intro/navigator_input.rs"]
mod navigator_input;

#[cfg(all(test, feature = "capture"))]
#[path = "intro/particle_fog_tests.rs"]
mod particle_fog_tests;

#[cfg(all(test, feature = "capture"))]
#[path = "intro/marker_growth_tests.rs"]
mod marker_growth_tests;

#[cfg(test)]
#[path = "intro/city_tick_probe_tests.rs"]
mod city_tick_probe_tests;
#[cfg(test)]
#[path = "intro/scene_rebuild_tests.rs"]
mod scene_rebuild_tests;
#[cfg(test)]
#[path = "intro/static_detail_tests.rs"]
mod static_detail_tests;
#[cfg(test)]
#[path = "intro/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "intro/skirmish_reload_tests.rs"]
mod skirmish_reload_tests;

#[cfg(test)]
#[path = "intro/focus_worker_tests.rs"]
mod focus_worker_tests;

#[cfg(test)]
#[path = "intro/camera_producer_live_tests.rs"]
mod camera_producer_live_tests;

#[cfg(test)]
#[path = "intro/load_missing_file_tests.rs"]
mod load_missing_file_tests;

#[cfg(test)]
#[path = "intro/process_worker_tests.rs"]
mod process_worker_tests;
#[cfg(test)]
#[path = "intro/resident_hand_off_tests.rs"]
mod resident_hand_off_tests;

#[cfg(test)]
#[path = "intro/process_review_tests.rs"]
pub(crate) mod process_review_tests;

#[path = "intro/board_names.rs"]
mod board_names;

#[cfg(test)]
#[path = "intro/panel_tooltip_tests.rs"]
mod panel_tooltip_tests;

#[cfg(test)]
#[path = "intro/hud_hover_gap_tests.rs"]
mod hud_hover_gap_tests;

#[cfg(test)]
#[path = "intro/city_audio_retirement_tests.rs"]
mod city_audio_retirement_tests;

#[cfg(all(test, feature = "capture"))]
#[path = "intro/city_frame_gate_tests.rs"]
mod city_frame_gate_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "intro/chat_open_tests.rs"]
mod chat_open_tests;

#[cfg(test)]
#[path = "intro/camera_controls_tests.rs"]
mod camera_controls_tests;

#[cfg(test)]
#[path = "intro/cursor_input_tests.rs"]
mod cursor_input_tests;
#[cfg(test)]
#[path = "intro/engine_button_tests.rs"]
mod engine_button_tests;
#[cfg(test)]
#[path = "intro/engine_modal_tests.rs"]
mod engine_modal_tests;

#[cfg(test)]
#[path = "intro/chat_input_tests.rs"]
mod chat_input_tests;

#[cfg(test)]
#[path = "intro/planner_widget_live_tests.rs"]
mod planner_widget_live_tests;

#[cfg(test)]
#[path = "intro/input_followup_tests.rs"]
mod input_followup_tests;

#[cfg(test)]
#[path = "intro/panel_feedback_tests.rs"]
mod panel_feedback_tests;

#[cfg(test)]
#[path = "intro/vote_modality_tests.rs"]
mod vote_modality_tests;

#[cfg(test)]
#[path = "intro/rereview_live_tests.rs"]
mod rereview_live_tests;

#[cfg(test)]
#[path = "intro/rereview_city_scroll_live_tests.rs"]
mod rereview_city_scroll_live_tests;
