//! Shared headless game-asset loading, deterministic simulation stepping, and
//! state hashing used by `validate-map` and `bench`.
use crate::{dedicated_server::DataPaths, fresh_city, live_host, process_dispatch};
use openmt2001::{
    content_path::ContentPath as _,
    executable::release::Release,
    network::Content,
    skirmish::roster::{Kind, Participant},
    skirmish_maps::{MapIdentity, ResolvedMap},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

/// 24 game hours of 625 logic ticks each.
pub const TICKS_PER_DAY: u32 = 15_000;
/// 1x real-time simulation speed (1 logic tick every 40 ms).
pub const REALTIME_TICKS_PER_SEC: f64 = 25.0;
/// Worker stack size matching `headless.rs` for deep Lua 4 startup recursion.
pub const WORKER_STACK_BYTES: usize = 32 * 1024 * 1024;

/// Category bytes +0c..+8c: saved building-ID cells written only during save.
const CATEGORY_SAVED_IDS: std::ops::Range<usize> = 0x0c..0x8c;
/// Building +170..+174: host model handle; only presence is simulation state.
const BUILDING_MODEL: std::ops::Range<usize> = 0x170..0x174;

/// Shared CLI path flags for resolving player-supplied original game files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DataPathFlags {
    pub data_dir: Option<PathBuf>,
    pub locale: Option<String>,
    pub fixtures: bool,
    pub installer: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub executable: Option<PathBuf>,
    pub scripts: Option<PathBuf>,
    pub language: Option<PathBuf>,
}

impl DataPathFlags {
    /// Returns `true` if the user supplied any explicit path or fixture flag.
    pub fn has_explicit_source(&self) -> bool {
        self.data_dir.is_some()
            || self.fixtures
            || self.installer.is_some()
            || self.scene.is_some()
            || self.executable.is_some()
            || self.scripts.is_some()
            || self.language.is_some()
    }

    /// Consume one flag if it belongs to the shared data-path group.
    pub fn try_consume(
        &mut self,
        flag: &str,
        iter: &mut std::iter::Peekable<impl Iterator<Item = String>>,
    ) -> Result<bool, String> {
        let next_val = |iter: &mut std::iter::Peekable<_>, name: &str| -> Result<String, String> {
            iter.next()
                .ok_or_else(|| format!("{name} requires a value"))
        };
        match flag {
            "--data-dir" => self.data_dir = Some(PathBuf::from(next_val(iter, "--data-dir")?)),
            "--locale" => self.locale = Some(next_val(iter, "--locale")?),
            "--fixtures" => self.fixtures = true,
            "--assets" => self.installer = Some(PathBuf::from(next_val(iter, "--assets")?)),
            "--scene-root" => self.scene = Some(PathBuf::from(next_val(iter, "--scene-root")?)),
            "--executable" => {
                self.executable = Some(PathBuf::from(next_val(iter, "--executable")?));
            }
            "--scripts" => self.scripts = Some(PathBuf::from(next_val(iter, "--scripts")?)),
            "--language" => self.language = Some(PathBuf::from(next_val(iter, "--language")?)),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Resolve explicit flags, or optionally fall back to saved `config.json`.
    pub fn resolve(&self, allow_saved_config: bool) -> Result<Option<DataPaths>, String> {
        if let Some(dir) = &self.data_dir {
            let mut discovered = DataPaths::from_data_dir(dir, self.locale.as_deref())?;
            if let Some(scripts) = &self.scripts {
                discovered.scripts = scripts.clone();
            }
            if let Some(language) = &self.language {
                discovered.language = language.clone();
            }
            return Ok(Some(discovered));
        }
        if self.fixtures {
            return DataPaths::from_fixtures(self.scripts.clone(), self.language.clone()).map(Some);
        }
        if let (Some(installer), Some(scene), Some(executable)) =
            (&self.installer, &self.scene, &self.executable)
        {
            return DataPaths::derive(
                installer.clone(),
                scene.clone(),
                executable.clone(),
                self.scripts.clone(),
                self.language.clone(),
            )
            .map(Some);
        }
        if self.installer.is_some() || self.scene.is_some() || self.executable.is_some() {
            return Err(
                "explicit path mode requires all three of --assets, --scene-root, and --executable"
                    .into(),
            );
        }
        if allow_saved_config {
            return Ok(DataPaths::from_saved_config());
        }
        Ok(None)
    }
}

/// Pre-loaded original game files shared across repeats or batch validations.
pub(crate) struct LoadedAssets {
    pub paths: DataPaths,
    pub executable: Vec<u8>,
    pub archive: Vec<u8>,
    pub directory: Vec<u8>,
    pub build_file: Vec<u8>,
    pub parameters: String,
    pub timetable: String,
    pub era_styles: [openmt2001::building_styles::Styles; 8],
    pub road_routes: Vec<u8>,
    pub game_data: Arc<openmt2001::game_data::GameDataStore>,
    pub style: openmt2001::board_style::Style,
    pub character_names: [Vec<u8>; 10],
    pub release: Release,
}

impl LoadedAssets {
    pub fn load(paths: DataPaths) -> Result<Self, String> {
        openmt2001::durable_write::source_paths::protect(&[
            paths.installer.clone(),
            paths.scene.clone(),
            paths.executable.clone(),
            paths.scripts.clone(),
            paths.language.clone(),
        ])
        .map_err(|e| e.to_string())?;

        let read = |path: PathBuf| fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
        let read_text = |path: PathBuf| {
            fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        };

        let executable = read(paths.executable.clone())?;
        let release = Release::identify(&executable);
        let game_data = Arc::new(openmt2001::executable::game_data::extract(
            &openmt2001::pe::PeImage::parse(&executable)?.with_source_language(
                &openmt2001::packed_language::PackedLanguage::load(
                    &paths.language.content_join("tycoon"),
                )?,
            ),
            openmt2001::executable::notice::Report::current(),
        )?);
        let image = openmt2001::pe::PeImage::with_game_data(&executable, &game_data)?;
        let style = openmt2001::board_style::Style::load(
            &image,
            &openmt2001::board_style::board_directory(
                &paths.installer,
                openmt2001::board_style::DEFAULT_BOARD,
            ),
        )?;
        let character_names = fresh_city::character_names(&image, &paths.language)?;
        let archive = read(paths.scene.content_join("archive.bin"))?;
        let directory = read(paths.scene.content_join("archive.DIR"))?;
        let build_file = read(paths.scene.content_join("BuildEditorModels/BuildFile.dat"))?;
        let parameters_dir = paths.installer.content_join("parameters");
        let parameters = read_text(parameters_dir.content_join("parameter.prm"))?;
        let timetable = read_text(parameters_dir.content_join("timetable.prm"))?;
        let era_styles = fresh_city::load_era_styles(&parameters_dir)?;
        let road_routes = read(
            paths
                .installer
                .content_join("Standard/route_smalltable.bin"),
        )?;

        Ok(Self {
            paths,
            executable,
            archive,
            directory,
            build_file,
            parameters,
            timetable,
            era_styles,
            road_routes,
            game_data,
            style,
            character_names,
            release,
        })
    }

    pub fn image(&self) -> Result<openmt2001::pe::PeImage<'_>, String> {
        openmt2001::pe::PeImage::with_game_data(&self.executable, &self.game_data)
    }

    pub fn styled_board(
        &self,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<openmt2001::board::Board, String> {
        let mut board = openmt2001::board::Board::from_v14(image)?;
        self.style.apply_board(&mut board)?;
        Ok(board)
    }

    pub fn archive_index(&self) -> Result<openmt2001::archive::ArchiveIndex, String> {
        openmt2001::archive::ArchiveIndex::parse(&self.directory, self.archive.len() as u64)
            .map_err(|e| e.to_string())
    }

    pub fn build_file(&self) -> Result<openmt2001::build_file::BuildFile<'_>, String> {
        openmt2001::build_file::BuildFile::parse(&self.build_file)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn session_inputs<'a, 's>(
        &'a self,
        image: &'a openmt2001::pe::PeImage<'a>,
        board: &'a openmt2001::board::Board,
        file: &'a openmt2001::build_file::BuildFile<'a>,
        index: &'a openmt2001::archive::ArchiveIndex,
        scenario: &'s str,
        difficulty: i32,
        selected_character: usize,
        profile_name: &'s [u8],
    ) -> Result<fresh_city::Inputs<'s, 'a>, String>
    where
        'a: 's,
    {
        Ok(fresh_city::Inputs {
            tree_locators: Some(openmt2001::trees::ambient_locators(
                image,
                index,
                &self.archive,
            )?),
            image,
            board,
            file,
            people: openmt2001::people::PeopleModels::load(image, index, &self.archive)?,
            vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                image,
                index,
                &self.archive,
            )?,
            transport_models: openmt2001::traffic::models::Models::from_original(
                image,
                index,
                &self.archive,
            )?,
            road_routes: self.road_routes.clone(),
            scripts: &self.paths.scripts,
            parameters: &self.parameters,
            timetable: &self.timetable,
            era_styles: self.era_styles.clone(),
            scenario,
            difficulty,
            selected_character,
            profile_name,
            character_names: &self.character_names,
        })
    }

    /// Stage an offline Skirmish session using caller-supplied map bytes (so custom
    /// `.lua` maps outside the read-only original `scripts/MAPS/` folder can run
    /// full engine initialization and simulation dry-runs).
    pub fn stage_custom_skirmish(
        &self,
        image: &openmt2001::pe::PeImage<'_>,
        level_token: &str,
        map_basename: &str,
        map_bytes: Vec<u8>,
        ai_players: usize,
        difficulty: i32,
    ) -> Result<openmt2001::skirmish::launch::Staged, String> {
        let scripts_root = &self.paths.scripts;
        let choice = choose_skirmish_level(image, scripts_root, level_token)?;
        let directory = choice.directory.clone();

        let mut scripts = BTreeMap::new();
        for relative in [
            "auctioncamera",
            "sound",
            "general",
            "commoditysettings",
            "blocksettings",
            "businesssettings",
            "buildingsettings",
            "default",
            "hub",
            "ai",
        ]
        .map(|n| format!("DEFAULT/{n}.lua"))
        .into_iter()
        .chain(["hub", "initialpref", "ai"].map(|n| format!("{directory}/{n}.lua")))
        {
            match openmt2001::campaign_store::original_path(scripts_root, &relative)? {
                Some(path) => {
                    let bytes =
                        fs::read(&path).map_err(|e| format!("missing script {relative}: {e}"))?;
                    scripts.insert(relative.to_ascii_lowercase(), bytes);
                }
                None if relative == format!("{directory}/ai.lua") => (),
                None => return Err(format!("missing game script: {relative}")),
            }
        }
        openmt2001::session::scenarios::stage_maps(scripts_root, &mut scripts)?;

        let checksum = openmt2001::network::map_transfer::checksum(&map_bytes);
        let source_len = u32::try_from(map_bytes.len()).map_err(|_| "map exceeds 32-bit length")?;
        let identity = if map_basename.eq_ignore_ascii_case("empty.lua") && map_bytes.is_empty() {
            MapIdentity::LegacyEmpty
        } else {
            MapIdentity::Named {
                basename: map_basename.to_owned(),
                checksum,
                source_len,
            }
        };
        let resolved_map = ResolvedMap {
            identity,
            bytes: map_bytes,
        };

        let mut participants = vec![Participant {
            kind: Kind::Human,
            token: Some(4),
            name: b"Headless".to_vec(),
            ready: true,
            difficulty: 0,
        }];
        let mut peers = vec![Some(0u8)];
        for _ in 0..ai_players {
            let token = (0..10)
                .find(|t| !participants.iter().any(|p| p.token == Some(*t)))
                .ok_or("no unused participant token")?;
            participants.push(Participant {
                kind: Kind::Ai,
                token: Some(token),
                name: self.character_names[token].clone(),
                ready: true,
                difficulty: 0,
            });
            peers.push(None);
        }

        let launch = fresh_city::SkirmishLaunch {
            level_id: choice.id,
            directory,
            map: map_basename.to_owned(),
            objective_kind: choice.objective_kind,
            target: choice.target as f32,
            difficulty,
            participants,
        };
        launch.validate_roster(true)?;

        let content = Content {
            level: choice.id,
            parameter_bits: (choice.target as f32).to_bits(),
            difficulty: difficulty as u8,
            map_checksum: checksum,
            fingerprint: [0; 32],
        };

        Ok(openmt2001::skirmish::launch::Staged {
            catalog: choice.catalog,
            launch,
            scripts,
            map: resolved_map,
            peers,
            local_slot: 0,
            parameters: self.parameters.clone(),
            timetable: self.timetable.clone(),
            era_styles: self.era_styles.clone(),
            road_routes: self.road_routes.clone(),
            content,
        })
    }
}

/// Selected multiplayer Skirmish level and default objective target.
pub(crate) struct SkirmishLevelChoice {
    pub catalog: openmt2001::level_catalog::Catalog,
    pub id: u32,
    pub directory: String,
    pub on_disk: String,
    pub objective_kind: i32,
    pub target: u32,
}

pub(crate) fn choose_skirmish_level(
    image: &openmt2001::pe::PeImage<'_>,
    scripts: &Path,
    level: &str,
) -> Result<SkirmishLevelChoice, String> {
    let mut catalog = openmt2001::campaign_store::load_catalog(image, scripts)?;
    catalog.reset_progress();
    let id = level.parse::<u32>().ok();
    let selected = catalog
        .levels
        .iter()
        .filter(|l| !l.single_player() && (300_000..=300_006).contains(&l.id()))
        .find(|l| Some(l.id()) == id || l.directory().eq_ignore_ascii_case(level.as_bytes()))
        .ok_or_else(|| format!("unknown multiplayer level `{level}` (expected net0..net6)"))?;
    let directory = std::str::from_utf8(selected.directory())
        .map_err(|_| "level directory is not UTF-8")?
        .to_owned();
    let level_id = selected.id();
    let hub = openmt2001::campaign_store::original_path(scripts, &format!("{directory}/hub.lua"))?
        .ok_or_else(|| format!("{directory}/hub.lua is missing"))?;
    let on_disk = hub
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .ok_or("level directory is not UTF-8")?
        .to_owned();
    let hub_bytes = fs::read(&hub).map_err(|e| format!("{}: {e}", hub.display()))?;
    let kind =
        openmt2001::level_script::objective_selection::evaluate_setup(image, selected, &hub_bytes)?
            .kind;
    let options = openmt2001::skirmish::Options::from_pe(image)?;
    let rule = options
        .rules()
        .iter()
        .find(|r| r.kind == kind)
        .ok_or("level objective has no setup rule")?;
    let target = rule.initial.clamp(rule.minimum, rule.maximum);
    Ok(SkirmishLevelChoice {
        catalog,
        id: level_id,
        directory,
        on_disk,
        objective_kind: kind,
        target,
    })
}

/// Disposable temp directory for midnight autosaves during headless runs.
pub(crate) struct TempAutosaveProfile(PathBuf);

impl TempAutosaveProfile {
    pub fn bind(
        host: &mut live_host::Host,
        saved_cameras: Option<[[u8; 196]; 2]>,
    ) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let profile = loop {
            let root = std::env::temp_dir().join(format!(
                "openmt-headless-tool-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let directory = fs::DirBuilder::new();
            #[cfg(unix)]
            let mut directory = directory;
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                directory.mode(0o700);
            }
            match directory.create(&root) {
                Ok(()) => break Self(root),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("headless temp autosave profile: {error}")),
            }
        };
        let cameras = match saved_cameras {
            Some(records) => records,
            None => openmt2001::save_menu::camera_records::fresh_city()?,
        };
        host.fixed_save_cameras = Some((cameras, 0));
        host.autosave_profile_root = Some(openmt2001::save_menu::selected_profile_root(
            &profile.0,
            b"Headless",
        ));
        Ok(profile)
    }
}

impl Drop for TempAutosaveProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Auction renderer stand-in returning the live renderer's transition values.
pub(crate) fn spawn_auction_stand_in(
    requests: std::sync::mpsc::Receiver<openmt2001::render_requests::auction::Request>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        use openmt2001::render_requests::auction::Operation;
        let mut actors = None;
        let mut prepared = false;
        let mut transition = 0u32;
        let mut saved_transition = None;
        while let Ok(request) = requests.recv() {
            if let Some(events) = &actors {
                let _ = std::sync::mpsc::Receiver::try_iter(events).count();
            }
            let result = match request.operation {
                Operation::Prepare { actor_events, .. } if !prepared => {
                    prepared = true;
                    actors = Some(actor_events);
                    Ok(0)
                }
                Operation::Prepare { .. } => Err("auction renderer already active".into()),
                Operation::Activate if !prepared => Err("auction scene not prepared".into()),
                Operation::Activate if saved_transition.is_some() => {
                    Err("auction camera already active".into())
                }
                Operation::Activate => {
                    let previous = std::mem::replace(&mut transition, 1);
                    saved_transition = Some(previous);
                    Ok(previous)
                }
                Operation::Restore => match saved_transition.take() {
                    Some(previous) if prepared => {
                        prepared = false;
                        actors = None;
                        transition = previous;
                        Ok(0)
                    }
                    _ => Err("auction restore has no retained scene".into()),
                },
            };
            let _ = request.reply.send(result);
        }
    })
}

/// Start a fresh process runtime and dispatch seed ready for session init.
pub(crate) fn start_process_runtime(
    assets: &LoadedAssets,
    fresh: bool,
) -> Result<(openmt2001::process_runtime::Handle, process_dispatch::Seed), String> {
    let (process, mut activity) =
        live_host::process_runtime::startup_from_data(&assets.game_data, "")?;
    let custody =
        process_dispatch::DispatchCustody::startup(activity.take_frontend_startup()?.pause)?;
    process
        .world_controller_reset4c2b80()
        .map_err(|e| e.to_string())?;
    let (dispatch, _timing) = custody.prepare_start(fresh)?;
    Ok((process, dispatch))
}

/// Outcome of stepping a headless simulation loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    TicksReached { executed_ticks: u32 },
    ResultReached { executed_ticks: u32 },
}

/// Advance a headless `Host` + `Session` for up to `max_ticks` logic ticks,
/// automatically passing human auction turns and dismissing non-result dialogs.
pub(crate) fn step_headless_ticks(
    host: &mut live_host::Host,
    session: &mut fresh_city::Session<'_>,
    assets: &fresh_city::CommandAssets<'_, '_>,
    max_ticks: u32,
    frame_ms: i32,
) -> Result<StepOutcome, String> {
    const STALL_FRAMES: u32 = 30_000;
    let start_tick = session.world.clock.timing[0];
    let target_tick = start_tick.saturating_add(max_ticks);
    let mut last_tick = start_tick;
    let mut stalled_frames = 0u32;
    let mut last_auction_pass: Option<[u8; 0x78]> = None;

    loop {
        let tick = session.world.clock.timing[0];
        if tick >= target_tick {
            return Ok(StepOutcome::TicksReached {
                executed_ticks: tick.saturating_sub(start_tick),
            });
        }

        host.frame(session, assets, frame_ms);
        if let Some(error) = host.failure.take() {
            return Err(error);
        }

        // Handle modal auctions and prompts with deterministic auto-policy so
        // headless runs never block waiting for interactive human input.
        let status = host.status(session);
        if let Some(auction) = &status.auction
            && auction.visible
            && auction.controls.buttons_enabled & 8 != 0
        {
            let mut record = [0u8; 0x78];
            record.copy_from_slice(&session.world.city.auction.controller.record[..0x78]);
            if last_auction_pass != Some(record) {
                last_auction_pass = Some(record);
                host.auction_button(session, assets, 3)?;
            }
        }

        for prompt in status.prompts {
            if let Some(dialog) = prompt.dialog {
                if dialog.callback == 0x48b490 {
                    let final_tick = session.world.clock.timing[0];
                    return Ok(StepOutcome::ResultReached {
                        executed_ticks: final_tick.saturating_sub(start_tick),
                    });
                }
                let button = dialog.button_count.saturating_sub(1) as u32;
                let reply = openmt2001::human_dialog::Reply {
                    callback: dialog.callback,
                    context: dialog.context,
                    button,
                };
                host.human_dialog_reply(session, assets, reply)?;
            } else if prompt.dismissal_id != 0 {
                session.dispatch_session_event(
                    "InterfacePromptDismiss",
                    prompt.dismissal_id as i32,
                    assets,
                    false,
                )?;
            }
        }

        let tick = session.world.clock.timing[0];
        if tick == last_tick {
            stalled_frames += 1;
            if stalled_frames >= STALL_FRAMES {
                return Err(format!(
                    "simulation stalled at tick {tick} for {stalled_frames} frames"
                ));
            }
        } else {
            stalled_frames = 0;
            last_tick = tick;
        }
    }
}

/// Deterministic 64-bit (16 lowercase hex) state hash over the live simulation
/// world, matching `headless.rs::digest`.
pub(crate) fn state_hash(session: &fresh_city::Session<'_>) -> String {
    let world = &session.world;
    let clock = &world.clock;
    let mut hash = Sha256::new();
    for word in clock.timing.iter().chain(clock.calendar.iter()) {
        hash.update(word.to_le_bytes());
    }
    for row in &world.categories {
        hash.update(&row[..CATEGORY_SAVED_IDS.start]);
        hash.update(&row[CATEGORY_SAVED_IDS.end..]);
    }
    for record in &world.buildings {
        hash.update(&record[..BUILDING_MODEL.start]);
        hash.update([u8::from(record[BUILDING_MODEL] != [0; 4])]);
        hash.update(&record[BUILDING_MODEL.end..]);
    }
    for record in &world.ledgers.businesses {
        hash.update(record);
    }
    let residents = &world.ledgers.residents;
    hash.update(residents.active_count.to_le_bytes());
    for node in &residents.nodes {
        hash.update(node.as_bytes());
    }
    for account in &residents.accounts {
        hash.update(account.as_bytes());
    }
    for player in &world.ledgers.players {
        hash.update(player.cash.to_bits().to_le_bytes());
        hash.update(player.owned_categories);
    }
    hash.update(world.objective.reached);
    hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Compute lowercase hex SHA-256 of arbitrary bytes.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Parse decimal or `0x`-prefixed hexadecimal `u32` seed.
pub(crate) fn parse_seed(raw: &str) -> Result<u32, String> {
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16)
    } else {
        raw.parse::<u32>()
    }
    .map_err(|_| format!("invalid --seed `{raw}` (expected decimal or 0x hex u32)"))
}

/// Parse difficulty name (`easy`, `normal`, `hard`) or number (`0`, `1`, `2`).
pub(crate) fn parse_difficulty(raw: &str) -> Result<i32, String> {
    match raw.to_ascii_lowercase().as_str() {
        "0" | "easy" => Ok(0),
        "1" | "normal" | "medium" => Ok(1),
        "2" | "hard" => Ok(2),
        _ => Err(format!(
            "invalid --difficulty `{raw}` (expected easy, normal, hard, or 0..=2)"
        )),
    }
}

/// Run a closure on a thread with a 32 MiB stack (matching `headless.rs`).
pub(crate) fn run_with_large_stack<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let handle = thread::Builder::new()
        .name("openmt-headless-worker".into())
        .stack_size(WORKER_STACK_BYTES)
        .spawn(f)
        .map_err(|e| format!("failed to spawn headless worker thread: {e}"))?;
    match handle.join() {
        Ok(result) => result,
        Err(_) => Err("headless worker thread panicked".into()),
    }
}
