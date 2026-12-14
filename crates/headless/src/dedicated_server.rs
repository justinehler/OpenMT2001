//! Headless dedicated multiplayer server CLI and simulation backend.
//!
//! Runs OpenMT2001 multiplayer matches using the real `fresh_city::Session` and
//! `live_host::Host` simulation without a window, GPU, or audio stack.
use crate::{fresh_city, live_host, process_dispatch};
use openmt2001::{
    content_path::ContentPath as _,
    executable::release::Release,
    network::{
        self, Content, RowKind, SessionLink,
        dedicated::{
            ConsoleReader, MatchBackend, MatchOutcome, PlayingConsole, PlayingControl,
            ServerConfig, ShutdownSignal, run_dedicated_server,
        },
        lobby::{
            Settings,
            worker::{Handle, Ticket},
        },
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "\
Usage:
  headless server [options]
  headless --dedicated [options]
  headless --write-default-config <FILE>

Server options:
  --config <FILE>                 Load server.toml (uses defaults if omitted)
  --write-default-config <FILE>   Write a commented default server.toml and exit
  --data-dir <DIR>                Directory containing your original game files
  --locale <CODE>                 Language hint for --data-dir (e.g. usa, gb, ger)

Explicit game paths (alternative to --data-dir):
  --fixtures                      Resolve paths via OPENMT2001_FIXTURES
  --assets <DIR>                  Game assets directory (parameters/, Standard/)
  --scene-root <DIR>              Directory holding archive.bin, archive.DIR, BuildEditorModels/
  --executable <FILE>             Original game executable (mc.exe)
  --scripts <DIR>                 Default: <executable dir>/scripts
  --language <DIR>                Default: <executable dir>/../US/language/usa

Config overrides (take precedence over server.toml):
  --bind <IP:PORT>                TCP bind address (default 0.0.0.0:2310)
  --session-name <NAME>           Lobby name shown in browser (1..=31 printable chars)
  --password <PW>                 Join password (salted SHA-256 handshake; empty = open)
  --map <FILE>                    Map filename under scripts/MAPS/ (e.g. goodspread.lua)
  --objective <LEVEL>             Multiplayer level (net0..net6 or 300000..300006)
  --target <N>                    Objective target value (0 = default)
  --ai-players <N>                Number of AI opponents (0..5)
  --ai-difficulty <DIFF>          easy|normal|hard or 0|1|2
  --max-humans <N>                Maximum human slots (1..6)
  --min-humans <N>                Minimum remote humans required to auto-start
  --no-auto-start                 Wait for the admin `start` command instead of auto-starting
  --no-auto-restart               Exit after the match ends instead of reopening the lobby
  --no-lan-discovery              Disable UDP 2311 LAN discovery responses
  --frame-ms <N>                  Simulated milliseconds per frame (default 40)
  --pace-ms <N>                   Minimum wall milliseconds per frame (default 40; 0 = unpaced)
  -h, --help                      Show this help message";

/// Resolved player-supplied original game paths needed to stage and simulate a city.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataPaths {
    pub installer: PathBuf,
    pub scene: PathBuf,
    pub executable: PathBuf,
    pub scripts: PathBuf,
    pub language: PathBuf,
}

impl DataPaths {
    /// Discover paths from a single player-supplied original game folder (`--data-dir`).
    pub fn from_data_dir(folder: &Path, locale: Option<&str>) -> Result<Self, String> {
        let discovered = openmt2001::player_config::discover(folder, locale)?;
        Self::from_game_paths(discovered)
    }

    pub(crate) fn from_game_paths(
        discovered: openmt2001::player_config::GamePaths,
    ) -> Result<Self, String> {
        let scripts = discovered
            .intro_map
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| {
                discovered
                    .executable
                    .parent()
                    .map(|p| p.content_join("scripts"))
            })
            .ok_or("could not determine scripts directory from --data-dir")?;
        Ok(Self {
            installer: discovered.assets,
            scene: discovered.scene_root,
            executable: discovered.executable,
            scripts,
            language: discovered.language,
        })
    }

    /// Best-effort auto-discovery from the per-user saved `config.json`.
    pub(crate) fn from_saved_config() -> Option<Self> {
        let config_path = openmt2001::player_config::config_path().ok()?;
        let config = openmt2001::player_config::Config::load(&config_path).ok()?;
        let game = config.game?;
        if !game.executable.is_file() || !game.assets.is_dir() || !game.scene_root.is_dir() {
            return None;
        }
        Self::from_game_paths(game).ok()
    }

    pub(crate) fn derive(
        installer: PathBuf,
        scene: PathBuf,
        executable: PathBuf,
        scripts: Option<PathBuf>,
        language: Option<PathBuf>,
    ) -> Result<Self, String> {
        let dir = executable
            .parent()
            .ok_or("--executable has no parent directory")?;
        let scripts = scripts.unwrap_or_else(|| dir.content_join("scripts"));
        let language = match language {
            Some(language) => language,
            None => dir
                .parent()
                .ok_or("--executable has no payload directory")?
                .content_join("US/language/usa"),
        };
        Ok(Self {
            installer,
            scene,
            executable,
            scripts,
            language,
        })
    }

    pub(crate) fn from_fixtures(
        scripts: Option<PathBuf>,
        language: Option<PathBuf>,
    ) -> Result<Self, String> {
        let fixture = |name: &str| {
            openmt2001::fixtures::optional(name).ok_or_else(|| {
                format!("--fixtures: {name} is not configured (OPENMT2001_FIXTURES)")
            })
        };
        let parameters = fixture("PARAMETERS")?;
        let installer = parameters
            .parent()
            .and_then(Path::parent)
            .ok_or("PARAMETERS fixture is not under an installer")?
            .to_path_buf();
        let scene = fixture("ARCHIVE_DIR")?
            .parent()
            .ok_or("ARCHIVE_DIR fixture has no directory")?
            .to_path_buf();
        Self::derive(installer, scene, fixture("EXE")?, scripts, language)
    }
}

/// Parsed CLI intent for `headless server` / `headless --dedicated`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliAction {
    Help,
    WriteDefaultConfig(PathBuf),
    Run(Box<RunOptions>),
}

/// Resolved startup options for running a dedicated server instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOptions {
    pub config: ServerConfig,
    pub paths: DataPaths,
    pub frame_ms: i32,
    pub pace_ms: u32,
}

/// Returns `true` if `first_arg` selects the dedicated server CLI mode.
pub fn is_dedicated_invocation(first_arg: Option<&str>) -> bool {
    matches!(
        first_arg,
        Some("server" | "--dedicated" | "--write-default-config")
    )
}

/// Parse CLI arguments for `headless server` / `headless --dedicated`.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliAction, String> {
    let mut iter = args.into_iter().peekable();
    if matches!(
        iter.peek().map(String::as_str),
        Some("server" | "--dedicated")
    ) {
        iter.next();
    }

    let mut config_path: Option<PathBuf> = None;
    let mut write_default: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut locale: Option<String> = None;
    let mut fixtures = false;
    let (mut installer, mut scene, mut executable) = (None, None, None);
    let (mut scripts, mut language) = (None, None);

    let mut bind_override: Option<SocketAddr> = None;
    let mut session_name_override: Option<String> = None;
    let mut password_override: Option<String> = None;
    let mut map_override: Option<String> = None;
    let mut objective_override: Option<String> = None;
    let mut target_override: Option<Option<u32>> = None;
    let mut ai_players_override: Option<usize> = None;
    let mut ai_difficulty_override: Option<u8> = None;
    let mut max_humans_override: Option<usize> = None;
    let mut min_humans_override: Option<usize> = None;
    let mut no_auto_start = false;
    let mut no_auto_restart = false;
    let mut no_lan_discovery = false;
    let mut frame_ms: i32 = 40;
    let mut pace_ms: u32 = 40;

    let next_val = |iter: &mut std::iter::Peekable<_>, flag: &str| -> Result<String, String> {
        iter.next()
            .ok_or_else(|| format!("{flag} requires a value"))
    };

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "--config" => config_path = Some(PathBuf::from(next_val(&mut iter, "--config")?)),
            "--write-default-config" => {
                write_default = Some(PathBuf::from(next_val(
                    &mut iter,
                    "--write-default-config",
                )?));
            }
            "--data-dir" => data_dir = Some(PathBuf::from(next_val(&mut iter, "--data-dir")?)),
            "--locale" => locale = Some(next_val(&mut iter, "--locale")?),
            "--fixtures" => fixtures = true,
            "--assets" => installer = Some(PathBuf::from(next_val(&mut iter, "--assets")?)),
            "--scene-root" => scene = Some(PathBuf::from(next_val(&mut iter, "--scene-root")?)),
            "--executable" => {
                executable = Some(PathBuf::from(next_val(&mut iter, "--executable")?));
            }
            "--scripts" => scripts = Some(PathBuf::from(next_val(&mut iter, "--scripts")?)),
            "--language" => language = Some(PathBuf::from(next_val(&mut iter, "--language")?)),
            "--bind" => {
                let raw = next_val(&mut iter, "--bind")?;
                bind_override = Some(
                    raw.parse()
                        .map_err(|e| format!("invalid --bind `{raw}`: {e}"))?,
                );
            }
            "--session-name" => {
                session_name_override = Some(next_val(&mut iter, "--session-name")?);
            }
            "--password" => {
                password_override = Some(next_val(&mut iter, "--password")?);
            }
            "--map" => map_override = Some(next_val(&mut iter, "--map")?),
            "--objective" => objective_override = Some(next_val(&mut iter, "--objective")?),
            "--target" => {
                let raw = next_val(&mut iter, "--target")?;
                let val = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --target `{raw}`"))?;
                target_override = Some((val > 0).then_some(val));
            }
            "--ai-players" => {
                let raw = next_val(&mut iter, "--ai-players")?;
                ai_players_override = Some(
                    raw.parse::<usize>()
                        .map_err(|_| format!("invalid --ai-players `{raw}`"))?,
                );
            }
            "--ai-difficulty" => {
                let raw = next_val(&mut iter, "--ai-difficulty")?;
                let diff = match raw.to_ascii_lowercase().as_str() {
                    "0" | "easy" => 0,
                    "1" | "normal" | "medium" => 1,
                    "2" | "hard" => 2,
                    _ => {
                        return Err(format!(
                            "invalid --ai-difficulty `{raw}`; expected easy, normal, hard, or 0..=2"
                        ));
                    }
                };
                ai_difficulty_override = Some(diff);
            }
            "--max-humans" => {
                let raw = next_val(&mut iter, "--max-humans")?;
                max_humans_override = Some(
                    raw.parse::<usize>()
                        .map_err(|_| format!("invalid --max-humans `{raw}`"))?,
                );
            }
            "--min-humans" => {
                let raw = next_val(&mut iter, "--min-humans")?;
                min_humans_override = Some(
                    raw.parse::<usize>()
                        .map_err(|_| format!("invalid --min-humans `{raw}`"))?,
                );
            }
            "--no-auto-start" => no_auto_start = true,
            "--no-auto-restart" => no_auto_restart = true,
            "--no-lan-discovery" => no_lan_discovery = true,
            "--frame-ms" => {
                let raw = next_val(&mut iter, "--frame-ms")?;
                frame_ms = raw
                    .parse::<i32>()
                    .ok()
                    .filter(|&v| v > 0)
                    .ok_or_else(|| format!("invalid --frame-ms `{raw}` (must be > 0)"))?;
            }
            "--pace-ms" => {
                let raw = next_val(&mut iter, "--pace-ms")?;
                pace_ms = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --pace-ms `{raw}`"))?;
            }
            other => return Err(format!("unknown option `{other}` (use --help for usage)")),
        }
    }

    if let Some(path) = write_default {
        return Ok(CliAction::WriteDefaultConfig(path));
    }

    let mut config = match config_path {
        Some(path) => ServerConfig::load(&path)?,
        None => ServerConfig::default(),
    };
    if let Some(bind) = bind_override {
        config.bind = bind;
    }
    if let Some(name) = session_name_override {
        config.session_name = name;
    }
    if let Some(password) = password_override {
        config.password = password;
    }
    if let Some(map) = map_override {
        config.map = map;
    }
    if let Some(objective) = objective_override {
        config.objective = objective;
    }
    if let Some(target) = target_override {
        config.target = target;
    }
    if let Some(ai) = ai_players_override {
        config.ai_players = ai;
    }
    if let Some(diff) = ai_difficulty_override {
        config.ai_difficulty = diff;
    }
    if let Some(max_h) = max_humans_override {
        config.max_humans = max_h;
    }
    if let Some(min_h) = min_humans_override {
        config.min_humans_to_start = min_h;
    }
    if no_auto_start {
        config.auto_start_when_ready = false;
    }
    if no_auto_restart {
        config.auto_restart = false;
    }
    if no_lan_discovery {
        config.lan_discovery = false;
    }
    config.validate()?;

    let paths = if let Some(dir) = data_dir {
        let mut discovered = DataPaths::from_data_dir(&dir, locale.as_deref())?;
        if let Some(s) = scripts {
            discovered.scripts = s;
        }
        if let Some(l) = language {
            discovered.language = l;
        }
        discovered
    } else if fixtures {
        DataPaths::from_fixtures(scripts, language)?
    } else if let (Some(installer), Some(scene), Some(executable)) = (installer, scene, executable)
    {
        DataPaths::derive(installer, scene, executable, scripts, language)?
    } else {
        return Err(
            "no game files specified: pass --data-dir <DIR> (or --assets/--scene-root/--executable, or --fixtures)"
                .into(),
        );
    };

    Ok(CliAction::Run(Box::new(RunOptions {
        config,
        paths,
        frame_ms,
        pace_ms,
    })))
}

/// Entrypoint called by the `headless` binary when invoked with `server`,
/// `--dedicated`, or `--write-default-config`.
pub fn main(args: impl IntoIterator<Item = String>) -> i32 {
    match run_cli(args) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn run_cli(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    match parse_args(args)? {
        CliAction::Help => {
            println!("{USAGE}");
            Ok(())
        }
        CliAction::WriteDefaultConfig(path) => {
            ServerConfig::write_default(&path)?;
            println!("Wrote default server config to {}", path.display());
            Ok(())
        }
        CliAction::Run(options) => {
            let mut backend =
                HeadlessMatchBackend::load(options.paths, options.frame_ms, options.pace_ms)?;
            let shutdown = ShutdownSignal::new();
            shutdown.install_os_handlers();
            let console = ConsoleReader::spawn_stdin();
            let mut stdout = io::stdout();
            writeln!(
                stdout,
                "[server] OpenMT2001 dedicated server starting (type `help` for admin commands)"
            )
            .map_err(|e| e.to_string())?;
            let _ = stdout.flush();
            run_dedicated_server(
                &options.config,
                &mut backend,
                &console,
                &shutdown,
                &mut stdout,
            )
        }
    }
}

struct LoadedGameAssets {
    paths: DataPaths,
    executable: Vec<u8>,
    archive: Vec<u8>,
    directory: Vec<u8>,
    build_file: Vec<u8>,
    suncols: Vec<u8>,
    game_data: Arc<openmt2001::game_data::GameDataStore>,
    style: openmt2001::board_style::Style,
    character_names: [Vec<u8>; 10],
    release: Release,
}

impl LoadedGameAssets {
    fn load(paths: DataPaths) -> Result<Self, String> {
        openmt2001::durable_write::source_paths::protect(&[
            paths.installer.clone(),
            paths.scene.clone(),
            paths.executable.clone(),
            paths.scripts.clone(),
            paths.language.clone(),
        ])
        .map_err(|e| e.to_string())?;

        let read = |path: PathBuf| fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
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
        let suncols = read(paths.installer.content_join("Standard/SUNCOLS.tga"))?;
        Ok(Self {
            paths,
            executable,
            archive,
            directory,
            build_file,
            suncols,
            game_data,
            style,
            character_names,
            release,
        })
    }

    fn image(&self) -> Result<openmt2001::pe::PeImage<'_>, String> {
        openmt2001::pe::PeImage::with_game_data(&self.executable, &self.game_data)
    }

    fn styled_board(
        &self,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<openmt2001::board::Board, String> {
        let mut board = openmt2001::board::Board::from_v14(image)?;
        self.style.apply_board(&mut board)?;
        Ok(board)
    }
}

/// Production dedicated server backend backed by real player-supplied game data.
pub struct HeadlessMatchBackend {
    assets: LoadedGameAssets,
    frame_ms: i32,
    pace_ms: u32,
}

impl HeadlessMatchBackend {
    pub fn load(paths: DataPaths, frame_ms: i32, pace_ms: u32) -> Result<Self, String> {
        let assets = LoadedGameAssets::load(paths)?;
        Ok(Self {
            assets,
            frame_ms,
            pace_ms,
        })
    }
}

fn hash_part(hash: &mut Sha256, name: &str, bytes: &[u8]) {
    hash.update((name.len() as u64).to_le_bytes());
    hash.update(name);
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

impl MatchBackend for HeadlessMatchBackend {
    type Staged = openmt2001::skirmish::launch::Staged;

    fn lobby_settings(&self, config: &ServerConfig) -> Result<(Settings, [Vec<u8>; 10]), String> {
        let image = self.assets.image()?;
        let scripts = &self.assets.paths.scripts;
        let level_id = config.objective_level_id()?;
        let catalog = openmt2001::campaign_store::load_catalog(&image, scripts)?;
        let selected = catalog
            .levels
            .iter()
            .find(|l| !l.single_player() && l.id() == level_id)
            .ok_or_else(|| {
                format!(
                    "multiplayer level `{}` ({level_id}) not found",
                    config.objective
                )
            })?;
        let directory = std::str::from_utf8(selected.directory())
            .map_err(|_| "level directory is not UTF-8")?;
        let hub =
            openmt2001::campaign_store::original_path(scripts, &format!("{directory}/hub.lua"))?
                .ok_or_else(|| format!("{directory}/hub.lua is missing"))?;
        let hub_bytes = fs::read(&hub).map_err(|e| format!("{}: {e}", hub.display()))?;
        let objective_kind = openmt2001::level_script::objective_selection::evaluate_setup(
            &image, selected, &hub_bytes,
        )?
        .kind;
        let options = openmt2001::skirmish::Options::from_pe(&image)?;
        let rule = options
            .rules()
            .iter()
            .find(|r| r.kind == objective_kind)
            .ok_or("level objective has no setup rule")?;
        let target = match config.target {
            Some(t) if !(rule.minimum..=rule.maximum).contains(&t) => {
                return Err(format!(
                    "target {t} is outside objective range {}..={}",
                    rule.minimum, rule.maximum
                ));
            }
            Some(t) => t,
            None => rule.initial.clamp(rule.minimum, rule.maximum),
        };
        // Verify the configured map resolves cleanly against the local game scripts.
        openmt2001::skirmish_maps::Catalog::discover_for(scripts, image.release())
            .and_then(|maps| maps.resolve_launch(scripts, &config.map))
            .map_err(|e| format!("map `{}`: {e}", config.map))?;

        let settings = Settings {
            name: config.session_name.as_bytes().to_vec(),
            level: level_id,
            parameter_bits: (target as f32).to_bits(),
            difficulty: config.ai_difficulty,
            map: config.map.as_bytes().to_vec(),
            map_checksum: 0,
            release: self.assets.release,
        };
        Ok((settings, self.assets.character_names.clone()))
    }

    fn scripts_dir(&self) -> Option<PathBuf> {
        Some(self.assets.paths.scripts.clone())
    }

    /// Stage connected startup content with the exact same SHA-256 fingerprint
    /// layout as `connected_start::stage_connected` so standard OpenMT2001 GUI
    /// clients validate seamlessly.
    fn stage(&self, ticket: &Ticket) -> Result<(Self::Staged, Content), String> {
        let snapshot = &ticket.view.snapshot;
        if !snapshot.start_enabled() {
            return Err("invalid admitted connected roster".into());
        }
        let image = self.assets.image()?;
        let scripts_root = &self.assets.paths.scripts;
        let mut catalog = openmt2001::campaign_store::load_catalog(&image, scripts_root)?;
        catalog.reset_progress();
        let selected = catalog
            .find(snapshot.settings.level)
            .ok_or("missing connected level")?;
        let level = &catalog.levels[selected];
        let directory = std::str::from_utf8(level.directory())
            .map_err(|_| "invalid connected level directory")?
            .to_owned();
        if !(300_000..=300_006).contains(&level.id())
            || level.single_player()
            || !directory.eq_ignore_ascii_case(&format!("net{}", level.id() - 300_000))
        {
            return Err("invalid connected level identity".into());
        }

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
                    let bytes = fs::read(path)
                        .map_err(|e| format!("missing connected content {relative}: {e}"))?;
                    scripts.insert(relative.to_ascii_lowercase(), bytes);
                }
                None if relative == format!("{directory}/ai.lua") => (),
                None => return Err(format!("missing connected content: {relative}")),
            }
        }
        openmt2001::session::scenarios::stage_maps(scripts_root, &mut scripts)?;

        let objective = openmt2001::level_script::objective_selection::evaluate_setup(
            &image,
            level,
            &scripts[&format!("{directory}/hub.lua").to_ascii_lowercase()],
        )?
        .kind;
        let target = f32::from_bits(snapshot.settings.parameter_bits);
        let options = openmt2001::skirmish::Options::from_pe(&image)?;
        let rule = options
            .rules()
            .iter()
            .find(|r| r.kind == objective)
            .ok_or("unknown connected objective")?;
        if !target.is_finite()
            || target.fract() != 0.
            || target < rule.minimum as f32
            || target > rule.maximum as f32
        {
            return Err("connected parameter bits outside objective bounds".into());
        }
        let map_name = std::str::from_utf8(&snapshot.settings.map)
            .map_err(|_| "invalid connected map name")?;
        let map = openmt2001::skirmish_maps::Catalog::discover_for(scripts_root, image.release())?
            .resolve_launch(scripts_root, map_name)
            .map_err(|e| format!("missing or invalid connected map content: {e}"))?;

        let rows: Vec<_> = snapshot
            .rows
            .iter()
            .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
            .collect();
        let peers: Vec<_> = rows.iter().map(|r| r.peer).collect();
        if peers.first() != Some(&Some(0)) {
            return Err("connected host must occupy compact slot zero".into());
        }
        let local_slot = peers
            .iter()
            .position(|&p| p == Some(ticket.view.local_peer))
            .ok_or("local peer absent from compact connected roster")?;
        let launch = fresh_city::SkirmishLaunch {
            level_id: level.id(),
            directory,
            map: map_name.into(),
            objective_kind: objective,
            target,
            difficulty: snapshot.settings.difficulty as i32,
            participants: rows
                .iter()
                .map(|r| openmt2001::skirmish::roster::Participant {
                    kind: if r.player.kind == RowKind::Human {
                        openmt2001::skirmish::roster::Kind::Human
                    } else {
                        openmt2001::skirmish::roster::Kind::Ai
                    },
                    token: Some(r.player.token as usize),
                    name: r.player.name.clone(),
                    ready: r.player.ready,
                    difficulty: r.difficulty as i32,
                })
                .collect(),
        };
        launch.validate_roster(true)?;

        let parameters_root = self.assets.paths.installer.content_join("parameters");
        let read_text = |name: &str| {
            fs::read_to_string(parameters_root.content_join(name))
                .map_err(|e| format!("missing connected content {name}: {e}"))
        };
        let parameters = read_text("parameter.prm")?;
        let timetable = read_text("timetable.prm")?;
        let era_text = (1930..=2000)
            .step_by(10)
            .map(|year| read_text(&format!("{year}.prm")))
            .collect::<Result<Vec<_>, _>>()?;
        let era_styles = era_text
            .iter()
            .map(|text| openmt2001::building_styles::Styles::from_parameters(text))
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "connected era bank size")?;
        let road_routes = fs::read(
            self.assets
                .paths
                .installer
                .content_join("Standard/route_smalltable.bin"),
        )
        .map_err(|e| format!("missing connected road routes: {e}"))?;

        let mut hash = Sha256::new();
        hash_part(
            &mut hash,
            "startup-version",
            concat!(env!("CARGO_PKG_VERSION"), "/connected-city-6").as_bytes(),
        );
        for (name, bytes) in [
            ("original-executable", self.assets.executable.as_slice()),
            ("archive-directory", &self.assets.directory),
            ("archive", &self.assets.archive),
            ("build-file", &self.assets.build_file),
            ("suncols", &self.assets.suncols),
            ("parameters", parameters.as_bytes()),
            ("timetable", timetable.as_bytes()),
            ("road-routes", &road_routes),
            ("map", &map.bytes),
        ] {
            hash_part(&mut hash, name, bytes);
        }
        let palette: Vec<_> = self
            .assets
            .style
            .pavement
            .into_iter()
            .chain(self.assets.style.text)
            .flat_map(u32::to_le_bytes)
            .collect();
        hash_part(&mut hash, "district-palette", &palette);
        for (name, bytes) in &scripts {
            hash_part(&mut hash, name, bytes);
        }
        for (i, text) in era_text.iter().enumerate() {
            hash_part(&mut hash, &format!("era-{i}"), text.as_bytes());
        }
        let roster = network::codec::encode(&network::Frame {
            session: [1; 16],
            sequence: 0,
            message: network::Message::Lobby(snapshot.clone()),
        })
        .map_err(|e| e.to_string())?;
        hash_part(&mut hash, "registrations", &roster);
        hash_part(&mut hash, "level", &level.bytes);

        let content = Content {
            level: level.id(),
            parameter_bits: snapshot.settings.parameter_bits,
            difficulty: snapshot.settings.difficulty,
            map_checksum: network::map_transfer::checksum(&map.bytes),
            fingerprint: hash.finalize().into(),
        };
        if ticket.expected.is_some_and(|expected| expected != content) {
            return Err("connected startup version/content digest mismatch".into());
        }
        let staged = openmt2001::skirmish::launch::Staged {
            catalog,
            launch,
            scripts,
            map,
            peers,
            local_slot,
            parameters,
            timetable,
            era_styles,
            road_routes,
            content,
        };
        Ok((staged, content))
    }

    fn run_match(
        &mut self,
        worker: Handle,
        ticket: Ticket,
        staged: Self::Staged,
        control: &mut PlayingConsole<'_>,
    ) -> Result<MatchOutcome, String> {
        let image = self.assets.image()?;
        let board = self.assets.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.assets.build_file)?;
        let index = openmt2001::archive::ArchiveIndex::parse(
            &self.assets.directory,
            self.assets.archive.len() as u64,
        )
        .map_err(|e| e.to_string())?;
        let (process, mut activity) =
            live_host::process_runtime::startup_from_data(&self.assets.game_data, "")?;
        let custody =
            process_dispatch::DispatchCustody::startup(activity.take_frontend_startup()?.pause)?;
        process
            .world_controller_reset4c2b80()
            .map_err(|e| e.to_string())?;
        let (dispatch, _timing) = custody.prepare_start(true)?;
        process.source_fresh_world().map_err(|e| e.to_string())?;

        let had_remote_humans = staged
            .peers
            .iter()
            .flatten()
            .any(|&peer| peer != ticket.view.local_peer);

        let mut session = fresh_city::Session::initialize_connected_joined(
            fresh_city::Inputs {
                tree_locators: Some(openmt2001::trees::ambient_locators(
                    &image,
                    &index,
                    &self.assets.archive,
                )?),
                image: &image,
                board: &board,
                file: &file,
                people: openmt2001::people::PeopleModels::load(
                    &image,
                    &index,
                    &self.assets.archive,
                )?,
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image,
                    &index,
                    &self.assets.archive,
                )?,
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image,
                    &index,
                    &self.assets.archive,
                )?,
                road_routes: staged.road_routes.clone(),
                scripts: &self.assets.paths.scripts,
                parameters: &staged.parameters,
                timetable: &staged.timetable,
                era_styles: staged.era_styles.clone(),
                scenario: &staged.launch.directory,
                difficulty: staged.launch.difficulty,
                selected_character: staged.launch.participants[staged.local_slot].token.unwrap(),
                profile_name: &staged.launch.participants[staged.local_slot].name,
                character_names: &self.assets.character_names,
            },
            fresh_city::Policy {
                seed: ticket.seed,
                auxiliary_prior_bytes: [0; 0x11c],
            },
            &staged,
            Some(&self.assets.style),
            process.clone(),
            Some(dispatch),
        )?;
        session
            .chimney_smoke
            .bind_archive(&index, &self.assets.archive)?;

        let binding = worker.bind_world(session.world.topology.epoch().serial())?;
        let mut commands = network::commands::Adapter::new(
            binding,
            ticket.view.host,
            ticket.view.local_peer,
            staged.peers.clone(),
        )
        .map_err(|e| e.to_string())?;
        // A dropped player keeps their seat for a minute so Reconnect works.
        commands.hold_seats_for_reconnect();
        let mut synchronization = network::synchronization::Synchronization::new(
            binding,
            ticket.view.host,
            ticket.view.local_peer,
            staged.peers.clone(),
        )
        .map_err(|e| e.to_string())?;
        session.network_command_timer = Some(
            synchronization
                .enable(&mut session.hooks.timers)
                .map_err(|e| e.to_string())?,
        );
        synchronization
            .barrier
            .open(&mut session.world.city.pause, &mut session.hooks.timers)?;
        session.connected = Some(SessionLink {
            synchronization,
            commands,
            binding,
            worker,
        });
        for task in &mut session.hooks.timers {
            task[12..16].copy_from_slice(&0f32.to_le_bytes());
        }

        let assets = fresh_city::CommandAssets {
            image: &image,
            board: &board,
            file: &file,
        };
        let (auction_renderer, auction_requests) = std::sync::mpsc::channel();
        let presenter = spawn_auction_stand_in(auction_requests);
        let mut host = live_host::Host::new([0., 20., 0.]);
        host.process_runtime = Some(process);
        host.auction_renderer = Some(auction_renderer);
        host.policy.scheduler.network_enabled = true;
        host.policy.scheduler.deadline = 25;
        if let Err(error) = host.begin_presentation(&session) {
            drop(host);
            drop(session);
            let _ = presenter.join();
            return Err(error);
        }
        host.set_running(true);

        let mut last_auction_pass: Option<[u8; 0x78]> = None;
        let mut last_tick = session.world.clock.timing[0];
        let mut samples_seen = 0u64;
        let mut remotes_gone_at: Option<u32> = None;
        let outcome = loop {
            let tick = session.world.clock.timing[0];
            if let Some(link) = &session.connected {
                match control.poll(&link.worker, link.binding, tick) {
                    PlayingControl::Continue => {}
                    PlayingControl::Restart => break Ok(MatchOutcome::RestartRequested),
                    PlayingControl::Shutdown => break Ok(MatchOutcome::Shutdown),
                }
                // Every remote player being gone ends the match only once the
                // seats' reconnect grace has run out; until then a returning
                // player finds the match still running.
                let everyone_gone = had_remote_humans
                    && link
                        .worker
                        .gameplay_owner()
                        .connections_ended(link.binding)
                        .unwrap_or(false);
                let gone_since = if everyone_gone {
                    Some(*remotes_gone_at.get_or_insert(tick))
                } else {
                    remotes_gone_at = None;
                    None
                };
                if gone_since.is_some_and(|since| {
                    tick.saturating_sub(since) >= network::commands::RECONNECT_GRACE_TICKS
                }) {
                    break Ok(MatchOutcome::Completed {
                        reason: "all remote human players disconnected".into(),
                        final_tick: tick,
                    });
                }
            } else {
                break Ok(MatchOutcome::Completed {
                    reason: "network session ended".into(),
                    final_tick: tick,
                });
            }

            let frame_started = Instant::now();
            host.frame(&mut session, &assets, self.frame_ms);
            host.synchronize_time = false;
            host.service_pending_snapshots(&mut session, &assets);
            if let Some(link) = &session.connected {
                let comparisons = &link.synchronization.samples.comparisons;
                for comparison in comparisons.since(samples_seen) {
                    if comparison.local && !comparison.differences.is_empty() {
                        eprintln!(
                            "[sync] desync at tick {} from slot {} ({} difference(s))",
                            comparison.tick,
                            comparison.sender,
                            comparison.differences.len()
                        );
                    }
                }
                samples_seen = comparisons.count;
            }

            if let Some(error) = host.failure.take() {
                break Err(error);
            }

            // Auto-pass server auction turns and answer non-result dialogs so
            // the dedicated server host slot never blocks human players.
            let (auction, prompts) = host.poll_headless_interaction(&session);
            if let Some(error) = host.failure.take() {
                break Err(error);
            }
            if let Some(auction) = &auction
                && auction.visible
                && auction.controls.buttons_enabled & 8 != 0
            {
                let mut record = [0u8; 0x78];
                record.copy_from_slice(&session.world.city.auction.controller.record[..0x78]);
                let held = session
                    .connected
                    .as_ref()
                    .is_some_and(|link| link.synchronization.barrier.active);
                if !held && last_auction_pass != Some(record) {
                    last_auction_pass = Some(record);
                    let _ = host.auction_button(&mut session, &assets, 3);
                }
            }

            let mut result_context = None;
            for prompt in prompts {
                if let Some(dialog) = prompt.dialog {
                    if dialog.callback == 0x48b490 {
                        result_context = Some(dialog.context);
                        break;
                    }
                    let button = dialog.button_count.saturating_sub(1) as u32;
                    let reply = openmt2001::human_dialog::Reply {
                        callback: dialog.callback,
                        context: dialog.context,
                        button,
                    };
                    let _ = host.human_dialog_reply(&mut session, &assets, reply);
                } else if prompt.dismissal_id != 0 {
                    let _ = session.dispatch_session_event(
                        "InterfacePromptDismiss",
                        prompt.dismissal_id as i32,
                        &assets,
                        false,
                    );
                }
            }

            if let Some(error) = host.failure.take() {
                break Err(error);
            }

            if let Some(context) = result_context {
                let final_tick = session.world.clock.timing[0];
                let wait_deadline = Instant::now() + Duration::from_secs(15);
                while let Some(link) = session.connected.as_ref() {
                    if link
                        .worker
                        .gameplay_owner()
                        .connections_ended(link.binding)
                        .unwrap_or(true)
                        || Instant::now() > wait_deadline
                    {
                        break;
                    }
                    match control.poll(&link.worker, link.binding, final_tick) {
                        PlayingControl::Continue => {}
                        PlayingControl::Restart => break,
                        PlayingControl::Shutdown => {
                            drop(host);
                            drop(session);
                            let _ = presenter.join();
                            return Ok(MatchOutcome::Shutdown);
                        }
                    }
                    let _ = host.pump_connected_synchronization(&mut session, &assets);
                    host.service_pending_snapshots(&mut session, &assets);
                    thread::sleep(Duration::from_millis(10));
                }
                let reply = openmt2001::human_dialog::Reply {
                    callback: 0x48b490,
                    context,
                    button: 0,
                };
                let sequence = host
                    .human_dialog_reply(&mut session, &assets, reply)
                    .and_then(|()| host.dispatch_result_event(&mut session, &assets, "FlybyEnded"))
                    .and_then(|()| {
                        host.dispatch_result_event(&mut session, &assets, "CutSceneEnded")
                    })
                    .and_then(|()| host.complete_result_sequence(&mut session));
                let reason = match sequence {
                    Ok(seq) => format!("match result reached ({seq:?})"),
                    Err(err) => format!("match result reached ({err})"),
                };
                break Ok(MatchOutcome::Completed { reason, final_tick });
            }

            let tick_after = session.world.clock.timing[0];
            if tick_after == last_tick && self.pace_ms == 0 {
                // Waiting at the startup barrier or for a peer; yield instead of spinning.
                thread::sleep(Duration::from_micros(500));
            } else {
                last_tick = tick_after;
                let pace = Duration::from_millis(u64::from(self.pace_ms));
                if let Some(rest) = pace.checked_sub(frame_started.elapsed()) {
                    thread::sleep(rest);
                }
            }
        };

        drop(host);
        drop(session);
        let _ = presenter.join();
        outcome
    }
}

fn spawn_auction_stand_in(
    requests: std::sync::mpsc::Receiver<openmt2001::render_requests::auction::Request>,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("dedicated-auction".into())
        .spawn(move || {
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
                    Operation::Prepare { .. } => {
                        Err("Auction renderer already owns an active scene".into())
                    }
                    Operation::Activate if !prepared => {
                        Err("Auction scene was not prepared".into())
                    }
                    Operation::Activate if saved_transition.is_some() => {
                        Err("Auction camera is already active".into())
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
                        _ => Err("Auction restore has no retained scene".into()),
                    },
                };
                let _ = request.reply.send(result);
            }
        })
        .expect("spawn auction stand-in thread")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_temp_path(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "openmt-dedicated-test-{}-{n}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn recognizes_dedicated_invocations() {
        assert!(is_dedicated_invocation(Some("server")));
        assert!(is_dedicated_invocation(Some("--dedicated")));
        assert!(is_dedicated_invocation(Some("--write-default-config")));
        assert!(!is_dedicated_invocation(Some("--scenario")));
        assert!(!is_dedicated_invocation(None));
    }

    #[test]
    fn write_default_config_cli_round_trip() {
        let path = unique_temp_path("server.toml");
        let action = parse_args([
            "server".into(),
            "--write-default-config".into(),
            path.to_string_lossy().into_owned(),
        ])
        .unwrap();
        assert_eq!(action, CliAction::WriteDefaultConfig(path.clone()));
        assert_eq!(
            main([
                "--write-default-config".into(),
                path.to_string_lossy().into_owned(),
            ]),
            0
        );
        let loaded = ServerConfig::load(&path).unwrap();
        assert_eq!(loaded, ServerConfig::default());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn parse_args_loads_config_and_applies_cli_overrides() {
        let cfg_path = unique_temp_path("custom.toml");
        ServerConfig::write_default(&cfg_path).unwrap();

        let action = parse_args([
            "--dedicated".into(),
            "--config".into(),
            cfg_path.to_string_lossy().into_owned(),
            "--assets".into(),
            "/data/assets".into(),
            "--scene-root".into(),
            "/data/scene".into(),
            "--executable".into(),
            "/data/bin/mc.exe".into(),
            "--bind".into(),
            "127.0.0.1:2500".into(),
            "--session-name".into(),
            "LAN Match".into(),
            "--password".into(),
            "tycoon-pass".into(),
            "--map".into(),
            "empty.lua".into(),
            "--objective".into(),
            "net2".into(),
            "--ai-players".into(),
            "1".into(),
            "--ai-difficulty".into(),
            "hard".into(),
            "--no-auto-start".into(),
            "--no-auto-restart".into(),
            "--no-lan-discovery".into(),
            "--pace-ms".into(),
            "0".into(),
        ])
        .unwrap();

        let CliAction::Run(opts) = action else {
            panic!("expected Run action");
        };
        assert_eq!(opts.config.bind, "127.0.0.1:2500".parse().unwrap());
        assert_eq!(opts.config.session_name, "LAN Match");
        assert_eq!(opts.config.password, "tycoon-pass");
        assert!(opts.config.password_required());
        assert_eq!(opts.config.map, "empty.lua");
        assert_eq!(opts.config.objective, "net2");
        assert_eq!(opts.config.ai_players, 1);
        assert_eq!(opts.config.ai_difficulty, 2);
        assert!(!opts.config.auto_start_when_ready);
        assert!(!opts.config.auto_restart);
        assert!(!opts.config.lan_discovery);
        assert_eq!(opts.pace_ms, 0);
        assert_eq!(opts.frame_ms, 40);
        assert_eq!(opts.paths.installer, PathBuf::from("/data/assets"));
        assert_eq!(opts.paths.scene, PathBuf::from("/data/scene"));
        assert_eq!(opts.paths.executable, PathBuf::from("/data/bin/mc.exe"));

        let _ = fs::remove_file(cfg_path);
    }

    #[test]
    fn parse_args_requires_game_data_source() {
        let err = parse_args(["server".into()]).unwrap_err();
        assert!(err.contains("--data-dir"), "unexpected error: {err}");
    }
}
