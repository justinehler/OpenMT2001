//! Repeatable headless simulation benchmark CLI (`headless bench`).
//!
//! Runs the deterministic OpenMT2001 headless simulation loop without a window,
//! GPU, or audio stack and reports wall time, ticks/sec, ms/tick, equivalent
//! maximum real-time speed multiplier, and final deterministic state hash.
use crate::{
    dedicated_server::DataPaths,
    fresh_city, live_host, process_dispatch,
    sim_support::{
        DataPathFlags, LoadedAssets, REALTIME_TICKS_PER_SEC, StepOutcome, TICKS_PER_DAY,
        TempAutosaveProfile, choose_skirmish_level, parse_difficulty, parse_seed,
        run_with_large_stack, spawn_auction_stand_in, start_process_runtime, state_hash,
        step_headless_ticks,
    },
};
use openmt2001::skirmish::roster::{Kind, Participant};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

const USAGE: &str = "\
usage: headless bench --data-dir <DIR> [options]

Run a repeatable deterministic simulation benchmark without a GPU or window.

options:
  --data-dir <DIR>       Original game data folder (auto-discovers saved config if omitted)
  --locale <CODE>        Language hint for --data-dir (e.g. usa, gb, ger)
  --scenario <SPEC>      net0..net6 | campaign1..campaign16 | SCENARIO1..16 |
                         sandbox | save:<PATH> (default net0)
  --ticks <N>            Simulation logic ticks per repeat (default 15000 = 1 game day)
  --days <N>             Shorthand for --ticks N*15000 (mutually exclusive with --ticks)
  --repeats <N>          Number of measured repetitions (default 1)
  --map <FILE>           Skirmish map for net* scenarios (default empty.lua)
  --ai <N>               AI opponents for net* scenarios (1..=5, default 1)
  --difficulty <DIFF>    easy|normal|hard or 0|1|2 (default normal)
  --seed <N>             Deterministic RNG seed, decimal or 0x hex (default 0)
  --frame-ms <N>         Simulation milliseconds per frame step (default 40)
  --json                 Emit JSON benchmark summary
  -h, --help             Show this help message

explicit original file paths (alternative to --data-dir):
  --fixtures             Resolve paths through OPENMT2001_FIXTURES
  --assets <DIR>         Extracted/installed game assets (parameters/, Standard/)
  --scene-root <DIR>     Directory holding archive.bin, archive.DIR, BuildEditorModels/
  --executable <FILE>    Original game executable (mc.exe)
  --scripts <DIR>        Default: <executable dir>/scripts
  --language <DIR>       Default: <executable dir>/../US/language/usa";

/// Scenario target for `headless bench`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BenchScenario {
    /// Offline multiplayer Skirmish level (`net0`..`net6` or `300000`..`300006`).
    Skirmish { level: String },
    /// Single-player campaign, sandbox, or tutorial directory token (e.g. `SCENARIO3`, `sandbox`).
    Campaign { token: String },
    /// Existing original v1.4 or V2 save file (`save:<path>`).
    Save(PathBuf),
}

impl BenchScenario {
    /// Parse `--scenario` values such as `net0`, `net1`, `campaign3`, `SCENARIO3`,
    /// `sandbox`, or `save:/path/to/city.sav`.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty --scenario value".into());
        }
        if let Some(path) = trimmed
            .strip_prefix("save:")
            .or_else(|| trimmed.strip_prefix("SAVE:"))
        {
            if path.trim().is_empty() {
                return Err("save:<PATH> requires a non-empty file path".into());
            }
            return Ok(Self::Save(PathBuf::from(path)));
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("net")
            && matches!(rest, "0" | "1" | "2" | "3" | "4" | "5" | "6")
        {
            return Ok(Self::Skirmish { level: lower });
        }
        if let Ok(id) = lower.parse::<u32>()
            && (300_000..=300_006).contains(&id)
        {
            return Ok(Self::Skirmish {
                level: format!("net{}", id - 300_000),
            });
        }
        if let Some(rest) = lower.strip_prefix("campaign")
            && let Ok(num) = rest.parse::<u32>()
            && (1..=16).contains(&num)
        {
            return Ok(Self::Campaign {
                token: format!("SCENARIO{num}"),
            });
        }
        Ok(Self::Campaign {
            token: trimmed.to_owned(),
        })
    }

    pub fn label(&self) -> String {
        match self {
            Self::Skirmish { level } => level.clone(),
            Self::Campaign { token } => token.clone(),
            Self::Save(path) => format!("save:{}", path.display()),
        }
    }
}

/// Parsed CLI intent for `headless bench`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Run(Box<BenchOptions>),
}

/// Resolved options for running a simulation benchmark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchOptions {
    pub paths: DataPaths,
    pub scenario: BenchScenario,
    pub map: String,
    pub ai: usize,
    pub difficulty: i32,
    pub seed: u32,
    pub ticks: u32,
    pub repeats: usize,
    pub frame_ms: i32,
    pub json: bool,
}

/// Metrics recorded for a single benchmark repetition.
#[derive(Clone, Debug, PartialEq)]
pub struct RepeatMetrics {
    pub repeat_index: usize,
    pub executed_ticks: u32,
    pub ended_by_result: bool,
    pub wall_seconds: f64,
    pub ticks_per_sec: f64,
    pub ms_per_tick: f64,
    pub realtime_multiplier: f64,
    pub state_hash: String,
}

impl RepeatMetrics {
    /// Compute throughput and real-time speed multiplier from ticks and elapsed wall time.
    pub fn from_elapsed(
        repeat_index: usize,
        executed_ticks: u32,
        ended_by_result: bool,
        elapsed: Duration,
        state_hash: String,
    ) -> Self {
        let wall_seconds = elapsed.as_secs_f64();
        let ticks_per_sec = if wall_seconds > 0.0 {
            f64::from(executed_ticks) / wall_seconds
        } else {
            0.0
        };
        let ms_per_tick = if executed_ticks > 0 {
            (wall_seconds * 1_000.0) / f64::from(executed_ticks)
        } else {
            0.0
        };
        let realtime_multiplier = ticks_per_sec / REALTIME_TICKS_PER_SEC;
        Self {
            repeat_index,
            executed_ticks,
            ended_by_result,
            wall_seconds,
            ticks_per_sec,
            ms_per_tick,
            realtime_multiplier,
            state_hash,
        }
    }
}

/// Aggregate benchmark report across all repetitions.
#[derive(Clone, Debug, PartialEq)]
pub struct BenchReport {
    pub scenario: String,
    pub requested_ticks: u32,
    pub repeats: Vec<RepeatMetrics>,
    pub total_wall_seconds: f64,
    pub mean_wall_seconds: f64,
    pub median_wall_seconds: f64,
    pub ticks_per_sec: f64,
    pub ms_per_tick: f64,
    pub realtime_multiplier: f64,
    pub state_hash: String,
    pub deterministic: bool,
}

impl BenchReport {
    pub fn aggregate(
        scenario: String,
        requested_ticks: u32,
        repeats: Vec<RepeatMetrics>,
    ) -> Result<Self, String> {
        if repeats.is_empty() {
            return Err("benchmark produced no repetitions".into());
        }
        let first_hash = repeats[0].state_hash.clone();
        let deterministic = repeats.iter().all(|r| r.state_hash == first_hash);
        let total_wall_seconds: f64 = repeats.iter().map(|r| r.wall_seconds).sum();
        let total_ticks: u64 = repeats.iter().map(|r| u64::from(r.executed_ticks)).sum();
        let mean_wall_seconds = total_wall_seconds / repeats.len() as f64;
        let mut sorted_walls: Vec<f64> = repeats.iter().map(|r| r.wall_seconds).collect();
        sorted_walls.sort_by(f64::total_cmp);
        let median_wall_seconds = if sorted_walls.len() % 2 == 1 {
            sorted_walls[sorted_walls.len() / 2]
        } else {
            let hi = sorted_walls.len() / 2;
            (sorted_walls[hi - 1] + sorted_walls[hi]) / 2.0
        };
        let ticks_per_sec = if total_wall_seconds > 0.0 {
            total_ticks as f64 / total_wall_seconds
        } else {
            0.0
        };
        let ms_per_tick = if total_ticks > 0 {
            (total_wall_seconds * 1_000.0) / total_ticks as f64
        } else {
            0.0
        };
        let realtime_multiplier = ticks_per_sec / REALTIME_TICKS_PER_SEC;
        Ok(Self {
            scenario,
            requested_ticks,
            repeats,
            total_wall_seconds,
            mean_wall_seconds,
            median_wall_seconds,
            ticks_per_sec,
            ms_per_tick,
            realtime_multiplier,
            state_hash: first_hash,
            deterministic,
        })
    }
}

/// Returns `true` if `first_arg` selects the `bench` subcommand.
pub fn is_bench_invocation(first_arg: Option<&str>) -> bool {
    matches!(first_arg, Some("bench"))
}

/// Parse CLI arguments for `headless bench [options]`.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliAction, String> {
    parse_args_with_auto_discovery(args, true)
}

fn parse_args_with_auto_discovery(
    args: impl IntoIterator<Item = String>,
    allow_saved_config: bool,
) -> Result<CliAction, String> {
    let mut iter = args.into_iter().peekable();
    if iter.peek().map(String::as_str) == Some("bench") {
        iter.next();
    }

    let mut path_flags = DataPathFlags::default();
    let mut scenario = BenchScenario::Skirmish {
        level: "net0".into(),
    };
    let mut map = String::from("empty.lua");
    let mut ai: usize = 1;
    let mut difficulty: i32 = 1;
    let mut seed: u32 = 0;
    let mut ticks: Option<u32> = None;
    let mut days: Option<u32> = None;
    let mut repeats: usize = 1;
    let mut frame_ms: i32 = 40;
    let mut json = false;

    let next_val = |iter: &mut std::iter::Peekable<_>, flag: &str| -> Result<String, String> {
        iter.next()
            .ok_or_else(|| format!("{flag} requires a value"))
    };

    while let Some(arg) = iter.next() {
        if path_flags.try_consume(&arg, &mut iter)? {
            continue;
        }
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "--scenario" => {
                let raw = next_val(&mut iter, "--scenario")?;
                scenario = BenchScenario::parse(&raw)?;
            }
            "--map" => {
                map = next_val(&mut iter, "--map")?;
            }
            "--ai" => {
                let raw = next_val(&mut iter, "--ai")?;
                let parsed = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --ai `{raw}` (expected 1..=5)"))?;
                if !(1..=5).contains(&parsed) {
                    return Err(format!("invalid --ai `{raw}` (must be between 1 and 5)"));
                }
                ai = parsed;
            }
            "--difficulty" => {
                let raw = next_val(&mut iter, "--difficulty")?;
                difficulty = parse_difficulty(&raw)?;
            }
            "--seed" => {
                let raw = next_val(&mut iter, "--seed")?;
                seed = parse_seed(&raw)?;
            }
            "--ticks" => {
                let raw = next_val(&mut iter, "--ticks")?;
                let parsed = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&v| v > 0)
                    .ok_or_else(|| format!("invalid --ticks `{raw}` (must be > 0)"))?;
                ticks = Some(parsed);
            }
            "--days" => {
                let raw = next_val(&mut iter, "--days")?;
                let parsed = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&v| v > 0)
                    .ok_or_else(|| format!("invalid --days `{raw}` (must be > 0)"))?;
                days = Some(parsed);
            }
            "--repeats" => {
                let raw = next_val(&mut iter, "--repeats")?;
                let parsed = raw
                    .parse::<usize>()
                    .ok()
                    .filter(|&v| v >= 1)
                    .ok_or_else(|| format!("invalid --repeats `{raw}` (must be >= 1)"))?;
                repeats = parsed;
            }
            "--frame-ms" => {
                let raw = next_val(&mut iter, "--frame-ms")?;
                frame_ms = raw
                    .parse::<i32>()
                    .ok()
                    .filter(|&v| v > 0)
                    .ok_or_else(|| format!("invalid --frame-ms `{raw}` (must be > 0)"))?;
            }
            "--json" => json = true,
            other => return Err(format!("unknown option `{other}` (use --help for usage)")),
        }
    }

    if ticks.is_some() && days.is_some() {
        return Err("cannot combine --ticks and --days".into());
    }
    let resolved_ticks = match (ticks, days) {
        (Some(t), None) => t,
        (None, Some(d)) => d
            .checked_mul(TICKS_PER_DAY)
            .ok_or("--days overflows u32 tick budget")?,
        (None, None) => TICKS_PER_DAY,
        (Some(_), Some(_)) => unreachable!(),
    };

    let paths = path_flags.resolve(allow_saved_config)?.ok_or_else(|| {
        "could not locate original game files: supply --data-dir <DIR> (or --assets/--scene-root/--executable, or --fixtures)"
            .to_owned()
    })?;

    Ok(CliAction::Run(Box::new(BenchOptions {
        paths,
        scenario,
        map,
        ai,
        difficulty,
        seed,
        ticks: resolved_ticks,
        repeats,
        frame_ms,
        json,
    })))
}

/// Entrypoint called by the `headless` binary for `headless bench`.
pub fn main(args: impl IntoIterator<Item = String>) -> i32 {
    let action = match parse_args(args) {
        Ok(action) => action,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    match action {
        CliAction::Help => {
            println!("{USAGE}");
            0
        }
        CliAction::Run(options) => {
            let result = run_with_large_stack(move || {
                let mut stdout = io::stdout().lock();
                run_benchmark(&options, &mut stdout)
            });
            match result {
                Ok(report) if report.deterministic => 0,
                Ok(_) => {
                    eprintln!("error: benchmark state hashes diverged across repeats");
                    1
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    1
                }
            }
        }
    }
}

/// Execute the configured benchmark and print progress/summary to `out`.
pub fn run_benchmark(options: &BenchOptions, out: &mut dyn Write) -> Result<BenchReport, String> {
    let load_started = Instant::now();
    let assets = LoadedAssets::load(options.paths.clone())?;
    let load_elapsed = load_started.elapsed();

    if !options.json {
        writeln!(
            out,
            "OpenMT2001 Headless Simulation Benchmark\n\
             scenario={} ticks={} repeats={} seed={} difficulty={} frame_ms={} (assets loaded in {:.3}s)",
            options.scenario.label(),
            options.ticks,
            options.repeats,
            options.seed,
            options.difficulty,
            options.frame_ms,
            load_elapsed.as_secs_f64()
        )
        .map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }

    let mut results = Vec::with_capacity(options.repeats);
    for idx in 1..=options.repeats {
        let metrics = run_single_repeat(&assets, options, idx)?;
        if !options.json {
            let suffix = if metrics.ended_by_result {
                " [result reached]"
            } else {
                ""
            };
            writeln!(
                out,
                "repeat {}/{}: ticks={} wall={:.3}s speed={:.1} ticks/s ({:.3} ms/tick, {:.1}x real-time) state={}{suffix}",
                metrics.repeat_index,
                options.repeats,
                metrics.executed_ticks,
                metrics.wall_seconds,
                metrics.ticks_per_sec,
                metrics.ms_per_tick,
                metrics.realtime_multiplier,
                metrics.state_hash,
            )
            .map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
        results.push(metrics);
    }

    let report = BenchReport::aggregate(options.scenario.label(), options.ticks, results)?;
    if options.json {
        write_report_json(&report, out)?;
    } else {
        writeln!(
            out,
            "Summary: scenario={} repeats={} total_wall={:.3}s median_wall={:.3}s \
             throughput={:.1} ticks/s ({:.3} ms/tick, {:.1}x real-time) state={} deterministic={}",
            report.scenario,
            report.repeats.len(),
            report.total_wall_seconds,
            report.median_wall_seconds,
            report.ticks_per_sec,
            report.ms_per_tick,
            report.realtime_multiplier,
            report.state_hash,
            if report.deterministic { "PASS" } else { "FAIL" }
        )
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(report)
}

fn run_single_repeat(
    assets: &LoadedAssets,
    options: &BenchOptions,
    repeat_index: usize,
) -> Result<RepeatMetrics, String> {
    let image = assets.image()?;
    let board = assets.styled_board(&image)?;
    let file = assets.build_file()?;
    let index = assets.archive_index()?;

    let fresh = !matches!(options.scenario, BenchScenario::Save(_));
    let (process, dispatch) = start_process_runtime(assets, fresh)?;
    let compatibility = openmt2001::compatibility::Mode::default();

    let mut restored_presentation = Vec::new();
    let mut saved_auction = None;

    let mut session = match &options.scenario {
        BenchScenario::Skirmish { level } => {
            process.source_fresh_world().map_err(|e| e.to_string())?;
            let choice = choose_skirmish_level(&image, &assets.paths.scripts, level)?;
            openmt2001::skirmish_maps::Catalog::discover_for(&assets.paths.scripts, assets.release)
                .and_then(|maps| maps.resolve_launch(&assets.paths.scripts, &options.map))
                .map_err(|e| format!("--map {}: {e}", options.map))?;
            let mut participants = vec![Participant {
                kind: Kind::Human,
                token: Some(4),
                name: b"Headless".to_vec(),
                ready: true,
                difficulty: 0,
            }];
            for _ in 0..options.ai {
                let token = (0..10)
                    .find(|t| !participants.iter().any(|p| p.token == Some(*t)))
                    .ok_or("no unused participant token")?;
                participants.push(Participant {
                    kind: Kind::Ai,
                    token: Some(token),
                    name: assets.character_names[token].clone(),
                    ready: true,
                    difficulty: 0,
                });
            }
            let launch = fresh_city::SkirmishLaunch {
                level_id: choice.id,
                directory: choice.directory,
                map: options.map.clone(),
                objective_kind: choice.objective_kind,
                target: choice.target as f32,
                difficulty: options.difficulty,
                participants,
            };
            launch.validate()?;
            let mut session = fresh_city::Session::initialize_joined(
                assets.session_inputs(
                    &image,
                    &board,
                    &file,
                    &index,
                    &choice.on_disk,
                    launch.difficulty,
                    4,
                    b"Headless",
                )?,
                fresh_city::Policy {
                    seed: options.seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                Some(choice.catalog),
                None,
                false,
                Some(&assets.style),
                openmt2001::compatibility::Mode::StrictV14,
                Some(launch),
                Some(process.clone()),
                Some(dispatch),
            )?;
            for task in &mut session.hooks.timers {
                task[12..16].copy_from_slice(&0f32.to_le_bytes());
            }
            session
        }
        BenchScenario::Campaign { token } => {
            process.source_fresh_world().map_err(|e| e.to_string())?;
            let mut session = fresh_city::Session::initialize_joined(
                assets.session_inputs(
                    &image,
                    &board,
                    &file,
                    &index,
                    token,
                    options.difficulty,
                    4,
                    b"Headless",
                )?,
                fresh_city::Policy {
                    seed: options.seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                None,
                None,
                false,
                Some(&assets.style),
                compatibility,
                None,
                Some(process.clone()),
                Some(dispatch),
            )?;
            for task in &mut session.hooks.timers {
                task[12..16].copy_from_slice(&0f32.to_le_bytes());
            }
            session
        }
        BenchScenario::Save(path) => {
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let save = openmt2001::save::SaveFile::parse(&bytes)?;
            save.validate_compatibility(&image)?;
            process.source_load_unjoined().map_err(|e| e.to_string())?;
            let [id, _, _, saved_difficulty] = save.level_metadata()?;
            let catalog = openmt2001::campaign_store::load_catalog(&image, &assets.paths.scripts)?;
            let level = catalog
                .levels
                .get(
                    catalog
                        .find(id)
                        .ok_or("saved level is absent from original catalog")?,
                )
                .ok_or("saved catalog level is missing")?;
            let scenario = std::str::from_utf8(level.directory())
                .map_err(|_| "saved scenario directory is not UTF-8")?;
            let scenario_path =
                openmt2001::campaign_store::original_relative(&assets.paths.scripts, scenario)?
                    .ok_or("saved scenario script directory is missing")?;
            let scenario = scenario_path
                .to_str()
                .ok_or("saved scenario directory is not UTF-8")?
                .to_owned();
            let saved_difficulty = i32::try_from(saved_difficulty)
                .map_err(|_| "saved difficulty exceeds signed range")?;
            let mut session = fresh_city::Session::load_original_joined(
                assets.session_inputs(
                    &image,
                    &board,
                    &file,
                    &index,
                    &scenario,
                    saved_difficulty,
                    0,
                    b"Loaded original game",
                )?,
                fresh_city::Policy {
                    seed: options.seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                &bytes,
                None,
                None,
                Some(&mut restored_presentation),
                Some(&assets.style),
                Some(process.clone()),
                Some(dispatch),
            )?;
            process_dispatch::native_load_completed(&mut session)?;
            let metadata = session.restore_v2_extension_with_image(&save, &image, compatibility)?;
            if let Some(cameras) = &mut session.saved_cameras {
                let _ = openmt2001::save_menu::camera_records::prepare_engine(
                    cameras,
                    metadata.is_some(),
                )?;
            }
            session.repair_imported_resident_models(compatibility, metadata.is_some())?;
            session.validate_business_links()?;
            saved_auction = metadata.and_then(|m| m.auction);
            session
        }
    };

    session
        .chimney_smoke
        .bind_archive(&index, &assets.archive)?;

    let cmd_assets = fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let (auction_renderer, auction_requests) = std::sync::mpsc::channel();
    let presenter = spawn_auction_stand_in(auction_requests);
    let mut host = live_host::Host::new([0., 20., 0.]);
    host.process_runtime = Some(process);
    host.auction_renderer = Some(auction_renderer);
    let _autosave = TempAutosaveProfile::bind(&mut host, session.saved_cameras)?;

    let sim_result = (|| -> Result<(StepOutcome, Duration), String> {
        host.begin_presentation(&session)?;
        host.set_running(true);
        host.apply_restored_presentation(restored_presentation)?;
        host.activate_saved_auction(&mut session)?;
        if let Some(continuation) = saved_auction {
            let state = continuation.apply_with_mode(
                &mut session,
                crate::session_save::AuctionLoadMode::ExactContinuation,
            )?;
            host.restore_auction_widgets(state, &session)?;
        }

        let started = Instant::now();
        let outcome = step_headless_ticks(
            &mut host,
            &mut session,
            &cmd_assets,
            options.ticks,
            options.frame_ms,
        )?;
        let elapsed = started.elapsed();
        Ok((outcome, elapsed))
    })();

    drop(host);
    let _ = presenter.join();
    let (outcome, elapsed) = sim_result?;

    let (executed_ticks, ended_by_result) = match outcome {
        StepOutcome::TicksReached { executed_ticks } => (executed_ticks, false),
        StepOutcome::ResultReached { executed_ticks } => (executed_ticks, true),
    };
    let hash = state_hash(&session);
    Ok(RepeatMetrics::from_elapsed(
        repeat_index,
        executed_ticks,
        ended_by_result,
        elapsed,
        hash,
    ))
}

fn write_report_json(report: &BenchReport, out: &mut dyn Write) -> Result<(), String> {
    write!(
        out,
        "{{\"scenario\":\"{}\",\"requested_ticks\":{},\"repeats\":{},\"total_wall_seconds\":{:.6},\
         \"mean_wall_seconds\":{:.6},\"median_wall_seconds\":{:.6},\"ticks_per_sec\":{:.3},\
         \"ms_per_tick\":{:.6},\"realtime_multiplier\":{:.3},\"state\":\"{}\",\"deterministic\":{}}}",
        json_escape(&report.scenario),
        report.requested_ticks,
        report.repeats.len(),
        report.total_wall_seconds,
        report.mean_wall_seconds,
        report.median_wall_seconds,
        report.ticks_per_sec,
        report.ms_per_tick,
        report.realtime_multiplier,
        report.state_hash,
        report.deterministic
    )
    .map_err(|e| e.to_string())?;
    writeln!(out).map_err(|e| e.to_string())
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<CliAction, String> {
        parse_args_with_auto_discovery(args.iter().map(|s| (*s).to_owned()), false)
    }

    #[test]
    fn invocation_detection_and_help() {
        assert!(is_bench_invocation(Some("bench")));
        assert!(!is_bench_invocation(Some("validate-map")));
        assert!(!is_bench_invocation(Some("server")));
        assert!(!is_bench_invocation(None));
        assert_eq!(parse(&["bench", "--help"]).unwrap(), CliAction::Help);
        assert_eq!(parse(&["bench", "-h"]).unwrap(), CliAction::Help);
    }

    #[test]
    fn scenario_parser_accepts_skirmish_campaign_and_save() {
        assert_eq!(
            BenchScenario::parse("net0").unwrap(),
            BenchScenario::Skirmish {
                level: "net0".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("NET1").unwrap(),
            BenchScenario::Skirmish {
                level: "net1".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("300002").unwrap(),
            BenchScenario::Skirmish {
                level: "net2".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("campaign3").unwrap(),
            BenchScenario::Campaign {
                token: "SCENARIO3".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("SCENARIO12").unwrap(),
            BenchScenario::Campaign {
                token: "SCENARIO12".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("sandbox").unwrap(),
            BenchScenario::Campaign {
                token: "sandbox".into()
            }
        );
        assert_eq!(
            BenchScenario::parse("save:/tmp/test.sav").unwrap(),
            BenchScenario::Save(PathBuf::from("/tmp/test.sav"))
        );
        assert!(BenchScenario::parse("").is_err());
        assert!(BenchScenario::parse("save:").is_err());
    }

    #[test]
    fn cli_parses_explicit_paths_and_rejects_missing_or_bad_flags() {
        let CliAction::Run(opts) = parse(&[
            "bench",
            "--assets",
            "/tmp/game/assets",
            "--scene-root",
            "/tmp/game/scene",
            "--executable",
            "/tmp/game/payload/mc.exe",
            "--scenario",
            "campaign3",
            "--ticks",
            "5000",
            "--repeats",
            "3",
            "--difficulty",
            "hard",
            "--seed",
            "0x10",
            "--json",
        ])
        .unwrap() else {
            panic!("expected Run");
        };
        assert_eq!(
            opts.scenario,
            BenchScenario::Campaign {
                token: "SCENARIO3".into()
            }
        );
        assert_eq!(opts.ticks, 5000);
        assert_eq!(opts.repeats, 3);
        assert_eq!(opts.difficulty, 2);
        assert_eq!(opts.seed, 16);
        assert!(opts.json);

        // Missing data-dir produces a clear error.
        let missing = parse(&["bench", "--ticks", "100"]).unwrap_err();
        assert!(missing.contains("--data-dir"), "{missing}");

        // Invalid numeric bounds and conflicting flags are rejected.
        for bad in [
            vec!["bench", "--ticks", "0"],
            vec!["bench", "--days", "0"],
            vec!["bench", "--ticks", "100", "--days", "1"],
            vec!["bench", "--repeats", "0"],
            vec!["bench", "--ai", "0"],
            vec!["bench", "--ai", "6"],
            vec!["bench", "--difficulty", "impossible"],
            vec!["bench", "--frame-ms", "0"],
            vec!["bench", "--unknown"],
            vec![
                "bench",
                "--data-dir",
                "/nonexistent/openmt/path/does-not-exist",
            ],
        ] {
            assert!(parse(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn metrics_and_aggregation_compute_speed_and_determinism() {
        let r1 = RepeatMetrics::from_elapsed(
            1,
            15_000,
            false,
            Duration::from_secs_f64(1.807_228_9),
            "0123456789abcdef".into(),
        );
        assert!((r1.ticks_per_sec - 8_300.0).abs() < 1.0);
        assert!((r1.realtime_multiplier - 332.0).abs() < 0.1);
        assert!((r1.ms_per_tick - 0.12048).abs() < 0.001);

        let r2 = RepeatMetrics::from_elapsed(
            2,
            15_000,
            false,
            Duration::from_secs_f64(2.0),
            "0123456789abcdef".into(),
        );
        let report = BenchReport::aggregate("net0".into(), 15_000, vec![r1.clone(), r2]).unwrap();
        assert!(report.deterministic);
        assert_eq!(report.state_hash, "0123456789abcdef");

        let diverged = RepeatMetrics::from_elapsed(
            2,
            15_000,
            false,
            Duration::from_secs_f64(2.0),
            "fedcba9876543210".into(),
        );
        let bad_report = BenchReport::aggregate("net0".into(), 15_000, vec![r1, diverged]).unwrap();
        assert!(!bad_report.deterministic);
    }

    #[test]
    #[ignore = "requires original game fixtures configured via OPENMT2001_FIXTURES"]
    fn benchmark_net0_is_deterministic_across_repeats_with_fixtures() {
        let paths = DataPaths::from_fixtures(None, None).unwrap();
        let opts = BenchOptions {
            paths,
            scenario: BenchScenario::Skirmish {
                level: "net0".into(),
            },
            map: "empty.lua".into(),
            ai: 1,
            difficulty: 1,
            seed: 0,
            ticks: 100,
            repeats: 2,
            frame_ms: 40,
            json: false,
        };
        let (report, text) = run_with_large_stack(move || {
            let mut out = Vec::new();
            let report = run_benchmark(&opts, &mut out)?;
            let text = String::from_utf8(out).map_err(|e| e.to_string())?;
            Ok((report, text))
        })
        .unwrap();
        assert!(report.deterministic, "{text}");
        assert_eq!(report.repeats.len(), 2);
        assert_eq!(report.repeats[0].executed_ticks, 100);
        assert_eq!(report.state_hash.len(), 16);
        assert!(text.contains("real-time"), "{text}");
    }
}
