//! Headless custom Skirmish `.lua` map validator (`headless validate-map`).
//!
//! Validates a single `.lua` custom Skirmish map file or a flat directory of
//! `.lua` maps without a GPU, window, or audio stack:
//! - Filename safety (`openmt2001::skirmish_maps::check_name`), non-symlink,
//!   regular file, bounded size (`MAX_SOURCE_LEN` = 1 MiB), valid UTF-8, and
//!   rejection of precompiled binary Lua chunks or embedded NUL bytes.
//! - SHA-256 content fingerprint (and original additive map checksum).
//! - Lua 4.0 syntax parsing and sandboxed VM execution.
//! - When player-supplied original game data is provided via `--data-dir` (or
//!   auto-discovered from saved `config.json`), runs full Skirmish map
//!   initialization plus a deterministic dry-run simulation tick sanity check.
use crate::{
    dedicated_server::DataPaths,
    fresh_city, live_host,
    sim_support::{
        DataPathFlags, LoadedAssets, StepOutcome, TICKS_PER_DAY, TempAutosaveProfile, parse_seed,
        run_with_large_stack, sha256_hex, spawn_auction_stand_in, start_process_runtime,
        state_hash, step_headless_ticks,
    },
};
use openmt2001::{
    lua4::{Runtime, Value},
    skirmish_maps::{MAX_MAPS, MAX_SOURCE_LEN},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// Default dry-run length when game data is present (1 game hour = 625 ticks).
pub const DEFAULT_DRY_RUN_TICKS: u32 = 625;

const USAGE: &str = "\
usage: headless validate-map <PATH_OR_DIR> [options]

Validate one custom Skirmish .lua map file or a directory of .lua maps.

options:
  --data-dir <DIR>       Original game data folder for full map init + dry-run sim
  --locale <CODE>        Language hint for --data-dir (e.g. usa, gb, ger)
  --static-only          Skip saved-config auto-discovery; run static checks only
  --ticks <N>            Dry-run simulation ticks when game data is present (default 625)
  --days <N>             Shorthand for --ticks N*15000 (mutually exclusive with --ticks)
  --objective <LEVEL>    Multiplayer level for dry-run init (net0..net6, default net0)
  --seed <N>             Deterministic RNG seed, decimal or 0x hex (default 0)
  --json                 Emit one JSON object per map instead of plain text
  -h, --help             Show this help message

explicit original file paths (alternative to --data-dir):
  --fixtures             Resolve paths through OPENMT2001_FIXTURES
  --assets <DIR>         Extracted/installed game assets (parameters/, Standard/)
  --scene-root <DIR>     Directory holding archive.bin, archive.DIR, BuildEditorModels/
  --executable <FILE>    Original game executable (mc.exe)
  --scripts <DIR>        Default: <executable dir>/scripts
  --language <DIR>       Default: <executable dir>/../US/language/usa";

/// Validation depth executed for a map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationMode {
    Static,
    Full,
}

impl ValidationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Full => "full",
        }
    }
}

/// Static statistics collected during sandboxed Lua 4.0 dry execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticMapStats {
    pub add_building_calls: usize,
    pub add_business_calls: usize,
    pub referenced_blocks: usize,
    pub included_scripts: Vec<String>,
    pub random_city_called: bool,
}

/// Live starting-state and dry-run metrics collected when game data is present.
#[derive(Clone, Debug, PartialEq)]
pub struct SimMapStats {
    pub occupied_blocks: usize,
    pub total_blocks: usize,
    pub active_buildings: usize,
    pub active_businesses: usize,
    pub starting_residents: u32,
    pub starting_cash: f32,
    pub dry_run_ticks: u32,
    pub final_state_hash: String,
    pub lua_warnings: u64,
}

/// Validation result for a single `.lua` map file.
#[derive(Clone, Debug, PartialEq)]
pub struct MapReport {
    pub path: PathBuf,
    pub name: String,
    pub passed: bool,
    pub mode: ValidationMode,
    pub size_bytes: Option<usize>,
    pub sha256: Option<String>,
    pub legacy_checksum: Option<u32>,
    pub static_stats: Option<StaticMapStats>,
    pub sim_stats: Option<SimMapStats>,
    pub error: Option<String>,
}

/// Summary of validating one file or a directory batch.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchSummary {
    pub reports: Vec<MapReport>,
    pub passed: usize,
    pub failed: usize,
    pub mode: ValidationMode,
}

/// Parsed CLI intent for `headless validate-map`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Run(ValidateOptions),
}

/// Options controlling `headless validate-map`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateOptions {
    pub target: PathBuf,
    pub data_paths: Option<DataPaths>,
    pub dry_run_ticks: u32,
    pub objective: String,
    pub seed: u32,
    pub json: bool,
}

/// Returns `true` if `first_arg` selects the `validate-map` subcommand.
pub fn is_validate_map_invocation(first_arg: Option<&str>) -> bool {
    matches!(first_arg, Some("validate-map"))
}

/// Parse CLI arguments for `headless validate-map <path-or-dir> [options]`.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliAction, String> {
    parse_args_with_auto_discovery(args, true)
}

fn parse_args_with_auto_discovery(
    args: impl IntoIterator<Item = String>,
    allow_saved_config: bool,
) -> Result<CliAction, String> {
    let mut iter = args.into_iter().peekable();
    if iter.peek().map(String::as_str) == Some("validate-map") {
        iter.next();
    }

    let mut target: Option<PathBuf> = None;
    let mut path_flags = DataPathFlags::default();
    let mut static_only = false;
    let mut ticks: Option<u32> = None;
    let mut days: Option<u32> = None;
    let mut objective = String::from("net0");
    let mut seed: u32 = 0;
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
            "--static-only" => static_only = true,
            "--json" => json = true,
            "--ticks" => {
                let raw = next_val(&mut iter, "--ticks")?;
                let value = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --ticks `{raw}` (expected non-negative u32)"))?;
                ticks = Some(value);
            }
            "--days" => {
                let raw = next_val(&mut iter, "--days")?;
                let value =
                    raw.parse::<u32>().ok().filter(|&v| v > 0).ok_or_else(|| {
                        format!("invalid --days `{raw}` (expected positive integer)")
                    })?;
                days = Some(value);
            }
            "--objective" => {
                objective = next_val(&mut iter, "--objective")?;
            }
            "--seed" => {
                let raw = next_val(&mut iter, "--seed")?;
                seed = parse_seed(&raw)?;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}` (use --help for usage)"));
            }
            positional => {
                if target.is_some() {
                    return Err(format!(
                        "unexpected extra path `{positional}`; provide one map file or directory"
                    ));
                }
                target = Some(PathBuf::from(positional));
            }
        }
    }

    let target = target.ok_or(
        "missing <PATH_OR_DIR>: supply a .lua map file or directory (use --help for usage)",
    )?;

    if ticks.is_some() && days.is_some() {
        return Err("cannot combine --ticks and --days".into());
    }
    if static_only && path_flags.has_explicit_source() {
        return Err("cannot combine --static-only with --data-dir or explicit game paths".into());
    }

    let dry_run_ticks = match (ticks, days) {
        (Some(t), None) => t,
        (None, Some(d)) => d
            .checked_mul(TICKS_PER_DAY)
            .ok_or("--days overflows u32 tick budget")?,
        (None, None) => DEFAULT_DRY_RUN_TICKS,
        (Some(_), Some(_)) => unreachable!(),
    };

    let data_paths = if static_only {
        None
    } else {
        path_flags.resolve(allow_saved_config)?
    };

    Ok(CliAction::Run(ValidateOptions {
        target,
        data_paths,
        dry_run_ticks,
        objective,
        seed,
        json,
    }))
}

/// Entrypoint called by the `headless` binary for `headless validate-map`.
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
            let result = if options.data_paths.is_some() {
                run_with_large_stack(move || {
                    let mut stdout = io::stdout().lock();
                    validate_path(&options, &mut stdout)
                })
            } else {
                let mut stdout = io::stdout().lock();
                validate_path(&options, &mut stdout)
            };
            match result {
                Ok(summary) if summary.failed == 0 => 0,
                Ok(_) => 1,
                Err(error) => {
                    eprintln!("error: {error}");
                    1
                }
            }
        }
    }
}

/// Validate a single `.lua` map file without original game data (static checks +
/// sandboxed Lua 4.0 syntax & dry-execution check).
pub fn validate_file_static(path: &Path) -> MapReport {
    validate_file_with_assets(path, None, 0, "net0", 0)
}

/// Validate one file or a directory of `.lua` maps and write human- or
/// machine-readable lines to `out`.
pub fn validate_path(
    options: &ValidateOptions,
    out: &mut dyn Write,
) -> Result<BatchSummary, String> {
    let meta = fs::symlink_metadata(&options.target)
        .map_err(|e| format!("{}: {e}", options.target.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "refusing symlink target: {}",
            options.target.display()
        ));
    }

    let assets = match &options.data_paths {
        Some(paths) => Some(LoadedAssets::load(paths.clone())?),
        None => None,
    };
    let mode = if assets.is_some() {
        ValidationMode::Full
    } else {
        ValidationMode::Static
    };

    if !options.json && assets.is_none() {
        writeln!(
            out,
            "note: running static validation only (pass --data-dir <DIR> for full map init and simulation dry-run)"
        )
        .map_err(|e| e.to_string())?;
    }

    let mut reports = Vec::new();
    if meta.is_dir() {
        let entries = collect_directory_maps(&options.target)?;
        if entries.is_empty() {
            return Err(format!(
                "no .lua map files found in {}",
                options.target.display()
            ));
        }
        let case_conflicts = detect_case_conflicts(&entries);
        for path in entries {
            let name = file_name_display(&path);
            let report = if let Some(other) = case_conflicts.get(&name.to_ascii_lowercase()) {
                if other.len() > 1 {
                    fail_report(
                        &path,
                        mode,
                        format!(
                            "case-ambiguous map filename in directory: {}",
                            other.join(", ")
                        ),
                    )
                } else {
                    validate_file_with_assets(
                        &path,
                        assets.as_ref(),
                        options.dry_run_ticks,
                        &options.objective,
                        options.seed,
                    )
                }
            } else {
                validate_file_with_assets(
                    &path,
                    assets.as_ref(),
                    options.dry_run_ticks,
                    &options.objective,
                    options.seed,
                )
            };
            write_report(&report, options.json, out)?;
            reports.push(report);
        }
    } else {
        let report = validate_file_with_assets(
            &options.target,
            assets.as_ref(),
            options.dry_run_ticks,
            &options.objective,
            options.seed,
        );
        write_report(&report, options.json, out)?;
        reports.push(report);
    }

    let passed = reports.iter().filter(|r| r.passed).count();
    let failed = reports.len() - passed;
    if !options.json && reports.len() > 1 {
        writeln!(
            out,
            "Summary: {passed} passed, {failed} failed ({} total, mode={})",
            reports.len(),
            mode.as_str()
        )
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;

    Ok(BatchSummary {
        reports,
        passed,
        failed,
        mode,
    })
}

fn collect_directory_maps(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !meta.file_type().is_symlink() && meta.is_dir() {
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".lua") {
            continue;
        }
        entries.push(path);
    }
    entries.sort_by(|a, b| {
        let a_name = file_name_display(a);
        let b_name = file_name_display(b);
        a_name
            .to_ascii_lowercase()
            .cmp(&b_name.to_ascii_lowercase())
            .then_with(|| a_name.cmp(&b_name))
    });
    if entries.len() > MAX_MAPS {
        return Err(format!(
            "directory {} contains {} .lua maps (maximum catalog size is {MAX_MAPS})",
            dir.display(),
            entries.len()
        ));
    }
    Ok(entries)
}

fn detect_case_conflicts(paths: &[PathBuf]) -> BTreeMap<String, Vec<String>> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in paths {
        let name = file_name_display(path);
        groups
            .entry(name.to_ascii_lowercase())
            .or_default()
            .push(name);
    }
    groups
}

fn file_name_display(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn fail_report(path: &Path, mode: ValidationMode, reason: String) -> MapReport {
    MapReport {
        path: path.to_path_buf(),
        name: file_name_display(path),
        passed: false,
        mode,
        size_bytes: None,
        sha256: None,
        legacy_checksum: None,
        static_stats: None,
        sim_stats: None,
        error: Some(reason),
    }
}

fn validate_file_with_assets(
    path: &Path,
    assets: Option<&LoadedAssets>,
    dry_run_ticks: u32,
    objective: &str,
    seed: u32,
) -> MapReport {
    let mode = if assets.is_some() {
        ValidationMode::Full
    } else {
        ValidationMode::Static
    };
    let name = file_name_display(path);

    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return fail_report(path, mode, format!("cannot inspect file: {e}")),
    };
    if meta.file_type().is_symlink() {
        return fail_report(
            path,
            mode,
            "symlinks are not permitted for custom Skirmish maps".into(),
        );
    }
    if !meta.is_file() {
        return fail_report(path, mode, "target is not a regular file".into());
    }

    let Some(utf8_name) = path.file_name().and_then(|n| n.to_str()) else {
        return fail_report(path, mode, "map filename is not valid UTF-8".into());
    };
    if let Err(err) = openmt2001::skirmish_maps::check_name(utf8_name) {
        return fail_report(
            path,
            mode,
            format!("invalid map filename `{utf8_name}`: {err}"),
        );
    }

    if meta.len() > u64::from(MAX_SOURCE_LEN) {
        return fail_report(
            path,
            mode,
            format!(
                "file size {} bytes exceeds maximum map size limit of {MAX_SOURCE_LEN} bytes",
                meta.len()
            ),
        );
    }

    let bytes = match read_bounded(path) {
        Ok(bytes) => bytes,
        Err(err) => return fail_report(path, mode, err),
    };
    let size_bytes = bytes.len();
    let sha256 = sha256_hex(&bytes);
    let legacy_checksum = openmt2001::network::map_transfer::checksum(&bytes);

    let mut report = MapReport {
        path: path.to_path_buf(),
        name: name.clone(),
        passed: false,
        mode,
        size_bytes: Some(size_bytes),
        sha256: Some(sha256),
        legacy_checksum: Some(legacy_checksum),
        static_stats: None,
        sim_stats: None,
        error: None,
    };

    if bytes.first() == Some(&27) {
        report.error = Some("binary Lua chunks are not accepted; supply UTF-8 Lua 4.0 text".into());
        return report;
    }
    if bytes.contains(&0) {
        report.error = Some("map script contains embedded NUL bytes".into());
        return report;
    }
    if std::str::from_utf8(&bytes).is_err() {
        report.error = Some("map script is not valid UTF-8 text".into());
        return report;
    }

    if let Err(err) = check_lua4_syntax(utf8_name, &bytes) {
        report.error = Some(format!("Lua 4.0 syntax error: {err}"));
        return report;
    }

    let static_stats = match run_lua4_static_sandbox(utf8_name, &bytes) {
        Ok(stats) => stats,
        Err(err) => {
            report.error = Some(format!("Lua 4.0 sandbox check failed: {err}"));
            return report;
        }
    };
    report.static_stats = Some(static_stats);

    if let Some(loaded) = assets {
        match run_full_simulation_check(loaded, utf8_name, bytes, objective, seed, dry_run_ticks) {
            Ok(sim_stats) => {
                report.sim_stats = Some(sim_stats);
                report.passed = true;
            }
            Err(err) => {
                report.error = Some(format!("simulation validation failed: {err}"));
            }
        }
    } else {
        report.passed = true;
    }

    report
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("cannot open file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(u64::from(MAX_SOURCE_LEN) + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read file: {e}"))?;
    if bytes.len() > MAX_SOURCE_LEN as usize {
        return Err(format!(
            "file exceeds maximum map size limit of {MAX_SOURCE_LEN} bytes"
        ));
    }
    Ok(bytes)
}

/// Compile-only Lua 4.0 syntax check using the embedded buffer-only Lua 4.0 VM.
/// Wrapping in a function body parses every token and statement without running
/// runtime side effects.
fn check_lua4_syntax(name: &str, source: &[u8]) -> Result<(), String> {
    let mut wrapped = Vec::with_capacity(source.len() + 48);
    wrapped.extend_from_slice(b"function __openmt_syntax_check__()\n");
    wrapped.extend_from_slice(source);
    wrapped.extend_from_slice(b"\nend\n");
    let mut vm = Runtime::new()?;
    vm.execute(name, &wrapped, &mut |_, _| Ok(None))
}

/// The sandbox VM stops a map script that spends its event allowance
/// (`Runtime::event_budget`) or its memory allowance (`Runtime::memory_budget`)
/// and reports it as a failure. The report keeps only this much per-call detail
/// so a map that calls a stub in a loop cannot grow the validator either.
const MAX_RECORDED_INCLUDES: usize = 1024;
const MAX_RECORDED_BLOCKS: usize = 16_384;

const CB_ADD_BUILDING: u32 = 1;
const CB_ADD_BUSINESS: u32 = 2;
const CB_BUILD_RANDOM_CITY: u32 = 3;
const CB_RUN_SCRIPT: u32 = 4;
const CB_PLAY_SOUND: u32 = 5;
const CB_SET_OBJECTIVE: u32 = 6;

/// Execute the map script in an isolated Lua 4.0 VM with stubbed map callbacks
/// (zero filesystem, OS, or I/O libraries) to catch runtime errors and collect
/// static placement counts.
fn run_lua4_static_sandbox(name: &str, source: &[u8]) -> Result<StaticMapStats, String> {
    let mut vm = Runtime::new()?;
    vm.register_iterate()?;
    vm.register_coerced("AddBuilding", CB_ADD_BUILDING, "snnnnnsns")?;
    vm.register_coerced("AddBusiness", CB_ADD_BUSINESS, "ns")?;
    vm.register_coerced("C_BuildRandomCity", CB_BUILD_RANDOM_CITY, "")?;
    vm.register_coerced("C_RunScript", CB_RUN_SCRIPT, "s")?;
    vm.register_coerced("C_PlaySound", CB_PLAY_SOUND, "S")?;
    vm.register_coerced("SetObjective", CB_SET_OBJECTIVE, "nnN")?;

    let mut stats = StaticMapStats::default();
    let mut blocks = BTreeSet::new();
    let mut next_building_id = 0usize;

    vm.execute(name, source, &mut |id, args| match id {
        CB_ADD_BUILDING => {
            if let Some(Value::Bytes(raw)) = args.first()
                && let Ok(block_name) = std::str::from_utf8(raw)
                && !block_name.is_empty()
                && blocks.len() < MAX_RECORDED_BLOCKS
            {
                blocks.insert(block_name.to_ascii_uppercase());
            }
            stats.add_building_calls += 1;
            let assigned = next_building_id as f64;
            next_building_id += 1;
            Ok(Some(assigned))
        }
        CB_ADD_BUSINESS => {
            stats.add_business_calls += 1;
            Ok(None)
        }
        CB_BUILD_RANDOM_CITY => {
            stats.random_city_called = true;
            Ok(None)
        }
        CB_RUN_SCRIPT => {
            if let Some(Value::Bytes(raw)) = args.first() {
                let script = std::str::from_utf8(raw)
                    .map_err(|_| "C_RunScript path is not valid UTF-8".to_owned())?;
                if script.is_empty() || script.contains("..") {
                    return Err(format!("unsafe C_RunScript path `{script}`"));
                }
                if stats.included_scripts.len() < MAX_RECORDED_INCLUDES {
                    stats.included_scripts.push(script.to_owned());
                }
            }
            Ok(None)
        }
        CB_PLAY_SOUND | CB_SET_OBJECTIVE => Ok(None),
        other => Err(format!("unexpected callback id {other}")),
    })?;

    let warnings = vm.warnings();
    if warnings.count > 0 {
        let first = warnings
            .messages
            .first()
            .map(String::as_str)
            .unwrap_or("unknown Lua warning");
        return Err(format!(
            "Lua 4.0 runtime raised {} warning(s): {first}",
            warnings.count
        ));
    }

    stats.referenced_blocks = blocks.len();
    Ok(stats)
}

fn run_full_simulation_check(
    assets: &LoadedAssets,
    map_basename: &str,
    map_bytes: Vec<u8>,
    objective: &str,
    seed: u32,
    dry_run_ticks: u32,
) -> Result<SimMapStats, String> {
    let image = assets.image()?;
    let board = assets.styled_board(&image)?;
    let file = assets.build_file()?;
    let index = assets.archive_index()?;
    let staged = assets.stage_custom_skirmish(&image, objective, map_basename, map_bytes, 1, 1)?;
    let (process, dispatch) = start_process_runtime(assets, true)?;
    process.source_fresh_world().map_err(|e| e.to_string())?;

    let mut session = fresh_city::Session::initialize_connected_joined(
        assets.session_inputs(
            &image,
            &board,
            &file,
            &index,
            &staged.launch.directory,
            staged.launch.difficulty,
            staged.launch.participants[staged.local_slot]
                .token
                .ok_or("human participant token missing")?,
            &staged.launch.participants[staged.local_slot].name,
        )?,
        fresh_city::Policy {
            seed,
            auxiliary_prior_bytes: [0; 0x11c],
        },
        &staged,
        Some(&assets.style),
        process.clone(),
        Some(dispatch),
    )?;
    for task in &mut session.hooks.timers {
        task[12..16].copy_from_slice(&0f32.to_le_bytes());
    }
    session
        .chimney_smoke
        .bind_archive(&index, &assets.archive)?;

    let lua_warnings = session.scripts.runtime.warnings().count;
    let total_blocks = session.world.categories.len();
    let occupied_blocks = session
        .world
        .categories
        .iter()
        .filter(|cat| cat[0x15c..0x160] != [0; 4])
        .count();
    let active_buildings = openmt2001::building_pool::indexed(&session.world.buildings)
        .iter()
        .filter(|rec| rec[0x3f] != 0)
        .count();
    let active_businesses = session
        .world
        .ledgers
        .businesses
        .iter()
        .filter(|rec| rec[0x21c] != 0)
        .count();
    let starting_residents = session.world.ledgers.residents.active_count;
    let starting_cash = session
        .world
        .ledgers
        .players
        .first()
        .map_or(0.0, |p| p.cash);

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

    let step_result = (|| -> Result<u32, String> {
        host.begin_presentation(&session)?;
        host.set_running(true);
        match step_headless_ticks(&mut host, &mut session, &cmd_assets, dry_run_ticks, 40)? {
            StepOutcome::TicksReached { executed_ticks }
            | StepOutcome::ResultReached { executed_ticks } => Ok(executed_ticks),
        }
    })();

    drop(host);
    let _ = presenter.join();
    let executed_ticks = step_result?;

    let final_state_hash = state_hash(&session);

    Ok(SimMapStats {
        occupied_blocks,
        total_blocks,
        active_buildings,
        active_businesses,
        starting_residents,
        starting_cash,
        dry_run_ticks: executed_ticks,
        final_state_hash,
        lua_warnings,
    })
}

fn write_report(report: &MapReport, json: bool, out: &mut dyn Write) -> Result<(), String> {
    if json {
        write_report_json(report, out)
    } else {
        write_report_text(report, out)
    }
}

fn write_report_text(report: &MapReport, out: &mut dyn Write) -> Result<(), String> {
    let status = if report.passed { "PASS" } else { "FAIL" };
    write!(out, "{status} {}", report.name).map_err(|e| e.to_string())?;
    write!(out, " mode={}", report.mode.as_str()).map_err(|e| e.to_string())?;
    if let Some(size) = report.size_bytes {
        write!(out, " size={size}B").map_err(|e| e.to_string())?;
    }
    if let Some(sha) = &report.sha256 {
        write!(out, " sha256={sha}").map_err(|e| e.to_string())?;
    }
    if let Some(sum) = report.legacy_checksum {
        write!(out, " checksum={sum}").map_err(|e| e.to_string())?;
    }
    if let Some(sim) = &report.sim_stats {
        write!(
            out,
            " blocks={}/{} buildings={} businesses={} residents={} cash={:.0} ticks={} state={}",
            sim.occupied_blocks,
            sim.total_blocks,
            sim.active_buildings,
            sim.active_businesses,
            sim.starting_residents,
            sim.starting_cash,
            sim.dry_run_ticks,
            sim.final_state_hash
        )
        .map_err(|e| e.to_string())?;
        if sim.lua_warnings > 0 {
            write!(out, " warnings={}", sim.lua_warnings).map_err(|e| e.to_string())?;
        }
    } else if let Some(stat) = &report.static_stats {
        write!(
            out,
            " buildings={} businesses={} blocks={}",
            stat.add_building_calls, stat.add_business_calls, stat.referenced_blocks
        )
        .map_err(|e| e.to_string())?;
        if stat.random_city_called {
            write!(out, " random_city=true").map_err(|e| e.to_string())?;
        }
    }
    if let Some(err) = &report.error {
        write!(out, " reason=\"{}\"", err.escape_debug()).map_err(|e| e.to_string())?;
    }
    writeln!(out).map_err(|e| e.to_string())
}

fn write_report_json(report: &MapReport, out: &mut dyn Write) -> Result<(), String> {
    let status = if report.passed { "PASS" } else { "FAIL" };
    write!(
        out,
        "{{\"status\":\"{status}\",\"name\":\"{}\",\"mode\":\"{}\"",
        json_escape(&report.name),
        report.mode.as_str()
    )
    .map_err(|e| e.to_string())?;
    if let Some(size) = report.size_bytes {
        write!(out, ",\"size_bytes\":{size}").map_err(|e| e.to_string())?;
    }
    if let Some(sha) = &report.sha256 {
        write!(out, ",\"sha256\":\"{sha}\"").map_err(|e| e.to_string())?;
    }
    if let Some(sum) = report.legacy_checksum {
        write!(out, ",\"checksum\":{sum}").map_err(|e| e.to_string())?;
    }
    if let Some(stat) = &report.static_stats {
        write!(
            out,
            ",\"static\":{{\"add_building_calls\":{},\"add_business_calls\":{},\"referenced_blocks\":{},\"random_city_called\":{}}}",
            stat.add_building_calls,
            stat.add_business_calls,
            stat.referenced_blocks,
            stat.random_city_called
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(sim) = &report.sim_stats {
        write!(
            out,
            ",\"simulation\":{{\"occupied_blocks\":{},\"total_blocks\":{},\"active_buildings\":{},\"active_businesses\":{},\"starting_residents\":{},\"starting_cash\":{},\"dry_run_ticks\":{},\"state\":\"{}\",\"lua_warnings\":{}}}",
            sim.occupied_blocks,
            sim.total_blocks,
            sim.active_buildings,
            sim.active_businesses,
            sim.starting_residents,
            sim.starting_cash,
            sim.dry_run_ticks,
            sim.final_state_hash,
            sim.lua_warnings
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(err) = &report.error {
        write!(out, ",\"error\":\"{}\"", json_escape(err)).map_err(|e| e.to_string())?;
    }
    writeln!(out, "}}").map_err(|e| e.to_string())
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
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "openmt-validate-map-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(&path, bytes.as_ref()).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn parse(args: &[&str]) -> Result<CliAction, String> {
        parse_args_with_auto_discovery(args.iter().map(|s| (*s).to_owned()), false)
    }

    #[test]
    fn invocation_detection_and_help() {
        assert!(is_validate_map_invocation(Some("validate-map")));
        assert!(!is_validate_map_invocation(Some("bench")));
        assert!(!is_validate_map_invocation(Some("server")));
        assert!(!is_validate_map_invocation(None));
        assert_eq!(parse(&["validate-map", "--help"]).unwrap(), CliAction::Help);
        assert_eq!(parse(&["validate-map", "-h"]).unwrap(), CliAction::Help);
    }

    #[test]
    fn cli_parses_options_and_rejects_conflicts() {
        let CliAction::Run(opts) = parse(&[
            "validate-map",
            "custom_map.lua",
            "--static-only",
            "--ticks",
            "250",
            "--objective",
            "net1",
            "--seed",
            "0x2a",
            "--json",
        ])
        .unwrap() else {
            panic!("expected Run");
        };
        assert_eq!(opts.target, PathBuf::from("custom_map.lua"));
        assert_eq!(opts.data_paths, None);
        assert_eq!(opts.dry_run_ticks, 250);
        assert_eq!(opts.objective, "net1");
        assert_eq!(opts.seed, 42);
        assert!(opts.json);

        let CliAction::Run(day_opts) = parse(&["validate-map", "maps_dir", "--days", "1"]).unwrap()
        else {
            panic!("expected Run");
        };
        assert_eq!(day_opts.dry_run_ticks, TICKS_PER_DAY);

        assert!(parse(&["validate-map"]).is_err());
        assert!(parse(&["validate-map", "a.lua", "b.lua"]).is_err());
        assert!(parse(&["validate-map", "a.lua", "--ticks", "10", "--days", "1"]).is_err());
        assert!(parse(&["validate-map", "a.lua", "--days", "0"]).is_err());
        assert!(parse(&["validate-map", "a.lua", "--static-only", "--fixtures"]).is_err());
        assert!(parse(&["validate-map", "a.lua", "--unknown"]).is_err());
    }

    #[test]
    fn validates_minimal_valid_lua_map_statically() {
        let dir = TempDir::new("valid");
        let source = "\
-- Synthetic custom map for testing (no original game strings)
local b0 = AddBuilding(\"Cedar Plaza\", 0, 0, 2, 2, 3, \"ExampleTower\", 0, \"Standard\")
AddBusiness(b0, \"ExampleShop\")
local b1 = AddBuilding(\"Maple Square\", 1, 1, 1, 1, 2, \"ExampleHouse\", 1, \"Standard\")
";
        let path = dir.write("cedar_test.lua", source);
        let report = validate_file_static(&path);
        assert!(report.passed, "expected PASS, got {:?}", report.error);
        assert_eq!(report.mode, ValidationMode::Static);
        assert_eq!(report.size_bytes, Some(source.len()));
        assert_eq!(report.sha256, Some(sha256_hex(source.as_bytes())));
        assert_eq!(
            report.legacy_checksum,
            Some(openmt2001::network::map_transfer::checksum(
                source.as_bytes()
            ))
        );
        let stats = report.static_stats.unwrap();
        assert_eq!(stats.add_building_calls, 2);
        assert_eq!(stats.add_business_calls, 1);
        assert_eq!(stats.referenced_blocks, 2);
        assert!(!stats.random_city_called);
    }

    #[test]
    fn validates_empty_and_comment_only_map() {
        let dir = TempDir::new("empty");
        let empty = dir.write("blank_map.lua", "");
        let report = validate_file_static(&empty);
        assert!(report.passed, "{:?}", report.error);
        assert_eq!(report.size_bytes, Some(0));

        let comment = dir.write("comment_only.lua", "-- trailing comment without newline");
        let report2 = validate_file_static(&comment);
        assert!(report2.passed, "{:?}", report2.error);
    }

    #[test]
    fn rejects_lua_syntax_error_and_runtime_error() {
        let dir = TempDir::new("syntax");
        let bad_syntax = dir.write("broken_syntax.lua", "local broken = (\n");
        let report = validate_file_static(&bad_syntax);
        assert!(!report.passed);
        assert!(
            report
                .error
                .as_deref()
                .is_some_and(|e| e.contains("syntax error")),
            "{:?}",
            report.error
        );

        let bad_runtime = dir.write("broken_runtime.lua", "local x = nil + 1\n");
        let report2 = validate_file_static(&bad_runtime);
        assert!(!report2.passed);
        assert!(
            report2
                .error
                .as_deref()
                .is_some_and(|e| e.contains("sandbox check failed")),
            "{:?}",
            report2.error
        );
    }

    /// A runaway map must fail well inside this, never hang the validator.
    const RUNAWAY_LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

    fn assert_runaway_fails(report: &MapReport, started: std::time::Instant, needle: &str) {
        let elapsed = started.elapsed();
        assert!(!report.passed, "runaway map passed");
        let error = report.error.as_deref().unwrap_or_default();
        assert!(error.contains("sandbox check failed"), "{error}");
        assert!(error.contains(needle), "{error}");
        assert!(elapsed < RUNAWAY_LIMIT, "validation took {elapsed:?}");
    }

    #[test]
    fn rejects_infinite_loop_maps_quickly() {
        let dir = TempDir::new("runaway");
        for (index, source) in [
            "while 1 do end",
            "AddBuilding(\"Cedar Plaza\", 0, 0, 2, 2, 3, \"ExampleTower\", 0, \"Standard\")\nrepeat until nil\n",
            "for i=1,1e300 do end",
            "function spin() while 1 do end end\nspin()\n",
            "i=0 while 1 do i=i+1 end",
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.write(&format!("runaway_{index}.lua"), source);
            let started = std::time::Instant::now();
            let report = validate_file_static(&path);
            assert_runaway_fails(&report, started, "execution budget");
        }
    }

    #[test]
    fn rejects_loops_around_stub_calls_without_growing_the_report_without_bound() {
        let dir = TempDir::new("stub-loops");
        for (index, source) in [
            "while 1 do C_RunScript(\"again.lua\") end",
            "i=0 while 1 do i=i+1 AddBuilding(\"b\"..i, 0, 0, 1, 1, 1, \"Tower\", 0, \"Standard\") end",
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.write(&format!("stub_loop_{index}.lua"), source);
            let report = validate_file_static(&path);
            let error = report.error.as_deref().unwrap_or_default();
            assert!(!report.passed);
            assert!(error.contains("execution budget"), "{error}");
        }
    }

    #[test]
    fn rejects_runaway_memory_maps_without_hanging_or_exhausting_the_host() {
        let dir = TempDir::new("doubling");
        for (index, source) in [
            "s=\"x\" while 1 do s=s..s end",
            "s=\"x\" t={} i=0 while 1 do s=s..s i=i+1 t[i]=s end",
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.write(&format!("doubling_{index}.lua"), source);
            let started = std::time::Instant::now();
            let report = validate_file_static(&path);
            let error = report.error.as_deref().unwrap_or_default();
            assert!(!report.passed);
            assert!(error.contains("sandbox check failed"), "{error}");
            assert!(error.contains("budget"), "{error}");
            assert!(
                started.elapsed() < RUNAWAY_LIMIT * 5,
                "{:?}",
                started.elapsed()
            );
        }
    }

    #[test]
    fn ordinary_loops_in_a_map_still_validate_and_count() {
        let dir = TempDir::new("loops");
        let source = "\
-- 20 x 20 grid of houses, one shop each, plus repeated includes
for x=0,19 do
  for y=0,19 do
    local id = AddBuilding(\"Block \"..x..\"_\"..y, x, y, 1, 1, 1, \"ExampleHouse\", 0, \"Standard\")
    AddBusiness(id, \"ExampleShop\")
  end
end
for i=1,2000 do C_RunScript(\"shared.lua\") end
C_BuildRandomCity()
";
        let path = dir.write("grid.lua", source);
        let started = std::time::Instant::now();
        let report = validate_file_static(&path);
        assert!(report.passed, "{:?}", report.error);
        let stats = report.static_stats.unwrap();
        assert_eq!(stats.add_building_calls, 400);
        assert_eq!(stats.add_business_calls, 400);
        assert_eq!(stats.referenced_blocks, 400);
        assert!(stats.random_city_called);
        assert_eq!(stats.included_scripts.len(), MAX_RECORDED_INCLUDES);
        assert!(started.elapsed() < RUNAWAY_LIMIT * 5);
    }

    #[test]
    fn rejects_bad_filenames_binary_chunks_and_non_utf8() {
        let dir = TempDir::new("badnames");
        let wrong_ext = dir.write("not_lua.txt", "-- ok\n");
        let r1 = validate_file_static(&wrong_ext);
        assert!(!r1.passed);
        assert!(
            r1.error
                .as_deref()
                .unwrap()
                .contains("invalid map filename")
        );

        let reserved = dir.write("CON.lua", "-- ok\n");
        let r2 = validate_file_static(&reserved);
        assert!(!r2.passed);

        let intro = dir.write("intromap.lua", "-- excluded\n");
        let r3 = validate_file_static(&intro);
        assert!(!r3.passed);

        let binary = dir.write("compiled.lua", [27u8, b'L', b'u', b'a', b'Q']);
        let r4 = validate_file_static(&binary);
        assert!(!r4.passed);
        assert!(r4.error.as_deref().unwrap().contains("binary Lua chunks"));

        let invalid_utf8 = dir.write("non_utf8.lua", [0xffu8, 0xfe, 0x80]);
        let r5 = validate_file_static(&invalid_utf8);
        assert!(!r5.passed);
        assert!(r5.error.as_deref().unwrap().contains("UTF-8"));
    }

    #[test]
    fn rejects_oversized_map_file() {
        let dir = TempDir::new("oversized");
        let path = dir.write("too_big.lua", "");
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(u64::from(MAX_SOURCE_LEN) + 1)
            .unwrap();
        let report = validate_file_static(&path);
        assert!(!report.passed);
        assert!(
            report
                .error
                .as_deref()
                .is_some_and(|e| e.contains("exceeds maximum map size")),
            "{:?}",
            report.error
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_map_file() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("symlink");
        let real = dir.write("real_map.lua", "-- valid\n");
        let link = dir.0.join("linked_map.lua");
        symlink(&real, &link).unwrap();
        let report = validate_file_static(&link);
        assert!(!report.passed);
        assert!(
            report
                .error
                .as_deref()
                .is_some_and(|e| e.contains("symlinks are not permitted")),
            "{:?}",
            report.error
        );
    }

    #[test]
    fn directory_batch_reports_pass_and_fail_and_missing_path_errors() {
        let dir = TempDir::new("batch");
        dir.write("alpha.lua", "C_BuildRandomCity()\n");
        dir.write("beta.lua", "local broken = (\n");
        dir.write("README.txt", "ignored non-lua file\n");

        let opts = ValidateOptions {
            target: dir.0.clone(),
            data_paths: None,
            dry_run_ticks: DEFAULT_DRY_RUN_TICKS,
            objective: "net0".into(),
            seed: 0,
            json: false,
        };
        let mut out = Vec::new();
        let summary = validate_path(&opts, &mut out).unwrap();
        assert_eq!(summary.passed, 1);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.reports.len(), 2);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("PASS alpha.lua"), "{text}");
        assert!(text.contains("FAIL beta.lua"), "{text}");
        assert!(text.contains("Summary: 1 passed, 1 failed"), "{text}");

        // JSON mode emits valid-looking lines for each map.
        let mut json_out = Vec::new();
        let json_opts = ValidateOptions { json: true, ..opts };
        let summary_json = validate_path(&json_opts, &mut json_out).unwrap();
        assert_eq!(summary_json.passed, 1);
        assert_eq!(summary_json.failed, 1);
        let json_text = String::from_utf8(json_out).unwrap();
        assert!(json_text.contains("\"status\":\"PASS\""), "{json_text}");
        assert!(json_text.contains("\"status\":\"FAIL\""), "{json_text}");

        // Missing path returns a clear error.
        let missing_opts = ValidateOptions {
            target: dir.0.join("does_not_exist.lua"),
            ..json_opts
        };
        let mut sink = Vec::new();
        assert!(validate_path(&missing_opts, &mut sink).is_err());

        // Empty directory returns a clear error.
        let empty_dir = TempDir::new("empty_dir");
        let empty_opts = ValidateOptions {
            target: empty_dir.0.clone(),
            ..missing_opts
        };
        assert!(validate_path(&empty_opts, &mut sink).is_err());
    }

    #[test]
    #[ignore = "requires original game fixtures configured via OPENMT2001_FIXTURES"]
    fn full_simulation_dry_run_validates_synthetic_map_against_fixtures() {
        let paths = DataPaths::from_fixtures(None, None).unwrap();
        let dir = TempDir::new("full_sim");
        let map_path = dir.write("synthetic_empty_check.lua", "-- clean empty map\n");
        let opts = ValidateOptions {
            target: map_path,
            data_paths: Some(paths),
            dry_run_ticks: 50,
            objective: "net0".into(),
            seed: 0,
            json: false,
        };
        let mut out = Vec::new();
        let summary = run_with_large_stack(move || {
            let summary = validate_path(&opts, &mut out)?;
            let text = String::from_utf8(out).map_err(|e| e.to_string())?;
            Ok((summary, text))
        })
        .unwrap();
        assert_eq!(summary.0.passed, 1, "{}", summary.1);
        assert_eq!(summary.0.failed, 0, "{}", summary.1);
        assert_eq!(summary.0.mode, ValidationMode::Full);
        let sim = summary.0.reports[0].sim_stats.as_ref().unwrap();
        assert_eq!(sim.dry_run_ticks, 50);
        assert_eq!(sim.final_state_hash.len(), 16);
    }
}
