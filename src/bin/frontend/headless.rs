//! `game headless`: run a city with no window, renderer or audio.
//!
//! The `headless` binary (crates/headless) builds the same runner without the
//! native stack, so it needs no wgpu, winit or rodio (#99).
//!
//! The session starts the way the live session worker starts it
//! (`intro/scene_inputs.rs`): same process runtime, dispatch custody, styled
//! board and `live_host::Host::frame` boundary. Presentation sinks stay
//! detached. Auctions get a renderer stand-in that returns the live renderer's
//! transition values. Human input is replaced by a fixed policy, and the run
//! prints one JSON line per checkpoint so two runs can be diffed.
//!
//! `--host`/`--join` run one peer of a connected game the same way: the real
//! lobby worker and TCP transport, the windowed game's connected start
//! (`intro::connected_start`) and the same frame path (`connected.rs`).
use openmt2001::content_path::ContentPath as _;
use std::io::Write;
use std::path::{Path, PathBuf};

// Connected play needs the interface layer's connected start
// (`intro::connected_start`), so only `game headless` has it; the native-free
// `headless` package refuses --host/--join.
#[cfg(feature = "native")]
#[path = "headless/connected.rs"]
mod connected;
#[cfg(not(feature = "native"))]
#[path = "headless/connected_unavailable.rs"]
mod connected;
// `--actions FILE`: shared script format and production business edits.
#[path = "headless/actions.rs"]
mod actions;
#[path = "headless/auction_actions.rs"]
mod auction_actions;
#[path = "headless/autosave_profile.rs"]
mod autosave_profile;
#[path = "headless/business_actions.rs"]
mod business_actions;
#[path = "headless/card_actions.rs"]
mod card_actions;
#[cfg(feature = "native")]
#[path = "headless/connected_actions.rs"]
mod connected_actions;
#[path = "headless/construction_actions.rs"]
mod construction_actions;
#[cfg(test)]
#[path = "headless/full_day_tests.rs"]
mod full_day_tests;
#[path = "headless/incoming_offers.rs"]
mod incoming_offers;
#[path = "headless/property_actions.rs"]
mod property_actions;
#[path = "headless/save_output.rs"]
mod save_output;

const USAGE: &str = "\
usage: game headless (--scenario TOKEN | --save FILE) [options]
       headless (--scenario TOKEN | --save FILE) [options]
       headless server [options]
       headless validate-map <PATH_OR_DIR> [options]
       headless bench [options]
       game headless --host PORT --scenario NET [connected options] [options]
       game headless --join ADDRESS:PORT [options]

subcommands (headless binary):
  server [options]            run a headless dedicated multiplayer server
                              (`headless server --help` for server options)
  validate-map <PATH> [opts]  validate custom Skirmish .lua map(s)
                              (`headless validate-map --help` for options)
  bench [options]             run a repeatable deterministic simulation benchmark
                              (`headless bench --help` for options)

start (exactly one):
  --scenario TOKEN      fresh city, e.g. SCENARIO3, sandbox
  --save FILE           original v1.4 or V2 save
  --host PORT           host a connected game on TCP PORT with --scenario, a
                        multiplayer level directory or id (net0 is Daily
                        Profit); the lobby starts once every human is ready
  --join ADDRESS:PORT   join the connected game hosted there
  --skirmish LEVEL      offline Skirmish through the windowed game's start (a
                        multiplayer level directory or id, e.g. net1): the
                        human plus --ai N computers (1 to 5, default 1) on the
                        first free tokens. Takes --map, --target, --difficulty,
                        --character (0 to 9) and --seed; refuses --scenario,
                        --save, --host, --join and --players. Nothing
                        drives the human except --actions, --dialogs and
                        --auctions, so mostly the computers play

--host and --skirmish options:
  --ai N                computers: after the humans with --host (default 0,
                        at most 6 players in all); 1 to 5 with --skirmish
                        (default 1)
  --map NAME            map script listed in the multiplayer map picker under
                        scripts/MAPS (default empty.lua)
  --target N            objective target, within the level's objective range
                        (default: the objective's initial value)

connected options (--host only):
  --players N           humans, host included, to wait for (default 2)
  --password PW         (any connected peer) optional server password for the
                        salted SHA-256 join handshake
  --spectate            (--join only) connect as a read-only spectator and
                        sync from a live world snapshot
  --shared-dir DIR      (any connected peer) also write each hourly line's
                        shared tag bytes to DIR/<tick>-<tag>.bin
  --pace-ms N           (any connected peer) spend at least N wall ms per
                        frame (default 0: as fast as the CPU allows). The host
                        keeps its last 10 samples (2000 ticks), so peers that
                        drift further apart skip comparisons
  --quit-at TICK        (any connected peer) quit through Options > Quit > Yes
                        once Total reaches TICK; it ends with quit
  --starting-cash S:C   override slot S's initial balance with C (repeatable;
                        pass the same values to every peer for soak setup)
  --hold-result FILE    keep the process alive after its result until FILE
                        exists (transport still closes at normal elimination)
  --actions FILE        timed actions for the local human (local runs support
                        buy, offer, property-sell, price, stock, rent, sell, takeover, demolish, convert, build,
                        card, card-target and rights;
                        auction-leave, auction-bid and auction-pass can be mixed with city actions;
                        connected peers support all listed actions).
                        One `TICK ACTION ARGS...` per line: buy,
                        offer, build, price, stock, rent, sell, convert,
                        demolish, card, card-target, rights, chat, auction-leave (see headless/actions.rs). Each
                        goes through the windowed game's entry point for the
                        same clicks; a refused action prints a refusal line
`game headless --compare [--lost N]... HOST_LOG CLIENT_LOG...` checks connected outputs
hour by hour (tools/mp-soak runs a whole soak).
Lost peers are numbered from 0 (host); survivors must finish cleanly.
A connected peer prints one line per game hour with a digest of each shared
gameplay save tag, a line for every desync sample comparison the host makes,
and reports whether it reached its budget, returned to the menu after host
loss, or showed a result. A desync or failure exits with a nonzero status. Its tick
count must be a multiple of 200 (a sample tick) and defaults to one day.

original files (either --fixtures, or --assets/--scene-root/--executable):
  --fixtures            resolve files through OPENMT2001_FIXTURES
  --assets DIR          extracted installer (parameters/, Standard/)
  --scene-root DIR      directory holding archive.bin, archive.DIR
  --executable FILE     v1.4 mc.exe
  --scripts DIR         default: <executable dir>/scripts
  --language DIR        default: <executable dir>/../US/language/usa

run:
  --ticks N             logic ticks to advance (default 250; no limit with
                        --autosaves)
  --days N              advance N game days (15000 ticks each)
  --every N             report every N ticks (default: on each new hour)
  --fine-window T0,T1[,N]  also report from absolute Total tick T0 through T1
                        (inclusive), every N ticks (default 1; local runs only).
                        Frames are not split: a skipped window tick reports
                        once at the first tick reached at or after it
  --trace-ai T0,T1      trace AI draws, controller gates, stage choices, auction
                        guards/countdowns, commands, budgets and floor planning
                        to stderr at Total ticks T0 through T1 (inclusive; local)
  --difficulty 0|1|2    fresh city or --skirmish (default 1)
  --character N         fresh city or --skirmish: the human's token (default 4)
  --seed N              host RNG seed, decimal or 0x hex (default 0). A save
                        start uses it for the startup reseed the load runs on.
  --frame-ms N          host milliseconds per frame (default 40)
  --incoming-offer T,P,C,A  local fixture input: at Total T send rival P's
                        native property offer for category C and amount A
                        (repeatable; property must belong to the local human)
  --dialogs first|last|wait|stop   reply to modal dialogs (default last)
  --auctions pass|wait|stop   human auction turn (default pass)
  --write-save FILE     write a V2 save when the run ends (--save or --skirmish
                        starts; a fresh Skirmish has no camera records, so the
                        save carries zeroed cameras)
  --autosave-dir DIR    copy each midnight autosave to DIR/autosave-N.sav;
                        local runs always autosave to a disposable profile
  --autosaves N         stop after the Nth autosave (needs --autosave-dir)
  --checkpoint-saves DIR  --save and --skirmish starts: also write a V2 save at
                        every checkpoint to DIR/checkpoint-<tick>.sav
  --player-stats        also print a line after every digest line (start,
                        checkpoints, end) with each player's cash and sales
                        counters (comparison panel values; local runs only)
  --rng                 print the live RNG stream states, keyed by original
                        registry address, at the start, at each checkpoint,
                        at each autosave and at the end
";

/// 24 game hours of 625 logic ticks (the hour counter, clock timing word 2).
pub const TICKS_PER_DAY: u32 = 15_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogPolicy {
    Wait,
    First,
    Last,
    Stop,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuctionPolicy {
    Pass,
    Wait,
    Stop,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Scenario {
        token: String,
        difficulty: i32,
        character: usize,
        seed: u32,
    },
    Save {
        path: PathBuf,
        seed: u32,
    },
    /// Offline Skirmish with one human and `ai` computers: the launch the
    /// windowed game builds from its setup and roster screens.
    Skirmish {
        level: String,
        map: String,
        target: Option<u32>,
        difficulty: i32,
        character: usize,
        ai: usize,
        seed: u32,
    },
    /// Host a connected game. The lobby worker mints the seed, as the original.
    Host {
        port: u16,
        level: String,
        map: String,
        target: Option<u32>,
        difficulty: u8,
        character: usize,
        players: usize,
        ai: usize,
        password: Option<String>,
    },
    Join {
        address: std::net::SocketAddr,
        character: usize,
        password: Option<String>,
        spectate: bool,
    },
}
impl Start {
    pub fn connected(&self) -> bool {
        matches!(self, Self::Host { .. } | Self::Join { .. })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub installer: PathBuf,
    pub scene: PathBuf,
    pub executable: PathBuf,
    pub scripts: PathBuf,
    pub language: PathBuf,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub start: Start,
    pub paths: Paths,
    pub ticks: u32,
    pub every: Option<u32>,
    pub fine_window: Option<FineWindow>,
    pub trace_ai: Option<(u32, u32)>,
    pub frame_ms: i32,
    pub dialogs: DialogPolicy,
    incoming_offers: Vec<incoming_offers::Offer>,
    pub auctions: AuctionPolicy,
    pub write_save: Option<PathBuf>,
    pub autosave_dir: Option<PathBuf>,
    pub autosaves: Option<u32>,
    pub rng: bool,
    pub checkpoint_saves: Option<PathBuf>,
    /// Connected runs: write each hourly line's shared tag bytes to
    /// DIR/<tick>-<tag>.bin.
    pub shared_dir: Option<PathBuf>,
    /// Connected runs: minimum wall milliseconds per frame (0: no pacing).
    pub pace_ms: u32,
    /// Connected runs: quit through Options > Quit > Yes once Total reaches
    /// this tick.
    pub quit_at: Option<u32>,
    /// Identical per-slot starting balances on every connected peer.
    pub starting_cash: Vec<(usize, f32)>,
    /// Keep a completed result process alive until this file exists.
    pub hold_result: Option<PathBuf>,
    /// Timed actions for the local human (`--actions`).
    pub actions: Option<actions::Script>,
    /// One extra line per checkpoint with each player's sales counters.
    pub player_stats: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FineWindow {
    start: u32,
    end: u32,
    step: u32,
}

impl FineWindow {
    fn parse(text: &str) -> Result<Self, String> {
        let values = text
            .split(',')
            .map(number)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("--fine-window takes T0,T1[,N]: {error}"))?;
        let (start, end, step) = match *values.as_slice() {
            [start, end] => (start, end, 1),
            [start, end, step] => (start, end, step),
            _ => return Err("--fine-window takes T0,T1[,N]".into()),
        };
        if start > end {
            return Err("--fine-window requires T0 <= T1".into());
        }
        if step == 0 {
            return Err("--fine-window step N must be positive".into());
        }
        Ok(Self { start, end, step })
    }

    fn contains(self, tick: u32) -> bool {
        (self.start..=self.end).contains(&tick) && (tick - self.start).is_multiple_of(self.step)
    }

    /// Has a scheduled Total tick been crossed in (previous, tick]? Several
    /// missed samples in one frame coalesce into one report at the reached tick.
    fn crossed(self, previous: u32, tick: u32) -> bool {
        if previous >= tick {
            return false;
        }
        let first = self.start.max(previous + 1);
        let last = self.end.min(tick);
        if first > last {
            return false;
        }
        let remainder = (first - self.start) % self.step;
        remainder == 0 || self.step - remainder <= last - first
    }
}

impl Paths {
    fn derive(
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
    /// The private fixture manifest keeps the original install layout.
    fn from_fixtures(scripts: Option<PathBuf>, language: Option<PathBuf>) -> Result<Self, String> {
        let fixture = |name: &str| {
            openmt2001::fixtures::optional(name).ok_or(format!(
                "--fixtures: {name} is not configured (OPENMT2001_FIXTURES)"
            ))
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

fn number(text: &str) -> Result<u32, String> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => text.parse(),
    }
    .map_err(|_| format!("not a number: {text}"))
}

fn parse_trace_ai(text: &str) -> Result<(u32, u32), String> {
    let values = text
        .split(',')
        .map(number)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("--trace-ai takes T0,T1: {error}"))?;
    let [start, end] = *values.as_slice() else {
        return Err("--trace-ai takes T0,T1".into());
    };
    if start > end {
        return Err("--trace-ai requires T0 <= T1".into());
    }
    Ok((start, end))
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut args = args.into_iter();
        let mut scenario = None;
        let mut save = None;
        let mut fixtures = false;
        let (mut installer, mut scene, mut executable) = (None, None, None);
        let (mut scripts, mut language) = (None, None);
        let (mut difficulty, mut character, mut seed) = (1, 4, 0);
        let mut ticks = None;
        let mut days = None;
        let (mut host, mut join) = (None, None);
        let (mut players, mut ai, mut map, mut target) = (None, None, None, None);
        let mut password = None;
        let mut spectate = false;
        let mut seeded = false;
        let mut skirmish = None;
        let mut options = Self {
            start: Start::Save {
                path: PathBuf::new(),
                seed: 0,
            },
            paths: Paths {
                installer: PathBuf::new(),
                scene: PathBuf::new(),
                executable: PathBuf::new(),
                scripts: PathBuf::new(),
                language: PathBuf::new(),
            },
            ticks: 250,
            every: None,
            fine_window: None,
            trace_ai: None,
            frame_ms: 40,
            dialogs: DialogPolicy::Last,
            incoming_offers: Vec::new(),
            auctions: AuctionPolicy::Pass,
            write_save: None,
            autosave_dir: None,
            autosaves: None,
            rng: false,
            checkpoint_saves: None,
            shared_dir: None,
            pace_ms: 0,
            quit_at: None,
            starting_cash: Vec::new(),
            hold_result: None,
            actions: None,
            player_stats: false,
        };
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} requires a value"));
            match arg.as_str() {
                "--scenario" => scenario = Some(value()?),
                "--skirmish" => skirmish = Some(value()?),
                "--player-stats" => options.player_stats = true,
                "--save" => save = Some(PathBuf::from(value()?)),
                "--fixtures" => fixtures = true,
                "--assets" => installer = Some(PathBuf::from(value()?)),
                "--scene-root" => scene = Some(PathBuf::from(value()?)),
                "--executable" => executable = Some(PathBuf::from(value()?)),
                "--scripts" => scripts = Some(PathBuf::from(value()?)),
                "--language" => language = Some(PathBuf::from(value()?)),
                "--ticks" => ticks = Some(number(&value()?)?),
                "--every" => {
                    let every = number(&value()?)?;
                    if every == 0 {
                        return Err("--every must be positive".into());
                    }
                    options.every = Some(every);
                }
                "--fine-window" => options.fine_window = Some(FineWindow::parse(&value()?)?),
                "--trace-ai" => options.trace_ai = Some(parse_trace_ai(&value()?)?),
                "--difficulty" => {
                    difficulty = match value()?.as_str() {
                        "0" => 0,
                        "1" => 1,
                        "2" => 2,
                        other => return Err(format!("--difficulty must be 0, 1 or 2: {other}")),
                    }
                }
                "--character" => character = number(&value()?)? as usize,
                "--seed" => {
                    seed = number(&value()?)?;
                    seeded = true;
                }
                "--days" => {
                    let count = number(&value()?)?;
                    if count == 0 {
                        return Err("--days must be positive".into());
                    }
                    days = Some(count);
                }
                "--host" => {
                    host = Some(
                        value()?
                            .parse::<u16>()
                            .map_err(|_| "--host takes a TCP port")?,
                    )
                }
                "--join" => {
                    join = Some(
                        value()?
                            .parse::<std::net::SocketAddr>()
                            .map_err(|_| "--join takes an IP ADDRESS:PORT")?,
                    )
                }
                "--players" => players = Some(number(&value()?)? as usize),
                "--password" => password = Some(value()?),
                "--spectate" => spectate = true,
                "--ai" => ai = Some(number(&value()?)? as usize),
                "--map" => map = Some(value()?),
                "--shared-dir" => options.shared_dir = Some(PathBuf::from(value()?)),
                "--pace-ms" => options.pace_ms = number(&value()?)?,
                "--quit-at" => options.quit_at = Some(number(&value()?)?),
                "--hold-result" => options.hold_result = Some(PathBuf::from(value()?)),
                "--starting-cash" => {
                    let text = value()?;
                    let (slot, cash) = text
                        .split_once(':')
                        .ok_or("--starting-cash takes SLOT:AMOUNT")?;
                    let slot: usize = slot.parse().map_err(|_| "invalid starting cash slot")?;
                    let cash: f32 = cash.parse().map_err(|_| "invalid starting cash amount")?;
                    if slot >= 6 || !cash.is_finite() {
                        return Err("starting cash needs slot 0 to 5 and a finite amount".into());
                    }
                    options.starting_cash.push((slot, cash));
                }
                "--actions" => {
                    let path = PathBuf::from(value()?);
                    let text = std::fs::read_to_string(&path)
                        .map_err(|e| format!("--actions {}: {e}", path.display()))?;
                    options.actions = Some(
                        actions::Script::parse(&text)
                            .map_err(|e| format!("--actions {}: {e}", path.display()))?,
                    );
                }
                "--target" => target = Some(number(&value()?)?),
                "--frame-ms" => {
                    options.frame_ms = i32::try_from(number(&value()?)?)
                        .ok()
                        .filter(|&ms| ms > 0)
                        .ok_or("--frame-ms must be a positive number")?
                }
                "--incoming-offer" => options
                    .incoming_offers
                    .push(incoming_offers::Offer::parse(&value()?)?),
                "--dialogs" => {
                    options.dialogs = match value()?.as_str() {
                        "first" => DialogPolicy::First,
                        "last" => DialogPolicy::Last,
                        "stop" => DialogPolicy::Stop,
                        "wait" => DialogPolicy::Wait,
                        other => {
                            return Err(format!(
                                "--dialogs must be first, last, wait or stop: {other}"
                            ));
                        }
                    }
                }
                "--auctions" => {
                    options.auctions = match value()?.as_str() {
                        "pass" => AuctionPolicy::Pass,
                        "wait" => AuctionPolicy::Wait,
                        "stop" => AuctionPolicy::Stop,
                        other => {
                            return Err(format!("--auctions must be pass, wait or stop: {other}"));
                        }
                    }
                }
                "--write-save" => options.write_save = Some(PathBuf::from(value()?)),
                "--rng" => options.rng = true,
                "--checkpoint-saves" => options.checkpoint_saves = Some(PathBuf::from(value()?)),
                "--autosave-dir" => options.autosave_dir = Some(PathBuf::from(value()?)),
                "--autosaves" => {
                    let count = number(&value()?)?;
                    if count == 0 {
                        return Err("--autosaves must be positive".into());
                    }
                    options.autosaves = Some(count);
                }
                "--help" | "-h" => return Err(USAGE.into()),
                other => return Err(format!("unknown option {other}\n{USAGE}")),
            }
        }
        if spectate && join.is_none() {
            return Err("--spectate needs --join".into());
        }
        if password.is_some() && host.is_none() && join.is_none() {
            return Err("--password needs --host or --join".into());
        }
        if let Some(level) = skirmish {
            if scenario.is_some() || save.is_some() || host.is_some() || join.is_some() {
                return Err(
                    "--skirmish is a start of its own: give no --scenario, --save, --host or --join"
                        .into(),
                );
            }
            if players.is_some() {
                return Err("--skirmish has one human; --players needs --host".into());
            }
            let ai = ai.unwrap_or(1);
            if !(1..=5).contains(&ai) {
                return Err("--skirmish needs --ai 1 to 5".into());
            }
            if character >= 10 {
                return Err("--character must be 0 to 9".into());
            }
            options.start = Start::Skirmish {
                level,
                map: map.take().unwrap_or_else(|| "empty.lua".into()),
                target,
                difficulty,
                character,
                ai,
                seed,
            };
        }
        let skirmish_start = matches!(options.start, Start::Skirmish { .. });
        let host_only = !skirmish_start
            && (players.is_some() || ai.is_some() || map.is_some() || target.is_some());
        options.start = match (scenario, save, host, join) {
            _ if skirmish_start => options.start.clone(),
            (Some(token), None, None, None) if !host_only => Start::Scenario {
                token,
                difficulty,
                character,
                seed,
            },
            (None, Some(path), None, None) if !host_only => Start::Save { path, seed },
            (Some(level), None, Some(port), None) => {
                let (players, ai) = (players.unwrap_or(2), ai.unwrap_or(0));
                if !(2..=6).contains(&players) || players + ai > 6 {
                    return Err(
                        "--players must be 2 to 6, and --players plus --ai at most 6".into(),
                    );
                }
                Start::Host {
                    port,
                    level,
                    map: map.unwrap_or_else(|| "empty.lua".into()),
                    target,
                    difficulty: difficulty as u8,
                    character,
                    players,
                    ai,
                    password,
                }
            }
            (None, None, None, Some(address)) if !host_only => Start::Join {
                address,
                character,
                password,
                spectate,
            },
            (_, _, None, None) => {
                return Err(format!("give exactly one of --scenario or --save\n{USAGE}"));
            }
            _ => {
                return Err(format!(
                    "--host needs --scenario; --join takes no start or lobby options; \
                     --players, --ai, --map and --target need --host\n{USAGE}"
                ));
            }
        };
        let connected = options.start.connected();
        if days.is_some() && ticks.is_some() {
            return Err("give at most one of --ticks and --days".into());
        }
        let ticks = match days {
            Some(days) => Some(
                days.checked_mul(TICKS_PER_DAY)
                    .ok_or("--days is too large")?,
            ),
            None => ticks,
        };
        // A run that stops at autosaves has no tick budget unless one is given.
        options.ticks = ticks.unwrap_or(if options.autosaves.is_some() {
            u32::MAX
        } else if connected {
            TICKS_PER_DAY
        } else {
            250
        });
        if (options.shared_dir.is_some()
            || options.pace_ms != 0
            || options.quit_at.is_some()
            || !options.starting_cash.is_empty()
            || options.hold_result.is_some())
            && !connected
        {
            return Err("--shared-dir, --pace-ms, --quit-at, --starting-cash and --hold-result need --host or --join".into());
        }
        if connected && !options.incoming_offers.is_empty() {
            return Err("--incoming-offer needs a local start".into());
        }
        if !connected && let Some(script) = &options.actions {
            business_actions::validate_local(script)?;
        }
        if connected {
            if options.trace_ai.is_some() {
                return Err("--trace-ai needs a local start; not --host or --join".into());
            }
            if options.fine_window.is_some() {
                return Err("--fine-window needs a local start; not --host or --join".into());
            }
            if seeded {
                return Err("--seed: the host's lobby chooses a connected game's seed".into());
            }
            if options.ticks == 0 || !options.ticks.is_multiple_of(200) {
                // Both peers end on a sample tick, so the host compares the
                // client's last sample before either stops.
                return Err("a connected run's --ticks must be a positive multiple of 200".into());
            }
        }
        // A fresh Skirmish can also be saved: it has no camera records, so its
        // saves carry zeroed cameras (only input moves a camera).
        let save_start = matches!(options.start, Start::Save { .. } | Start::Skirmish { .. });
        if connected
            && (options.write_save.is_some()
                || options.autosave_dir.is_some()
                || options.checkpoint_saves.is_some()
                || options.rng)
        {
            return Err("a connected game never saves; --rng needs a local start".into());
        }
        if connected && options.player_stats {
            return Err("--player-stats needs a local start; not --host or --join".into());
        }
        if options.write_save.is_some() && !save_start {
            // A fresh scenario has no camera records to save and no camera
            // owner runs headless; a fresh Skirmish saves zeroed cameras.
            return Err("--write-save needs a run started with --save or --skirmish".into());
        }
        if options.checkpoint_saves.is_some() && !save_start {
            return Err("--checkpoint-saves needs a run started with --save or --skirmish".into());
        }
        if options.autosaves.is_some() && options.autosave_dir.is_none() {
            return Err("--autosaves needs --autosave-dir".into());
        }
        options.paths = match (fixtures, installer, scene, executable) {
            (true, None, None, None) => Paths::from_fixtures(scripts, language)?,
            (false, Some(installer), Some(scene), Some(executable)) => {
                Paths::derive(installer, scene, executable, scripts, language)?
            }
            _ => {
                return Err(format!(
                    "give --fixtures, or all of --assets, --scene-root and --executable\n{USAGE}"
                ));
            }
        };
        Ok(options)
    }
}

/// Why a run ended. Everything except `Ticks` stops before the tick budget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Ticks,
    /// The original result modal (48b490) opened; `context` is the winner slot.
    Result {
        context: u32,
    },
    Dialog {
        callback: u32,
    },
    Auction,
    /// The requested number of midnight autosaves was written.
    Autosaves {
        count: u32,
    },
    /// The logic clock did not move for `frames` consecutive frames.
    Stalled {
        frames: u32,
    },
    /// A connected peer left through Options (`--quit-at`) or lobby removal.
    Quit,
    /// A connected client played its granted ticks after losing its host,
    /// then the live Host stopped its city and returned to the main menu.
    Menu,
    /// A connected run reached its end, but the host reported `count`
    /// desync differences on the way.
    Desync {
        count: u64,
    },
    Failure(String),
}

/// Category bytes +0c..+8c: the 32 building-ID cells the saver fills from
/// the live membership list (0x447cc0). The simulation follows the list
/// through building +44 and never reads them, so a save written mid-run must
/// not change the digest.
const CATEGORY_SAVED_IDS: std::ops::Range<usize> = 0x0c..0x8c;
/// Building +170: the registered model object. Its value is a host handle
/// that a load hands out again in slot order; only its presence is state.
const BUILDING_MODEL: std::ops::Range<usize> = 0x170..0x174;

fn hash_category(hash: &mut sha2::Sha256, row: &[u8; 0x17c]) {
    use sha2::Digest;
    hash.update(&row[..CATEGORY_SAVED_IDS.start]);
    hash.update(&row[CATEGORY_SAVED_IDS.end..]);
}

fn hash_building(hash: &mut sha2::Sha256, record: &[u8; 0x394]) {
    use sha2::Digest;
    hash.update(&record[..BUILDING_MODEL.start]);
    hash.update([u8::from(record[BUILDING_MODEL] != [0; 4])]);
    hash.update(&record[BUILDING_MODEL.end..]);
}

/// Checkpoint digest. Reading it never mutates the session.
pub fn digest(session: &crate::fresh_city::Session<'_>) -> String {
    use sha2::Digest;
    let world = &session.world;
    let clock = &world.clock;
    let mut hash = sha2::Sha256::new();
    for word in clock.timing.iter().chain(clock.calendar.iter()) {
        hash.update(word.to_le_bytes());
    }
    for row in &world.categories {
        hash_category(&mut hash, row);
    }
    for record in &world.buildings {
        hash_building(&mut hash, record);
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
    let state: String = hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let cash: Vec<String> = world
        .ledgers
        .players
        .iter()
        .map(|p| format!("{}", p.cash))
        .collect();
    let owners: String = world
        .categories
        .iter()
        .map(|row| char::from_digit(u32::from(row[5]), 36).unwrap_or('?'))
        .collect();
    format!(
        "{{\"tick\":{},\"year\":{},\"day\":{},\"hour\":{},\"cash\":[{}],\"residents\":{},\"buildings\":{},\"owners\":\"{owners}\",\"reached\":{:?},\"state\":\"{state}\"}}",
        clock.timing[0],
        1930 + clock.calendar[2] * 10 + clock.calendar[1],
        clock.calendar[4],
        clock.hour(),
        cash.join(","),
        residents.active_count,
        world.buildings.len(),
        world.objective.reached,
    )
}

/// Each player's cash and sales counters as the comparison panel reads them:
/// `sold` is the sales count (record +1b4), `native` the word at record +14c
/// and `quantity` the +1ac/+1a8 total.
pub fn player_stats(session: &crate::fresh_city::Session<'_>) -> String {
    let word = |bytes: &[u8], at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let rows: Vec<String> = session
        .world
        .ledgers
        .players
        .iter()
        .zip(&session.roster.manager.players)
        .map(|(account, player)| {
            let bytes = &player.bytes;
            format!(
                "{{\"cash\":{},\"sold\":{},\"native\":{},\"quantity\":{}}}",
                account.cash,
                account.retail_counters[1],
                word(bytes, 0x14c),
                account.retail_counters[0].wrapping_add(account.housing_counter)
            )
        })
        .collect();
    format!(
        "{{\"tick\":{},\"players\":[{}]}}",
        session.world.clock.timing[0],
        rows.join(",")
    )
}

/// Live RNG stream states keyed by the original registry node that owns them
/// (`0x93c818` is the registry's master stream).
pub fn rng_report(session: &crate::fresh_city::Session<'_>, tick: u32) -> String {
    let creation = &session.world.creation;
    let streams = [
        (0x93c818, session.random_registry.process[0]),
        (0x560a08, session.build_random_state),
        (0x68c028, session.particle_random_state),
        (0x6ae190, creation.preference_rng),
        (0x6fc8a8, creation.initialization_rng.movement),
        (0x6fc8c0, creation.identity_rng),
        (0x6fcd40, creation.initialization_rng.constructor),
        (0x7a4190, creation.initialization_rng.objective),
        (0x8b06e8, session.credit_random_state),
        (0x93aee8, session.script_random_state),
        (0x940cf8, session.demolition_effects.random),
    ];
    let fields: Vec<String> = streams
        .iter()
        .map(|(node, state)| format!("\"{node:#x}\":{state}"))
        .collect();
    format!("{{\"tick\":{tick},\"rng\":{{{}}}}}", fields.join(","))
}

/// Stand-in for the auction renderer thread (the game's `auction_bridge::View`). It keeps
/// the scene/transition state machine so the session sees the values the live
/// renderer returns, and drains actor events without drawing them.
pub(crate) fn auction_stand_in(
    requests: std::sync::mpsc::Receiver<openmt2001::render_requests::auction::Request>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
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
                    // The live UI passes 0 for the city view (3 for strategic).
                    Ok(0)
                }
                Operation::Prepare { .. } => {
                    Err("Auction renderer already owns an active scene".into())
                }
                Operation::Activate if !prepared => Err("Auction scene was not prepared".into()),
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
}

/// A multiplayer level chosen by directory or id, with the objective target a
/// start on it uses. `option` names the command line option in errors.
pub(crate) struct LevelChoice {
    pub catalog: openmt2001::level_catalog::Catalog,
    pub id: u32,
    pub directory: String,
    /// The directory's spelling under the scripts folder.
    pub on_disk: String,
    pub objective_kind: i32,
    pub target: u32,
}

/// Select the multiplayer level `level` (directory or id) and its objective
/// target: the level's default objective, whose number `target` may change
/// within the setup screen's range for that objective.
pub(crate) fn choose_level(
    image: &openmt2001::pe::PeImage<'_>,
    scripts: &Path,
    option: &str,
    level: &str,
    target: Option<u32>,
) -> Result<LevelChoice, String> {
    let catalog = crate::campaign_store::load_catalog(image, scripts)?;
    let id = number(level).ok();
    let selected = catalog
        .levels
        .iter()
        .filter(|l| !l.single_player() && (300000..=300006).contains(&l.id()))
        .find(|l| Some(l.id()) == id || l.directory().eq_ignore_ascii_case(level.as_bytes()))
        .ok_or(format!("{option} {level}: not a multiplayer level"))?;
    let directory = std::str::from_utf8(selected.directory())
        .map_err(|_| "level directory is not UTF-8")?
        .to_owned();
    let id = selected.id();
    let hub = crate::campaign_store::original_path(scripts, &format!("{directory}/hub.lua"))?
        .ok_or(format!("{directory}/hub.lua is missing"))?;
    let on_disk = hub
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .ok_or("level directory is not text")?
        .to_owned();
    let hub = std::fs::read(&hub).map_err(|e| format!("{}: {e}", hub.display()))?;
    let kind =
        openmt2001::level_script::objective_selection::evaluate_setup(image, selected, &hub)?.kind;
    let options = openmt2001::skirmish::Options::from_pe(image)?;
    let rule = options
        .rules()
        .iter()
        .find(|r| r.kind == kind)
        .ok_or("level objective has no setup option")?;
    let target = match target {
        Some(t) if !(rule.minimum..=rule.maximum).contains(&t) => {
            return Err(format!(
                "--target must be {} to {} for this objective",
                rule.minimum, rule.maximum
            ));
        }
        Some(t) => t,
        None => rule.initial.clamp(rule.minimum, rule.maximum),
    };
    Ok(LevelChoice {
        catalog,
        id,
        directory,
        on_disk,
        objective_kind: kind,
        target,
    })
}

/// The windowed game's Skirmish start without its screens: the selected
/// multiplayer level, the default objective of that level (`--target` may
/// change its number), `ai` computers on the first unused tokens in slot
/// order, and every participant's retained difficulty word 0, as the roster
/// screen leaves them. Returns the catalog, the launch and the script
/// directory's spelling on disk. Every refusal is a bad command line, so a
/// caller can check it before the run starts.
fn skirmish_launch(
    image: &openmt2001::pe::PeImage<'_>,
    scripts: &Path,
    names: &[Vec<u8>; 10],
    (level, map, target, difficulty, character, ai): (&str, &str, Option<u32>, i32, usize, usize),
) -> Result<
    (
        openmt2001::level_catalog::Catalog,
        crate::fresh_city::SkirmishLaunch,
        String,
    ),
    String,
> {
    use openmt2001::skirmish::roster::{Kind, Participant};
    let choice = choose_level(image, scripts, "--skirmish", level, target)?;
    // The map must be one the multiplayer picker lists, as the setup screen
    // offers only those.
    openmt2001::skirmish_maps::Catalog::discover_for(scripts, image.release())
        .and_then(|maps| maps.resolve_launch(scripts, map))
        .map_err(|e| format!("--map {map}: {e}"))?;
    let (catalog, directory, on_disk, kind, target) = (
        choice.catalog,
        choice.directory,
        choice.on_disk,
        choice.objective_kind,
        choice.target,
    );
    let selected_id = choice.id;
    if character >= 10 {
        return Err("--character must be 0 to 9".into());
    }
    let mut participants = vec![Participant {
        kind: Kind::Human,
        token: Some(character),
        name: b"Headless".to_vec(),
        ready: true,
        difficulty: 0,
    }];
    for _ in 0..ai {
        let token = (0..10)
            .find(|t| !participants.iter().any(|p| p.token == Some(*t)))
            .ok_or("no unused participant token")?;
        participants.push(Participant {
            kind: Kind::Ai,
            token: Some(token),
            name: names[token].clone(),
            ready: true,
            difficulty: 0,
        });
    }
    let launch = crate::fresh_city::SkirmishLaunch {
        level_id: selected_id,
        directory,
        map: map.into(),
        objective_kind: kind,
        target: target as f32,
        difficulty,
        participants,
    };
    launch.validate()?;
    Ok((catalog, launch, on_disk))
}

/// Borrowed asset tables shared by both start routes.
struct Tables<'a, 'data> {
    files: &'data Files,
    image: &'a openmt2001::pe::PeImage<'data>,
    board: &'a openmt2001::board::Board,
    file: &'a openmt2001::build_file::BuildFile<'data>,
    index: &'a openmt2001::archive::ArchiveIndex,
    paths: &'a Paths,
    names: &'a [Vec<u8>; 10],
}
impl<'a, 'data> Tables<'a, 'data> {
    fn inputs(
        &self,
        scenario: &'a str,
        difficulty: i32,
        selected_character: usize,
        profile_name: &'a [u8],
    ) -> Result<crate::fresh_city::Inputs<'a, 'data>, String> {
        self.inputs_for(scenario, difficulty, selected_character, profile_name)
    }
    /// The same tables for a scenario and profile name that outlive only this call's caller.
    fn inputs_for<'s>(
        &self,
        scenario: &'s str,
        difficulty: i32,
        selected_character: usize,
        profile_name: &'s [u8],
    ) -> Result<crate::fresh_city::Inputs<'s, 'data>, String>
    where
        'a: 's,
    {
        let (image, index, archive) = (self.image, self.index, &self.files.archive[..]);
        Ok(crate::fresh_city::Inputs {
            tree_locators: Some(openmt2001::trees::ambient_locators(image, index, archive)?),
            image,
            board: self.board,
            file: self.file,
            people: openmt2001::people::PeopleModels::load(image, index, archive)?,
            vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                image, index, archive,
            )?,
            transport_models: openmt2001::traffic::models::Models::from_original(
                image, index, archive,
            )?,
            road_routes: std::fs::read(
                self.paths
                    .installer
                    .content_join("Standard/route_smalltable.bin"),
            )
            .map_err(|e| format!("road route table: {e}"))?,
            scripts: &self.paths.scripts,
            parameters: &self.files.parameters,
            era_styles: crate::fresh_city::load_era_styles(
                &self.paths.installer.content_join("parameters"),
            )?,
            timetable: &self.files.timetable,
            scenario,
            difficulty,
            selected_character,
            profile_name,
            character_names: self.names,
        })
    }
}

struct Files {
    executable: Vec<u8>,
    archive: Vec<u8>,
    directory: Vec<u8>,
    build_file: Vec<u8>,
    parameters: String,
    timetable: String,
}
impl Files {
    fn load(paths: &Paths) -> Result<Self, String> {
        let read =
            |path: PathBuf| std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
        let text = |path: PathBuf| {
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        Ok(Self {
            executable: read(paths.executable.clone())?,
            archive: read(paths.scene.content_join("archive.bin"))?,
            directory: read(paths.scene.content_join("archive.DIR"))?,
            build_file: read(paths.scene.content_join("BuildEditorModels/BuildFile.dat"))?,
            parameters: text(paths.installer.content_join("parameters/parameter.prm"))?,
            timetable: text(paths.installer.content_join("parameters/timetable.prm"))?,
        })
    }
}

/// Run one headless city and write JSON lines to `out`.
pub fn run(options: &Options, out: &mut dyn Write) -> Result<End, String> {
    run_with_report(out, |out, elapsed_ticks| {
        run_city(options, out, elapsed_ticks)
    })
}

fn run_with_report(
    out: &mut dyn Write,
    runner: impl FnOnce(&mut dyn Write, &mut u32) -> Result<End, String>,
) -> Result<End, String> {
    let capabilities = openmt2001::executable::notice::Report::default();
    let _scope = capabilities.enter();
    let mut elapsed_ticks = 0;
    let result = runner(out, &mut elapsed_ticks);
    // Probes can add notices during frames, saving and teardown. Finalize
    // only after all of those, keeping the end record last even on failure.
    capabilities.write_json(out)?;
    match &result {
        Ok(end) => end_line(out, end, elapsed_ticks)?,
        Err(error) => end_line(out, &End::Failure(error.clone()), elapsed_ticks)?,
    }
    result
}
fn run_city(
    options: &Options,
    out: &mut dyn Write,
    elapsed_ticks: &mut u32,
) -> Result<End, String> {
    let paths = &options.paths;
    openmt2001::durable_write::source_paths::protect(&[
        paths.installer.clone(),
        paths.scene.clone(),
        paths.executable.clone(),
        paths.scripts.clone(),
        paths.language.clone(),
    ])
    .map_err(|e| e.to_string())?;
    let files = Files::load(paths)?;
    let game_data = std::sync::Arc::new(openmt2001::executable::game_data::extract(
        &openmt2001::pe::PeImage::parse(&files.executable)?.with_source_language(
            &openmt2001::packed_language::PackedLanguage::load(
                &paths.language.content_join("tycoon"),
            )?,
        ),
        openmt2001::executable::notice::Report::current(),
    )?);
    let image = openmt2001::pe::PeImage::with_game_data(&files.executable, &game_data)?;
    // The default board, as the game's block_sidewalk_labels::load_style.
    let style = openmt2001::board_style::Style::load(
        &image,
        &openmt2001::board_style::board_directory(
            &paths.installer,
            openmt2001::board_style::DEFAULT_BOARD,
        ),
    )?;
    let mut board = openmt2001::board::Board::from_v14(&image)?;
    style.apply_board(&mut board)?;
    let file = openmt2001::build_file::BuildFile::parse(&files.build_file)?;
    let index =
        openmt2001::archive::ArchiveIndex::parse(&files.directory, files.archive.len() as u64)
            .map_err(|e| e.to_string())?;
    let _ = openmt2001::city_light_locators::optional(&index, &files.archive);
    let _ = openmt2001::city_light_locators::landing(&index, &files.archive);
    let names = crate::fresh_city::character_names(&image, &paths.language)?;
    let compatibility = crate::compatibility::Mode::default();
    let (process, mut activity) =
        crate::live_host::process_runtime::startup_from_data(&game_data, "")?;
    let custody =
        crate::process_dispatch::DispatchCustody::startup(activity.take_frontend_startup()?.pause)?;
    // A connected start first runs the lobby and validates the staged content
    // with every peer, as the windowed game does before its session worker.
    let connected_inputs = match options.start.connected() {
        true => Some(connected::inputs(
            paths,
            process.clone(),
            game_data.clone(),
        )?),
        false => None,
    };
    let (mut connected_start, mut peer) = (None, None);
    if let Some(inputs) = &connected_inputs {
        let Some((request, local)) = connected::lobby(&options.start, &image, paths, &names)?
        else {
            return Ok(End::Quit);
        };
        connected_start = Some(connected::stage(inputs, request)?);
        peer = Some(local);
    }
    process
        .world_controller_reset4c2b80()
        .map_err(|e| e.to_string())?;
    let fresh = !matches!(options.start, Start::Save { .. });
    let (dispatch, _timing) = custody.prepare_start(fresh)?;
    let tables = Tables {
        files: &files,
        image: &image,
        board: &board,
        file: &file,
        index: &index,
        paths,
        names: &names,
    };
    let mut host = crate::live_host::Host::new([0., 20., 0.]);
    let mut session;
    let mut saved_auction = None;
    let mut restored_presentation = Vec::new();
    match &options.start {
        Start::Scenario {
            token,
            difficulty,
            character,
            seed,
        } => {
            process.source_fresh_world().map_err(|e| e.to_string())?;
            // No profile: progress starts reset with the first level unlocked,
            // and nothing is written back.
            session = crate::fresh_city::Session::initialize_joined(
                tables.inputs(token, *difficulty, *character, b"Headless")?,
                crate::fresh_city::Policy {
                    seed: *seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                None,
                None,
                false,
                Some(&style),
                compatibility,
                None,
                Some(process.clone()),
                Some(dispatch),
            )?;
            // Fresh completion: the live worker zeroes the task accumulators
            // after synchronizing its frame timer.
            for task in &mut session.hooks.timers {
                task[12..16].copy_from_slice(&0f32.to_le_bytes());
            }
        }
        Start::Skirmish {
            level,
            map,
            target,
            difficulty,
            character,
            ai,
            seed,
        } => {
            process.source_fresh_world().map_err(|e| e.to_string())?;
            let (catalog, launch, directory) = skirmish_launch(
                &image,
                &paths.scripts,
                &names,
                (level, map, *target, *difficulty, *character, *ai),
            )?;
            eprintln!(
                "skirmish: {} map {} objective {} target {} difficulty {} players {}",
                launch.directory,
                launch.map,
                launch.objective_kind,
                launch.target,
                launch.difficulty,
                launch
                    .participants
                    .iter()
                    .map(|p| format!(
                        "{}(token {})",
                        String::from_utf8_lossy(&p.name),
                        p.token.unwrap_or(99)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let profile_name = launch.participants[0].name.clone();
            let selected = launch.participants[0].token.ok_or("human token missing")?;
            let skirmish_difficulty = launch.difficulty;
            session = crate::fresh_city::Session::initialize_joined(
                tables.inputs_for(&directory, skirmish_difficulty, selected, &profile_name)?,
                crate::fresh_city::Policy {
                    seed: *seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                Some(catalog),
                None,
                false,
                Some(&style),
                crate::compatibility::Mode::StrictV14,
                Some(launch),
                Some(process.clone()),
                Some(dispatch),
            )?;
            for task in &mut session.hooks.timers {
                task[12..16].copy_from_slice(&0f32.to_le_bytes());
            }
        }
        Start::Host { .. } | Start::Join { .. } => {
            let prepared = connected_start
                .take()
                .ok_or("connected start was not staged")?;
            let inputs = connected_inputs
                .as_ref()
                .ok_or("connected start has no inputs")?;
            process.source_fresh_world().map_err(|e| e.to_string())?;
            session = connected::connect(inputs, prepared, Some(dispatch))?;
            for task in &mut session.hooks.timers {
                task[12..16].copy_from_slice(&0f32.to_le_bytes());
            }
        }
        Start::Save { path, seed } => {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let save = openmt2001::save::SaveFile::parse(&bytes)?;
            save.validate_compatibility(&image)?;
            process.source_load_unjoined().map_err(|e| e.to_string())?;
            let [id, _, _, difficulty] = save.level_metadata()?;
            let catalog = crate::campaign_store::load_catalog(&image, &paths.scripts)?;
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
            let scenario_path = crate::campaign_store::original_relative(&paths.scripts, scenario)?
                .ok_or("saved scenario script directory is missing")?;
            let scenario = scenario_path
                .to_str()
                .ok_or("saved scenario directory is not UTF-8")?
                .to_owned();
            let difficulty =
                i32::try_from(difficulty).map_err(|_| "saved difficulty exceeds signed range")?;
            session = crate::fresh_city::Session::load_original_joined(
                tables.inputs(&scenario, difficulty, 0, b"Loaded original game")?,
                crate::fresh_city::Policy {
                    seed: *seed,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                &bytes,
                None,
                None,
                Some(&mut restored_presentation),
                Some(&style),
                Some(process.clone()),
                Some(dispatch),
            )?;
            crate::process_dispatch::native_load_completed(&mut session)?;
            let metadata = session.restore_v2_extension_with_image(&save, &image, compatibility)?;
            if let Some(cameras) = &mut session.saved_cameras
                && crate::save_menu::camera_records::prepare_engine(cameras, metadata.is_some())?
            {
                eprintln!(
                    "Load Game {}: repaired camera records written by an older engine build",
                    path.display()
                );
            }
            session.repair_imported_resident_models(compatibility, metadata.is_some())?;
            // The window checks each building's business when it prepares the
            // loaded city; refuse the same saves here.
            session
                .validate_business_links()
                .map_err(|e| format!("Load Game {}: prepare saved city: {e}", path.display()))?;
            saved_auction = metadata.and_then(|metadata| metadata.auction);
        }
    }
    // Session construction can seed players before the saved clock is restored.
    // Start tracing only once its Total tick is authoritative, including restored
    // auction setup, and disable it on every return from this run.
    let _trace = options
        .trace_ai
        .map(|(start, end)| openmt2001::ai_trace::enable(start, end, session.world.clock.timing[0]))
        .transpose()?;
    session.chimney_smoke.bind_archive(&index, &files.archive)?;
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let (auction_renderer, auction_requests) = std::sync::mpsc::channel();
    let presenter = auction_stand_in(auction_requests);
    host.process_runtime = Some(process);
    host.auction_renderer = Some(auction_renderer);
    // Keep the private profile alive through the last frame and remove it on
    // every return, including setup/encoding failures. Connected games never save.
    let _autosave_profile = if session.connected.is_none() {
        Some(autosave_profile::Profile::bind(
            &mut host,
            session.saved_cameras,
        )?)
    } else {
        None
    };
    if let Some(dir) = &options.autosave_dir {
        openmt2001::durable_write::create_directories(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if let Some(link) = &session.connected {
        // The session worker opens the first tick-ceiling window this way.
        host.policy.scheduler.network_enabled = true;
        host.policy.scheduler.deadline = link.commands.deadline();
    }
    let setup = (|| {
        host.begin_presentation(&session)?;
        host.set_running(true);
        host.apply_restored_presentation(restored_presentation)?;
        host.activate_saved_auction(&mut session)?;
        if let Some(continuation) = saved_auction {
            // Checkpoint/sim-diff runs compare the saved bidding itself. The
            // player-facing Load Game uses the ordinary room restart instead.
            let state = continuation.apply_with_mode(
                &mut session,
                crate::session_save::AuctionLoadMode::ExactContinuation,
            )?;
            host.restore_auction_widgets(state, &session)?;
        }
        Ok::<_, String>(())
    })();
    let start = session.world.clock.timing[0];
    let end = match (setup, &peer) {
        (Ok(()), None) => advance(&mut host, &mut session, &assets, options, out),
        (Ok(()), Some(peer)) => {
            connected::advance(&mut host, &mut session, &assets, options, peer, out)
        }
        (Err(error), _) => Ok(End::Failure(error)),
    };
    *elapsed_ticks = session.world.clock.timing[0] - start;
    let saved = match (&end, &options.write_save) {
        (Ok(End::Result { .. }), _)
            if options.write_save.is_some()
                || options.autosave_dir.is_some()
                || options.checkpoint_saves.is_some() =>
        {
            line(out, "{\"save\":\"skipped\",\"reason\":\"game ended\"}")
        }
        (Ok(_), Some(path)) => write_save(&host, &mut session, &image, path),
        _ => Ok(()),
    };
    drop(host);
    let _ = presenter.join();
    let end = end?;
    saved?;
    Ok(end)
}

fn write_save(
    host: &crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
    path: &Path,
) -> Result<(), String> {
    // No camera owner runs headless; keep the cameras the session loaded with.
    let cameras = session.saved_cameras.unwrap_or([[0; 196]; 2]);
    let mode = session.world.clock.timing[5];
    // A save during an auction also carries the Host's auction widgets, as the
    // live autosave and manual save do.
    let bytes = session.save_v2_with_auction(image, cameras, mode, host.auction_save_state())?;
    save_output::write(path, &bytes)
}

/// One output line, flushed so a watcher (`tools/mp-soak`) sees it at once.
fn line(out: &mut dyn Write, text: &str) -> Result<(), String> {
    writeln!(out, "{text}")
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())
}

fn report_checkpoint(
    host: &crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
    options: &Options,
    out: &mut dyn Write,
) -> Result<(), String> {
    let tick = session.world.clock.timing[0];
    line(out, &digest(session))?;
    if options.player_stats {
        line(out, &player_stats(session))?;
    }
    if options.rng {
        line(out, &rng_report(session, tick))?;
    }
    if let Some(dir) = &options.checkpoint_saves
        && !session.world.city.result_notice
    {
        openmt2001::durable_write::create_directories(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        write_save(
            host,
            session,
            image,
            &dir.join(format!("checkpoint-{tick}.sav")),
        )?;
    }
    Ok(())
}

fn advance(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    options: &Options,
    out: &mut dyn Write,
) -> Result<End, String> {
    // Long auctions and paused modals stop the clock legitimately; this only
    // catches a city that is waiting for input the policy cannot give.
    const STALL_FRAMES: u32 = 30_000;
    let start = session.world.clock.timing[0];
    let target = start.saturating_add(options.ticks);
    if options
        .fine_window
        .is_some_and(|window| window.contains(start))
    {
        report_checkpoint(host, session, assets.image, options, out)?;
    } else {
        line(out, &digest(session))?;
        if options.player_stats {
            line(out, &player_stats(session))?;
        }
        if options.rng {
            line(out, &rng_report(session, start))?;
        }
    }
    let mut last_tick = start;
    let mut last_reported_tick = start;
    let mut last_hour = session.world.clock.hour();
    let mut still = 0;
    let mut autosaves = 0;
    let mut responder = Responder::default();
    let mut actions = options.actions.clone().map(actions::Runner::new);
    let mut incoming = options.incoming_offers.clone();
    incoming.sort_by_key(|offer| offer.tick);
    let mut next_incoming = 0;
    let end = loop {
        let tick = session.world.clock.timing[0];
        if tick >= target {
            break End::Ticks;
        }
        host.frame_with_input_boundary(
            session,
            assets,
            options.frame_ms,
            |host, session, phase| {
                if phase == crate::live_host::InputPhase::Logic {
                    while let Some(offer) = incoming.get(next_incoming) {
                        let tick = session.world.clock.timing[0];
                        if tick < offer.tick {
                            break;
                        }
                        if tick != offer.tick {
                            return Err("incoming offer missed its exact Total tick".into());
                        }
                        offer.submit(session)?;
                        line(out, &format!("{{\"tick\":{tick},\"incoming_offer\":{},\"category\":{},\"amount\":{}}}", offer.sender, offer.category, offer.amount))?;
                        next_incoming += 1;
                    }
                }
                if let Some(runner) = &mut actions {
                    runner.run_due_where(
                        session.world.clock.timing[0],
                        |action| {
                            phase == if action.is_auction() {
                                crate::live_host::InputPhase::Interface
                            } else {
                                crate::live_host::InputPhase::Logic
                            }
                        },
                        |action| {
                            if action.is_auction() {
                                auction_actions::apply(host, session, assets, action)
                            } else {
                                business_actions::apply_local(session, assets, action)
                            }
                        },
                        |text| line(out, text),
                    )?;
                }
                Ok(())
            },
        );
        if let Some(error) = &host.failure {
            break End::Failure(error.clone());
        }
        let tick = session.world.clock.timing[0];
        if let Some(status) = host.autosave_status.take()
            && let Some(end) = collect_autosave(status, options, &mut autosaves, session, out)?
        {
            break end;
        }
        if let Some(end) = respond(host, session, assets, options, &mut responder, out)? {
            break end;
        }
        if tick == last_tick {
            still += 1;
            if still >= STALL_FRAMES {
                break End::Stalled { frames: still };
            }
            continue;
        }
        still = 0;
        let report = match options.every {
            Some(every) => (tick - start) / every != (last_tick - start) / every,
            None => session.world.clock.hour() != last_hour,
        } || options
            .fine_window
            .is_some_and(|window| window.crossed(last_tick, tick));
        last_tick = tick;
        last_hour = session.world.clock.hour();
        if report {
            report_checkpoint(host, session, assets.image, options, out)?;
            last_reported_tick = tick;
        }
    };
    let tick = session.world.clock.timing[0];
    if options
        .fine_window
        .is_some_and(|window| window.crossed(last_tick, tick))
    {
        // Autosave limits and modal policies can end a frame before its usual
        // checkpoint branch. Preserve any fine sample that frame crossed.
        report_checkpoint(host, session, assets.image, options, out)?;
    } else if options.fine_window.is_none() || last_reported_tick != tick {
        // Fine samples may coincide with the final digest. Keep one report per
        // tick in windowed runs, retaining the existing output otherwise.
        line(out, &digest(session))?;
        if options.player_stats {
            line(out, &player_stats(session))?;
        }
        if options.rng {
            line(out, &rng_report(session, tick))?;
        }
    }
    if let Some(runner) = &actions {
        line(out, &runner.summary_line())?;
    }
    Ok(end)
}

fn end_line(out: &mut dyn Write, end: &End, ticks: u32) -> Result<(), String> {
    line(
        out,
        &format!(
            "{{\"end\":\"{}\",\"ticks\":{ticks}}}",
            match end {
                End::Ticks => "ticks".to_owned(),
                End::Result { context } => format!("result {context}"),
                End::Dialog { callback } => format!("dialog {callback:#x}"),
                End::Auction => "auction".to_owned(),
                End::Autosaves { count } => format!("autosaves {count}"),
                End::Stalled { frames } => format!("stalled {frames} frames"),
                End::Quit => "quit".to_owned(),
                End::Menu => "returned to menu".to_owned(),
                End::Desync { count } => format!("desync {count} differences"),
                End::Failure(error) => format!("failure: {}", error.escape_debug()),
            },
        ),
    )
}

/// Copy a written autosave to `autosave-N.sav` and report it.
fn collect_autosave(
    status: crate::save_menu::AutosaveStatus,
    options: &Options,
    count: &mut u32,
    session: &crate::fresh_city::Session<'_>,
    out: &mut dyn Write,
) -> Result<Option<End>, String> {
    let path = match status {
        crate::save_menu::AutosaveStatus::Saved(path) => path,
        crate::save_menu::AutosaveStatus::Failed { error, .. } => {
            return Ok(Some(End::Failure(format!("autosave failed: {error:?}"))));
        }
    };
    *count += 1;
    let file = if let Some(dir) = &options.autosave_dir {
        let copy = dir.join(format!("autosave-{count}.sav"));
        save_output::copy(&path, &copy)?;
        format!(",\"file\":{:?}", copy.display().to_string())
    } else {
        String::new()
    };
    line(
        out,
        &format!(
            "{{\"tick\":{},\"autosave\":{count}{file}}}",
            session.world.clock.timing[0],
        ),
    )?;
    if options.rng {
        line(out, &rng_report(session, session.world.clock.timing[0]))?;
    }
    Ok(options
        .autosaves
        .filter(|&limit| *count >= limit)
        .map(|count| End::Autosaves { count }))
}

/// What the fixed human policy remembers between frames.
#[derive(Default)]
pub(crate) struct Responder {
    /// The auction state when the pass policy last pressed its button. In a
    /// connected game the action goes to the authority and back before it
    /// applies, and meanwhile the original controls (0x414730) show the
    /// buttons again because the turn is still the local player's. A person
    /// clicks once and waits for the auction to move; so does the policy.
    pressed: Option<[u8; 0x78]>,
}

/// Apply the fixed human policy to what the host is presenting.
fn respond(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    options: &Options,
    responder: &mut Responder,
    out: &mut dyn Write,
) -> Result<Option<End>, String> {
    let (auction, prompts) = host.poll_headless_interaction(session);
    if let Some(auction) = &auction
        && auction.visible
        && auction.controls.buttons_enabled & 8 != 0
    {
        let mut record = [0; 0x78];
        record.copy_from_slice(&session.world.city.auction.controller.record[..0x78]);
        // A connected room waits at its barrier until every peer has
        // prepared it; a press then is not sent (`Session::apply_auction_action`).
        let held = session
            .connected
            .as_ref()
            .is_some_and(|link| link.synchronization.barrier.active);
        match options.auctions {
            AuctionPolicy::Stop => return Ok(Some(End::Auction)),
            AuctionPolicy::Wait => {}
            AuctionPolicy::Pass if held || responder.pressed == Some(record) => {}
            AuctionPolicy::Pass => {
                responder.pressed = Some(record);
                line(
                    out,
                    &format!(
                        "{{\"tick\":{},\"auction\":\"pass\"}}",
                        session.world.clock.timing[0]
                    ),
                )?;
                if let Err(error) = host.auction_button(session, assets, 3) {
                    return Ok(Some(End::Failure(error)));
                }
            }
        }
    }
    for prompt in prompts {
        if let Some(dialog) = prompt.dialog {
            if dialog.callback == 0x48b490 {
                return Ok(Some(End::Result {
                    context: dialog.context,
                }));
            }
            let button = match options.dialogs {
                DialogPolicy::Wait => continue,
                DialogPolicy::Stop => {
                    return Ok(Some(End::Dialog {
                        callback: dialog.callback,
                    }));
                }
                DialogPolicy::First => 0,
                DialogPolicy::Last => dialog.button_count.saturating_sub(1) as u32,
            };
            line(
                out,
                &format!(
                    "{{\"tick\":{},\"dialog\":\"{:#x}\",\"title\":{},\"body\":{},\"button\":{button}}}",
                    session.world.clock.timing[0], dialog.callback, dialog.title, dialog.body
                ),
            )?;
            let reply = crate::human_dialog::Reply {
                callback: dialog.callback,
                context: dialog.context,
                button,
            };
            if let Err(error) = host.human_dialog_reply(session, assets, reply) {
                return Ok(Some(End::Failure(error)));
            }
        } else if prompt.dismissal_id != 0 {
            session.dispatch_session_event(
                "InterfacePromptDismiss",
                prompt.dismissal_id as i32,
                assets,
                false,
            )?;
        }
    }
    Ok(None)
}

/// Refuse a `--skirmish` start the original files cannot launch (unknown
/// level or map, a target outside the objective's range) before the run opens
/// anything, as the setup screens would not let it be confirmed.
fn check_skirmish(options: &Options) -> Result<(), String> {
    let Start::Skirmish {
        level,
        map,
        target,
        difficulty,
        character,
        ai,
        ..
    } = &options.start
    else {
        return Ok(());
    };
    let paths = &options.paths;
    // Files that cannot be read are not a command line problem: the run
    // itself reports them in its end record.
    let Ok(executable) = std::fs::read(&paths.executable) else {
        return Ok(());
    };
    let Ok(language) =
        openmt2001::packed_language::PackedLanguage::load(&paths.language.content_join("tycoon"))
    else {
        return Ok(());
    };
    let Ok(game_data) = openmt2001::pe::PeImage::parse(&executable).and_then(|image| {
        openmt2001::executable::game_data::extract(
            &image.with_source_language(&language),
            openmt2001::executable::notice::Report::default(),
        )
    }) else {
        return Ok(());
    };
    let Ok(image) = openmt2001::pe::PeImage::with_game_data(&executable, &game_data) else {
        return Ok(());
    };
    let Ok(names) = crate::fresh_city::character_names(&image, &paths.language) else {
        return Ok(());
    };
    skirmish_launch(
        &image,
        &paths.scripts,
        &names,
        (level, map, *target, *difficulty, *character, *ai),
    )
    .map(|_| ())
}

/// Entry point for `game headless …`. Returns the process exit status: 0 when
/// the tick budget, a result or a requested quit is reached, 1 on a failure
/// or a policy stop, 2 on bad arguments.
pub fn main(args: impl IntoIterator<Item = String>) -> i32 {
    let args: Vec<String> = args.into_iter().collect();
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        print!("{USAGE}");
        return 0;
    }
    if let Some(("--compare", logs)) = args.split_first().map(|(a, rest)| (a.as_str(), rest)) {
        return connected::compare_main(logs);
    }
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    // Session startup recurses deeply through the original scripts.
    let worker = std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            // What only the original files can tell (level, map, target) is
            // still a bad command line: refuse it before anything runs.
            match check_skirmish(&options) {
                Err(error) => Err(error),
                Ok(()) => Ok(run(&options, &mut std::io::stdout().lock())),
            }
        });
    let result = match worker.map(|worker| worker.join()) {
        Ok(Ok(Err(refusal))) => {
            eprintln!("{refusal}");
            return 2;
        }
        Ok(Ok(Ok(result))) => result,
        Ok(Err(_)) => Err("headless runner panicked".into()),
        Err(error) => Err(error.to_string()),
    };
    match result {
        Ok(End::Ticks | End::Result { .. } | End::Autosaves { .. } | End::Quit | End::Menu) => 0,
        Ok(_) => 1,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

/// Takes the capability report out of a run's output, requiring it to sit just
/// before the end record. Its entries have their own "state" key, so tests
/// that pick digest lines by key must not see it.
#[cfg(test)]
fn split_capability_report(output: &str) -> (Vec<&str>, &str) {
    let mut lines: Vec<&str> = output.lines().collect();
    assert!(
        lines
            .last()
            .is_some_and(|line| line.starts_with("{\"end\":")),
        "{output}"
    );
    let report = lines.remove(lines.len() - 2);
    assert!(report.starts_with("{\"capabilities\":["), "{output}");
    (lines, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_report_keeps_late_notices_before_the_end_on_success_and_failure() {
        use openmt2001::executable::notice::{Report, State};
        for result in [
            Ok(End::Ticks),
            Ok(End::Failure("synthetic frame failure".into())),
            Err("synthetic save failure".to_owned()),
        ] {
            let mut out = Vec::new();
            let actual = run_with_report(&mut out, |out, elapsed_ticks| {
                let report = Report::current();
                report.record(
                    "Synthetic feature",
                    "Synthetic dependency",
                    State::Resolved,
                    "",
                );
                line(out, "{\"tick\":7}")?;
                *elapsed_ticks = 7;
                report.record(
                    "Synthetic feature",
                    "Synthetic dependency",
                    State::Missing,
                    "Supply synthetic files",
                );
                line(out, "{\"save\":\"skipped\",\"reason\":\"game ended\"}")?;
                result.clone()
            });
            assert_eq!(actual, result);
            let text = String::from_utf8(out).unwrap();
            let lines: Vec<_> = text.lines().collect();
            assert_eq!(lines.len(), 4, "{text}");
            assert_eq!(lines[0], "{\"tick\":7}");
            assert!(lines[1].starts_with("{\"save\":"), "{text}");
            assert!(lines[2].starts_with("{\"capabilities\":["), "{text}");
            assert!(lines[2].contains("Synthetic feature"), "{text}");
            assert!(lines[2].contains("\"state\":\"Missing\""), "{text}");
            let (rest, report) = split_capability_report(&text);
            assert_eq!(report, lines[2]);
            assert_eq!(rest, [lines[0], lines[1], lines[3]]);
            let end = match &result {
                Ok(end) => end.clone(),
                Err(error) => End::Failure(error.clone()),
            };
            let mut expected = Vec::new();
            end_line(&mut expected, &end, 7).unwrap();
            assert!(
                text.ends_with(std::str::from_utf8(&expected).unwrap()),
                "{text}"
            );
        }
    }

    #[test]
    fn run_startup_error_still_finishes_with_capabilities_and_end() {
        let options = parse(&[
            "--scenario",
            "synthetic",
            "--assets",
            "a",
            "--scene-root",
            "b",
            "--executable",
            "c/d",
        ])
        .unwrap();
        let mut out = Vec::new();
        let error = run(&options, &mut out).unwrap_err();
        let text = String::from_utf8(out).unwrap();
        assert!(error.contains("c/d"), "{error}");
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert_eq!(lines[0], "{\"capabilities\":[]}");
        assert!(lines[1].starts_with("{\"end\":\"failure: "), "{text}");
        assert!(lines[1].ends_with("\",\"ticks\":0}"), "{text}");
    }

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(|s| s.to_string()))
    }

    fn category_hash(row: &[u8; 0x17c]) -> Vec<u8> {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        hash_category(&mut hash, row);
        hash.finalize().to_vec()
    }

    fn building_hash(record: &[u8; 0x394]) -> Vec<u8> {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        hash_building(&mut hash, record);
        hash.finalize().to_vec()
    }

    #[test]
    fn connected_soak_cash_and_result_hold_require_valid_connected_options() {
        let options = parse(&[
            "--join",
            "127.0.0.1:1234",
            "--starting-cash",
            "1:-1000000",
            "--hold-result",
            "done",
            "--assets",
            "a",
            "--scene-root",
            "b",
            "--executable",
            "c/d",
        ])
        .unwrap();
        assert_eq!(options.starting_cash, [(1, -1000000.)]);
        assert_eq!(options.hold_result, Some(PathBuf::from("done")));
        for cash in ["6:0", "1:NaN", "1:inf", "bad"] {
            assert!(parse(&["--join", "127.0.0.1:1234", "--starting-cash", cash]).is_err());
        }
        assert!(parse(&["--scenario", "sandbox", "--starting-cash", "1:0"]).is_err());
    }

    #[test]
    fn digest_ignores_the_category_ids_a_save_writes() {
        let mut row = [0u8; 0x17c];
        row[8] = 2; // building count
        row[0x15c..0x160].copy_from_slice(&0x591318u32.to_le_bytes());
        let live = category_hash(&row);
        // What the saver leaves behind: the members' IDs in list order.
        row[0x0c..0x10].copy_from_slice(&0x3eu32.to_le_bytes());
        row[0x10..0x14].copy_from_slice(&0x3fu32.to_le_bytes());
        row[0x88..0x8c].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(category_hash(&row), live);
        // Bytes on either side are state.
        row[0x0b] = 1;
        assert_ne!(category_hash(&row), live);
        row[0x0b] = 0;
        row[0x8c] = 1;
        assert_ne!(category_hash(&row), live);
    }

    #[test]
    fn digest_keeps_only_the_presence_of_a_building_model() {
        let mut record = [0u8; 0x394];
        record[0x170..0x174].copy_from_slice(&0x1bu32.to_le_bytes());
        let first = building_hash(&record);
        // A load registers the same model under another handle.
        record[0x170..0x174].copy_from_slice(&0x1cu32.to_le_bytes());
        assert_eq!(building_hash(&record), first);
        record[0x170..0x174].fill(0);
        assert_ne!(building_hash(&record), first);
        record[0x170..0x174].copy_from_slice(&0x1cu32.to_le_bytes());
        record[0x16f] = 1;
        assert_ne!(building_hash(&record), first);
        record[0x16f] = 0;
        record[0x174] = 1;
        assert_ne!(building_hash(&record), first);
    }

    #[test]
    fn parses_install_paths_and_derives_scripts_and_language() {
        let options = parse(&[
            "--scenario",
            "SCENARIO3",
            "--assets",
            "inst",
            "--scene-root",
            "max",
            "--executable",
            "payload/Essential/mc.exe",
            "--ticks",
            "100",
            "--every",
            "25",
            "--seed",
            "0x10",
            "--dialogs",
            "stop",
        ])
        .unwrap();
        assert_eq!(
            options.start,
            Start::Scenario {
                token: "SCENARIO3".into(),
                difficulty: 1,
                character: 4,
                seed: 16
            }
        );
        assert_eq!(
            options.paths.scripts,
            Path::new("payload/Essential/scripts")
        );
        assert_eq!(options.paths.language, Path::new("payload/US/language/usa"));
        assert_eq!((options.ticks, options.every), (100, Some(25)));
        assert_eq!(options.dialogs, DialogPolicy::Stop);
        assert_eq!(options.auctions, AuctionPolicy::Pass);
    }

    #[test]
    fn rejects_ambiguous_starts_and_partial_paths() {
        let paths = ["--assets", "a", "--scene-root", "b", "--executable", "c/d"];
        let with = |extra: &[&str]| {
            let mut args = extra.to_vec();
            args.extend(paths);
            parse(&args)
        };
        assert!(with(&[]).is_err());
        assert!(with(&["--scenario", "x", "--save", "y"]).is_err());
        assert!(with(&["--scenario", "x", "--every", "0"]).is_err());
        assert!(with(&["--scenario", "x", "--difficulty", "3"]).is_err());
        assert!(parse(&["--scenario", "x", "--assets", "a"]).is_err());
        assert!(with(&["--save", "y", "--frame-ms", "0"]).is_err());
        assert!(with(&["--scenario", "x", "--write-save", "z"]).is_err());
        assert!(with(&["--save", "y", "--write-save", "z"]).is_ok());
        assert!(with(&["--scenario", "x", "--autosave-dir", "d"]).is_ok());
        assert!(with(&["--save", "y", "--autosaves", "1"]).is_err());
        assert!(with(&["--save", "y", "--autosave-dir", "d", "--autosaves", "0"]).is_err());
        assert!(with(&["--scenario", "x", "--checkpoint-saves", "d"]).is_err());
        assert!(with(&["--save", "y", "--checkpoint-saves", "d", "--rng"]).is_ok());
    }

    #[test]
    fn parses_local_external_offers_and_wait_policy() {
        let options = parse(&[
            "--save",
            "input.sav",
            "--assets",
            "assets",
            "--scene-root",
            "scene",
            "--executable",
            "game/mc.exe",
            "--incoming-offer",
            "10000,1,30,2000",
            "--dialogs",
            "wait",
        ])
        .unwrap();
        assert_eq!(options.incoming_offers.len(), 1);
        assert_eq!(options.dialogs, DialogPolicy::Wait);
        assert!(
            parse(&[
                "--host",
                "12700",
                "--scenario",
                "net0",
                "--assets",
                "assets",
                "--scene-root",
                "scene",
                "--executable",
                "game/mc.exe",
                "--incoming-offer",
                "10000,1,30,2000"
            ])
            .is_err()
        );
    }

    #[test]
    fn parses_fine_windows_and_rejects_invalid_values() {
        let with = |window| {
            parse(&[
                "--save",
                "a.sav",
                "--assets",
                "a",
                "--scene-root",
                "b",
                "--executable",
                "c/d",
                "--every",
                "25",
                "--fine-window",
                window,
            ])
        };
        for (text, expected) in [
            ("10,20", (10, 20, 1)),
            ("10,20,3", (10, 20, 3)),
            ("0,0", (0, 0, 1)),
            (
                "4294967295,4294967295,4294967295",
                (u32::MAX, u32::MAX, u32::MAX),
            ),
        ] {
            let options = with(text).unwrap();
            assert_eq!(options.every, Some(25));
            let window = options.fine_window.unwrap();
            assert_eq!((window.start, window.end, window.step), expected);
        }
        for text in [
            "",
            "10",
            "10,20,1,2",
            "10,",
            ",20",
            "10,20,",
            "10,20,0",
            "20,10",
            "-1,20",
            "x,20",
            "10,x",
            "10,20,x",
            "0,4294967296",
            "0,20,4294967296",
        ] {
            let error = with(text).unwrap_err();
            assert!(error.contains("--fine-window"), "{text:?}: {error}");
        }
        assert!(
            parse(&["--save", "a.sav", "--fine-window"])
                .unwrap_err()
                .contains("--fine-window requires a value")
        );
    }

    #[test]
    fn parses_ai_trace_windows_and_rejects_invalid_values() {
        let with = |window| {
            parse(&[
                "--save",
                "a.sav",
                "--assets",
                "a",
                "--scene-root",
                "b",
                "--executable",
                "c/d",
                "--trace-ai",
                window,
            ])
        };
        for (text, expected) in [
            ("10,20", (10, 20)),
            ("0,0", (0, 0)),
            ("0x10,0x20", (16, 32)),
            ("4294967295,4294967295", (u32::MAX, u32::MAX)),
        ] {
            assert_eq!(with(text).unwrap().trace_ai, Some(expected));
        }
        for text in [
            "",
            "10",
            "10,20,1",
            "10,",
            ",20",
            "20,10",
            "-1,20",
            "x,20",
            "10,x",
            "0,4294967296",
        ] {
            let error = with(text).unwrap_err();
            assert!(error.contains("--trace-ai"), "{text:?}: {error}");
        }
        assert!(
            parse(&["--save", "a.sav", "--trace-ai"])
                .unwrap_err()
                .contains("--trace-ai requires a value")
        );
        assert!(USAGE.contains("--trace-ai T0,T1"));
    }

    #[test]
    fn rejects_ai_traces_on_connected_runs() {
        for mut args in [
            vec!["--host", "2310", "--scenario", "net0"],
            vec!["--join", "127.0.0.1:2310"],
        ] {
            args.extend([
                "--assets",
                "a",
                "--scene-root",
                "b",
                "--executable",
                "c/d",
                "--trace-ai",
                "10,20",
            ]);
            let error = parse(&args).unwrap_err();
            assert!(error.contains("--trace-ai needs a local start"), "{error}");
        }
    }

    #[test]
    fn fine_window_reports_crossed_total_ticks_once() {
        let window = FineWindow::parse("100,110,3").unwrap();
        for tick in 95..=115 {
            assert_eq!(window.contains(tick), [100, 103, 106, 109].contains(&tick));
        }
        for (previous, tick, expected) in [
            (95, 99, false),
            (99, 100, true),
            (100, 100, false), // paused frames do not repeat a sample
            (100, 102, false),
            (102, 104, true),  // reaches the first tick after missed 103
            (104, 108, true),  // crosses 106
            (108, 115, true),  // crosses 109, even though the frame ends past T1
            (109, 115, false), // T1 itself is not on this step's schedule
            (95, 115, true),   // several missed ticks coalesce
            (115, 120, false),
        ] {
            assert_eq!(
                window.crossed(previous, tick),
                expected,
                "{previous}..{tick}"
            );
        }
        let inclusive = FineWindow::parse("100,110,5").unwrap();
        assert!(inclusive.crossed(109, 110));
        let single = FineWindow::parse("100,100").unwrap();
        assert!(single.crossed(99, 101));
        assert!(!single.crossed(100, 101));
        let maximum = FineWindow::parse("0,4294967295,4294967295").unwrap();
        assert!(maximum.crossed(1, u32::MAX));
        assert!(!maximum.crossed(1, u32::MAX - 1));
        assert!(!maximum.crossed(u32::MAX, u32::MAX));
    }

    #[test]
    fn rejects_fine_windows_on_connected_runs() {
        for start in [
            vec!["--host", "2310", "--scenario", "net0"],
            vec!["--join", "127.0.0.1:2310"],
        ] {
            let mut args = start;
            args.extend([
                "--assets",
                "a",
                "--scene-root",
                "b",
                "--executable",
                "c/d",
                "--fine-window",
                "10,20",
            ]);
            let error = parse(&args).unwrap_err();
            assert!(
                error.contains("--fine-window needs a local start"),
                "{error}"
            );
        }
    }

    /// Checkpoint and `--write-save` saves take the Host's auction widgets, as
    /// the live autosave does. Without them no auction phase can be saved; with
    /// them each phase the original writes (tag 8000 whenever the controller is
    /// set and +7c or +7d is nonzero, 0x4657c0) round-trips as the same phase.
    #[test]
    fn checkpoint_auction_phases_round_trip_with_host_widgets() {
        use crate::session_save::AuctionContinuation;
        use openmt2001::ai_messages::offers::auction::State;
        // (logic mode, +7c, +7d, active count)
        let phases = [
            (1, 0, 1, 1), // announcement countdown
            (2, 1, 0, 1), // bidding scene, including AI-only bidding
            (1, 0, 0, 0), // settled, controller kept after closure
        ];
        for (mode, bidding, announced, active) in phases {
            let mut auction = State::default();
            auction.controller.reference = 0x7f4758;
            auction.controller.record[0x7c] = bidding;
            auction.controller.record[0x7d] = announced;
            auction.controller.record[4] = 17;
            auction.controller.active_count = active;
            auction.presentation.countdown = 4321;
            let host = crate::live_host::Host::new([0.; 3]);
            let phase = format!("mode {mode} +7c {bidding} +7d {announced}");
            assert!(
                AuctionContinuation::capture_state(&auction, 0, mode, None, 0).is_err(),
                "{phase}: a save without Host widgets is refused"
            );
            let saved =
                AuctionContinuation::capture_state(&auction, 0, mode, host.auction_save_state(), 0)
                    .unwrap_or_else(|e| panic!("{phase}: {e}"));
            let loaded = AuctionContinuation::decode(&saved.encode())
                .unwrap_or_else(|e| panic!("{phase}: {e}"));
            assert_eq!((loaded.game_mode, loaded.prior_mode), (mode, 0), "{phase}");
            assert!(loaded.host.is_some(), "{phase}: Host widgets are retained");
            assert_eq!(loaded.encode(), saved.encode(), "{phase}");
        }
    }

    #[test]
    fn parses_connected_host_and_join_options() {
        let paths = ["--assets", "a", "--scene-root", "b", "--executable", "c/d"];
        let with = |extra: &[&str]| {
            let mut args = extra.to_vec();
            args.extend(paths);
            parse(&args)
        };
        let host = with(&[
            "--host",
            "2310",
            "--scenario",
            "net0",
            "--ai",
            "2",
            "--days",
            "2",
        ])
        .unwrap();
        assert_eq!(
            host.start,
            Start::Host {
                port: 2310,
                level: "net0".into(),
                map: "empty.lua".into(),
                target: None,
                difficulty: 1,
                character: 4,
                players: 2,
                ai: 2,
                password: None,
            }
        );
        assert_eq!(host.ticks, 2 * TICKS_PER_DAY);
        let join = with(&["--join", "127.0.0.1:2310", "--auctions", "wait"]).unwrap();
        assert_eq!(
            join.start,
            Start::Join {
                address: "127.0.0.1:2310".parse().unwrap(),
                character: 4,
                password: None,
                spectate: false,
            }
        );
        // One day by default; any budget must end on a sample tick.
        assert_eq!(join.ticks, TICKS_PER_DAY);
        assert_eq!(join.auctions, AuctionPolicy::Wait);
        assert!(with(&["--join", "127.0.0.1:2310", "--ticks", "400"]).is_ok());
        assert!(with(&["--join", "127.0.0.1:2310", "--ticks", "250"]).is_err());
        assert!(with(&["--host", "2310"]).is_err());
        assert!(with(&["--host", "x", "--scenario", "net0"]).is_err());
        assert!(with(&["--join", "localhost"]).is_err());
        assert!(with(&["--join", "127.0.0.1:1", "--scenario", "net0"]).is_err());
        assert!(with(&["--join", "127.0.0.1:1", "--ai", "1"]).is_err());
        assert!(with(&["--scenario", "net0", "--players", "3"]).is_err());
        assert!(with(&["--host", "1", "--scenario", "net0", "--players", "1"]).is_err());
        assert!(
            with(&[
                "--host",
                "1",
                "--scenario",
                "net0",
                "--players",
                "4",
                "--ai",
                "3"
            ])
            .is_err()
        );
        assert!(with(&["--host", "1", "--scenario", "net0", "--seed", "3"]).is_err());
        assert!(with(&["--host", "1", "--scenario", "net0", "--rng"]).is_err());
        assert!(with(&["--join", "127.0.0.1:1", "--days", "1", "--ticks", "400"]).is_err());
        assert_eq!(
            with(&["--scenario", "x", "--days", "1"]).unwrap().ticks,
            TICKS_PER_DAY
        );
    }

    #[test]
    fn parses_password_and_spectate_connected_options() {
        let join =
            parse_with_install(&["--join", "127.0.0.1:2310", "--password", "secret"]).unwrap();
        assert_eq!(
            join.start,
            Start::Join {
                address: "127.0.0.1:2310".parse().unwrap(),
                character: 4,
                password: Some("secret".into()),
                spectate: false,
            }
        );
        let spectate = parse_with_install(&[
            "--join",
            "127.0.0.1:2310",
            "--password",
            "secret",
            "--spectate",
        ])
        .unwrap();
        assert_eq!(
            spectate.start,
            Start::Join {
                address: "127.0.0.1:2310".parse().unwrap(),
                character: 4,
                password: Some("secret".into()),
                spectate: true,
            }
        );
        let host = parse_with_install(&[
            "--host",
            "2310",
            "--scenario",
            "net0",
            "--password",
            "host-pw",
        ])
        .unwrap();
        assert_eq!(
            host.start,
            Start::Host {
                port: 2310,
                level: "net0".into(),
                map: "empty.lua".into(),
                target: None,
                difficulty: 1,
                character: 4,
                players: 2,
                ai: 0,
                password: Some("host-pw".into()),
            }
        );
        assert_eq!(
            parse(&["--join", "127.0.0.1:2310", "--password"]).unwrap_err(),
            "--password requires a value"
        );
        for args in [
            &["--scenario", "SCENARIO3", "--password", "pw"][..],
            &["--save", "a.sav", "--password", "pw"][..],
            &["--skirmish", "net1", "--password", "pw"][..],
        ] {
            let err = parse_with_install(args).unwrap_err();
            assert_eq!(err.lines().count(), 1, "{args:?}: {err}");
            assert!(err.contains("--password"), "{args:?}: {err}");
        }
        for args in [
            &["--host", "2310", "--scenario", "net0", "--spectate"][..],
            &["--scenario", "SCENARIO3", "--spectate"][..],
            &["--skirmish", "net1", "--spectate"][..],
        ] {
            let err = parse_with_install(args).unwrap_err();
            assert_eq!(err.lines().count(), 1, "{args:?}: {err}");
            assert!(err.contains("--spectate"), "{args:?}: {err}");
        }
    }

    #[test]
    fn usage_documents_headless_subcommands_and_password() {
        let usage = USAGE.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "headless server [options]",
            "headless validate-map <PATH_OR_DIR> [options]",
            "headless bench [options]",
            "subcommands (headless binary):",
            "server [options]",
            "validate-map <PATH> [opts]",
            "bench [options]",
            "--password PW",
            "--spectate",
        ] {
            assert!(usage.contains(text), "usage does not say: {text}");
        }
    }

    #[test]
    fn save_starts_take_a_seed_and_autosave_limits() {
        let options = parse(&[
            "--save",
            "a.sav",
            "--seed",
            "7",
            "--autosave-dir",
            "out",
            "--autosaves",
            "2",
            "--assets",
            "a",
            "--scene-root",
            "b",
            "--executable",
            "c/d",
        ])
        .unwrap();
        assert_eq!(
            options.start,
            Start::Save {
                path: "a.sav".into(),
                seed: 7
            }
        );
        assert_eq!(options.autosave_dir, Some(PathBuf::from("out")));
        assert_eq!((options.autosaves, options.ticks), (Some(2), u32::MAX));
        let bounded = parse(&[
            "--save",
            "a.sav",
            "--autosave-dir",
            "out",
            "--autosaves",
            "2",
            "--ticks",
            "9",
            "--assets",
            "a",
            "--scene-root",
            "b",
            "--executable",
            "c/d",
        ])
        .unwrap();
        assert_eq!(bounded.ticks, 9);
    }

    const INSTALL: [&str; 6] = ["--assets", "a", "--scene-root", "b", "--executable", "c/d"];

    fn parse_with_install(args: &[&str]) -> Result<Options, String> {
        let mut all = args.to_vec();
        all.extend(INSTALL);
        parse(&all)
    }

    #[test]
    fn skirmish_start_takes_its_setup_options() {
        let options = parse_with_install(&["--skirmish", "net1"]).unwrap();
        assert_eq!(
            options.start,
            Start::Skirmish {
                level: "net1".into(),
                map: "empty.lua".into(),
                target: None,
                difficulty: 1,
                character: 4,
                ai: 1,
                seed: 0
            }
        );
        assert!(!options.player_stats);
        assert_eq!(options.ticks, 250);
        let options = parse_with_install(&[
            "--skirmish",
            "300002",
            "--ai",
            "5",
            "--map",
            "x.lua",
            "--target",
            "3000",
            "--difficulty",
            "2",
            "--character",
            "9",
            "--seed",
            "0x10",
            "--days",
            "1",
            "--player-stats",
            "--write-save",
            "out.sav",
            "--checkpoint-saves",
            "cp",
            "--autosave-dir",
            "auto",
        ])
        .unwrap();
        assert_eq!(
            options.start,
            Start::Skirmish {
                level: "300002".into(),
                map: "x.lua".into(),
                target: Some(3000),
                difficulty: 2,
                character: 9,
                ai: 5,
                seed: 16
            }
        );
        assert!(options.player_stats);
        assert_eq!(options.ticks, TICKS_PER_DAY);
        assert_eq!(options.write_save, Some(PathBuf::from("out.sav")));
        assert_eq!(options.checkpoint_saves, Some(PathBuf::from("cp")));
        assert!(!options.start.connected());
    }

    #[test]
    fn skirmish_refuses_bad_combinations_with_one_line() {
        let refused = |args: &[&str]| -> String {
            let error = parse_with_install(args).expect_err(&args.join(" "));
            assert_eq!(error.lines().count(), 1, "{args:?}: {error}");
            error
        };
        for other in [
            ["--scenario", "SCENARIO3"],
            ["--save", "a.sav"],
            ["--host", "9000"],
            ["--join", "127.0.0.1:9000"],
        ] {
            let mut args = vec!["--skirmish", "net1"];
            args.extend(other);
            assert!(refused(&args).contains("--skirmish"), "{args:?}");
        }
        for ai in ["0", "6", "100"] {
            assert!(refused(&["--skirmish", "net1", "--ai", ai]).contains("--ai 1 to 5"));
        }
        assert!(refused(&["--skirmish", "net1", "--ai", "x"]).contains("not a number"));
        assert!(refused(&["--skirmish", "net1", "--players", "2"]).contains("--players"));
        assert!(refused(&["--skirmish", "net1", "--character", "10"]).contains("--character"));
        assert!(refused(&["--skirmish", "net1", "--difficulty", "3"]).contains("--difficulty"));
        assert_eq!(
            parse(&["--skirmish"]).unwrap_err(),
            "--skirmish requires a value"
        );
        // The options for a connected start still need it, and a scenario run
        // still takes neither them nor a save.
        assert!(parse_with_install(&["--scenario", "SCENARIO3", "--ai", "2"]).is_err());
        assert!(parse_with_install(&["--scenario", "SCENARIO3", "--map", "x.lua"]).is_err());
        assert!(parse_with_install(&["--scenario", "SCENARIO3", "--write-save", "z"]).is_err());
        assert!(parse_with_install(&["--scenario", "SCENARIO3", "--player-stats"]).is_ok());
        assert!(
            parse_with_install(&["--join", "127.0.0.1:9000", "--player-stats"])
                .unwrap_err()
                .contains("--player-stats")
        );
        assert!(parse(&["--skirmish", "net1"]).is_err());
    }

    #[test]
    fn skirmish_files_are_checked_before_the_run_opens_anything() {
        // Unreadable files are the run's failure, not a refused command line.
        let options = parse_with_install(&["--skirmish", "net1"]).unwrap();
        assert_eq!(check_skirmish(&options), Ok(()));
        let scenario = parse_with_install(&["--scenario", "SCENARIO3"]).unwrap();
        assert_eq!(check_skirmish(&scenario), Ok(()));
    }

    #[test]
    fn usage_documents_every_skirmish_option_and_its_limits() {
        let usage = USAGE.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "--skirmish LEVEL",
            "--ai N computers (1 to 5, default 1)",
            "--character (0 to 9)",
            "refuses --scenario, --save, --host, --join and --players",
            "--host and --skirmish options:",
            "--player-stats also print a line after every digest line",
            "local runs only",
            "(--save or --skirmish starts; a fresh Skirmish has no camera records",
            "zeroed cameras",
            "--checkpoint-saves DIR --save and --skirmish starts",
            "within the level's objective range",
        ] {
            assert!(usage.contains(text), "usage does not say: {text}");
        }
    }

    #[test]
    fn local_action_cli_accepts_save_and_refuses_unsupported_scripts() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_LOCAL_ACTIONS_PARSE");
        let root = scratch.0.clone();
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("actions.txt");
        let parse_file = || {
            parse(&[
                "--save",
                "a.sav",
                "--assets",
                "a",
                "--scene-root",
                "b",
                "--executable",
                "c/d",
                "--actions",
                file.to_str().unwrap(),
            ])
        };
        std::fs::write(&file, "10000 price 30 0 +1").unwrap();
        assert_eq!(
            parse_file().unwrap().actions.unwrap().actions[0].tick,
            10000
        );
        std::fs::write(&file, "10000 stock 30 0 +1").unwrap();
        assert!(parse_file().is_ok());
        std::fs::write(&file, "10000 rent 30 +1").unwrap();
        assert!(parse_file().is_ok());
        std::fs::write(&file, "10000 demolish 30").unwrap();
        assert!(parse_file().is_ok());
        std::fs::write(&file, "10000 convert 30 12").unwrap();
        assert!(parse_file().is_ok());
        for action in [
            "10000 build 30 12 2x2 h2 q0",
            "10000 card 2",
            "10000 card-target 30 31",
            "10000 rights 30",
            "10000 sell 30",
            "10000 buy 30",
            "10000 offer 30 3000",
            "10000 property-sell 30",
            "10000 takeover 30",
        ] {
            std::fs::write(&file, action).unwrap();
            assert!(parse_file().is_ok());
        }
        std::fs::write(&file, "10000 chat hello").unwrap();
        assert!(
            parse_file()
                .unwrap_err()
                .contains("chat is unsupported in a local run")
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    #[ignore = "requires original assets and the in-progress original save"]
    fn local_save_price_action_submits_once_and_applies_after_25_ticks() {
        let path = openmt2001::fixtures::path("SAVE_ONE");
        let bytes = std::fs::read(&path).unwrap();
        let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        let word = |bytes: &[u8], at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let economy = save.economy().unwrap();
        let (business, row) = economy
            .businesses()
            .enumerate()
            .find(|(_, b)| {
                b.owner_index() == Some(0) && b.discriminator() == 0 && b.bytes[0x21c] != 0
            })
            .expect("fixture needs a human-owned store");
        let category = save
            .buildings()
            .unwrap()
            .iter()
            .find(|b| b.slot == usize::from(row.building_index()))
            .unwrap()
            .category;
        let start = save.clock().unwrap().timing[0];
        let command_tick = start + 1;
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_LOCAL_PRICE");
        let root = scratch.0.clone();
        let mut options = fixture_options(Start::Save { path, seed: 0 }, 28);
        options.actions =
            Some(actions::Script::parse(&format!("{command_tick} price {category} 0 +1")).unwrap());
        options.every = Some(1);
        options.checkpoint_saves = Some(root.clone());
        let (end, report) = run_once(&options);
        assert_eq!(end, End::Ticks, "{report}");
        let action = report
            .lines()
            .filter(|l| l.starts_with("{\"action\":"))
            .collect::<Vec<_>>();
        assert_eq!(action.len(), 1, "{report}");
        assert!(
            action[0].contains(&format!(
                "\"due\":{command_tick},\"at\":{command_tick},\"outcome\":\"applied\""
            )),
            "{report}"
        );
        assert!(
            action[0].contains(&format!("queue_due_total={}", command_tick + 25)),
            "{report}"
        );
        let mut old_price = None;
        for offset in [0, 1, 24, 25, 26] {
            let tick = command_tick + offset;
            let bytes = std::fs::read(root.join(format!("checkpoint-{tick}.sav"))).unwrap();
            let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            let economy = save.economy().unwrap();
            let row = economy.businesses().nth(business).unwrap();
            let active = word(row.bytes, 0x1c4);
            let pending = word(row.bytes, 0x1ec);
            assert_eq!(row.bytes[0x208], 0);
            if offset == 0 {
                old_price = Some(active);
                assert_ne!(active, pending);
            }
            if offset < 25 {
                assert_eq!(Some(active), old_price);
            } else {
                assert_eq!(active, pending);
            }
            let queued = save.scheduled().unwrap().iter().any(|s| {
                s.packet
                    .is_some_and(|p| word(p, 4) == 0x18 && word(p, 20) == word(row.bytes, 0x210))
            });
            assert_eq!(queued, offset < 25, "tick {tick}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires original assets and the in-progress original save"]
    fn session_save_result_skips_write_without_failing_run() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_RESULT_SAVE");
        let root = scratch.0.clone();
        std::fs::create_dir_all(&root).unwrap();
        let output = root.join("ended.sav");
        let mut options = fixture_options(
            Start::Save {
                path: openmt2001::fixtures::path("SAVE_ONE"),
                seed: 0,
            },
            5000,
        );
        options.auctions = AuctionPolicy::Wait;
        options.write_save = Some(output.clone());
        options.autosave_dir = Some(root.join("autosaves"));
        let (end, report) = run_once(&options);
        assert!(matches!(end, End::Result { context: 0 }), "{report}");
        assert!(
            report.contains("{\"save\":\"skipped\",\"reason\":\"game ended\"}"),
            "{report}"
        );
        assert!(!output.exists());
        assert!(!root.join("autosaves/autosave-1.sav").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    fn fixture_options(start: Start, ticks: u32) -> Options {
        Options {
            start,
            paths: Paths::from_fixtures(None, None).unwrap(),
            ticks,
            every: Some(25),
            fine_window: None,
            trace_ai: None,
            frame_ms: 40,
            dialogs: DialogPolicy::Last,
            incoming_offers: Vec::new(),
            auctions: AuctionPolicy::Pass,
            write_save: None,
            autosave_dir: None,
            autosaves: None,
            rng: false,
            checkpoint_saves: None,
            shared_dir: None,
            pace_ms: 0,
            quit_at: None,
            starting_cash: Vec::new(),
            hold_result: None,
            actions: None,
            player_stats: false,
        }
    }

    fn run_once(options: &Options) -> (End, String) {
        let options = options.clone();
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(move || {
                let mut out = Vec::new();
                let end = run(&options, &mut out).unwrap();
                (end, String::from_utf8(out).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
    }

    fn twice(options: &Options) -> String {
        let (end, first) = run_once(options);
        let (_, second) = run_once(options);
        assert_eq!(end, End::Ticks, "{first}");
        assert_eq!(first, second, "headless runs are not deterministic");
        first
    }

    #[test]
    #[ignore = "requires original assets"]
    fn fresh_scenario_advances_deterministically() {
        let report = twice(&fixture_options(
            Start::Scenario {
                token: "SCENARIO3".into(),
                difficulty: 1,
                character: 4,
                seed: 0,
            },
            500,
        ));
        assert!(
            report.ends_with("{\"end\":\"ticks\",\"ticks\":500}\n"),
            "{report}"
        );
        // Initial digest, one every 25 ticks, and the final digest.
        assert!(report.lines().count() >= 22, "{report}");
    }

    fn skirmish_options(ai: usize, ticks: u32) -> Options {
        let mut options = fixture_options(
            Start::Skirmish {
                level: "net1".into(),
                map: "empty.lua".into(),
                target: None,
                difficulty: 1,
                character: 4,
                ai,
                seed: 7,
            },
            ticks,
        );
        options.every = None;
        options.player_stats = true;
        options.rng = true;
        options
    }

    /// The `{"tick":N,...}` line of each hour, without its state hash (a V2
    /// reload rebuilds resident movement), and the stats line after it.
    fn hourly(report: &str) -> Vec<String> {
        report
            .lines()
            .filter(|line| {
                line.starts_with("{\"tick\":")
                    && (line.contains("\"year\":") || line.contains("\"players\":["))
            })
            .map(|line| line.split(",\"state\"").next().unwrap().to_owned())
            .collect()
    }

    #[test]
    #[ignore = "requires original assets"]
    fn skirmish_advances_a_day_prints_stats_and_is_deterministic() {
        let report = twice(&skirmish_options(2, TICKS_PER_DAY));
        assert!(
            report.ends_with(&format!(
                "{{\"end\":\"ticks\",\"ticks\":{TICKS_PER_DAY}}}\n"
            )),
            "{report}"
        );
        assert!(!report.contains("failure"), "{report}");
        let stats: Vec<&str> = report
            .lines()
            .filter(|line| line.starts_with("{\"tick\":") && line.contains("\"players\":["))
            .collect();
        // After the start, each of the day's 24 hours and the end.
        assert!(stats.len() >= 25, "{report}");
        // The human and two computers, each with all four counters.
        for line in &stats {
            assert_eq!(line.matches("\"cash\":").count(), 3, "{line}");
            assert_eq!(line.matches("\"sold\":").count(), 3, "{line}");
            assert_eq!(line.matches("\"native\":").count(), 3, "{line}");
            assert_eq!(line.matches("\"quantity\":").count(), 3, "{line}");
        }
        let digests = hourly(&report).len() - stats.len();
        assert_eq!(digests, stats.len(), "{report}");
    }

    /// The lines of a report that name `tick`, with the digest's state hash
    /// (a reload rebuilds resident movement) dropped.
    fn lines_at(report: &str, tick: u32) -> Vec<String> {
        let prefix = format!("{{\"tick\":{tick},");
        report
            .lines()
            .filter(|line| line.starts_with(&prefix))
            .map(|line| line.split(",\"state\"").next().unwrap().to_owned())
            .collect()
    }

    /// An original-made save with a built Hotel (kind 1 building, retail
    /// business record) passes the city check the window runs on Load Game
    /// (#1540). The save is private: name it with OPENMT2001_HOTEL_SAVE.
    #[test]
    #[ignore = "requires original assets and an original save with a Hotel"]
    fn original_save_with_a_hotel_passes_the_load_check() {
        let Some(path) = openmt2001::fixtures::optional("HOTEL_SAVE") else {
            eprintln!("OPENMT2001_HOTEL_SAVE is not set; nothing to check");
            return;
        };
        let options = fixture_options(Start::Save { path, seed: 0 }, 25);
        let (end, report) = run_once(&options);
        assert_eq!(end, End::Ticks, "{report}");
    }

    #[test]
    #[ignore = "requires original assets"]
    fn fresh_skirmish_save_loads_back_and_resumes_deterministically() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_SKIRMISH_SAVE");
        let root = scratch.0.clone();
        std::fs::create_dir_all(&root).unwrap();
        // Three hours, written to a save and to a checkpoint save per hour.
        let split = 3 * 625;
        let mut first = skirmish_options(2, split);
        first.write_save = Some(root.join("fresh.sav"));
        first.checkpoint_saves = Some(root.join("checkpoints"));
        let (end, first_report) = run_once(&first);
        assert_eq!(end, End::Ticks, "{first_report}");
        assert!(root.join("checkpoints/checkpoint-625.sav").exists());
        let bytes = std::fs::read(root.join("fresh.sav")).unwrap();
        let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        assert_eq!(save.clock().unwrap().timing[0], split);
        // The save loads and runs on for two hours, the same way every time.
        let mut resumed = skirmish_options(2, 2 * 625);
        resumed.start = Start::Save {
            path: root.join("fresh.sav"),
            seed: 7,
        };
        let report = twice(&resumed);
        assert!(!report.contains("failure"), "{report}");
        // It starts where the Skirmish stopped: the same clock, cash, owners,
        // sales counters and random streams.
        let before = lines_at(&first_report, split);
        let after = lines_at(&report, split);
        assert!(after.len() >= 3, "{report}");
        assert!(
            after.iter().all(|line| before.contains(line)),
            "the loaded Skirmish does not start where it was saved:\n{after:#?}\n{before:#?}"
        );
        // Later hours are reported: digest, stats and random streams.
        assert_eq!(lines_at(&report, split + 625).len(), 3, "{report}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A new campaign city prices its first businesses with the default Block
    /// prestige, as the original does (its descriptor table already holds it
    /// when the world reset copies prestige into the live blocks). Rent and
    /// building value at the first midnight equal the original's, field by field.
    #[test]
    #[ignore = "requires original assets and the original's day-1 save of campaign level 0"]
    fn fresh_campaign_start_prices_businesses_as_the_original() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_FRESH_PRICES");
        let mut options = fixture_options(
            Start::Scenario {
                token: "SCENARIO3".into(),
                difficulty: 0,
                character: 4,
                seed: 0,
            },
            u32::MAX,
        );
        options.every = None;
        options.autosave_dir = Some(scratch.0.join("autosaves"));
        options.autosaves = Some(1);
        let (end, report) = run_once(&options);
        assert_eq!(end, End::Autosaves { count: 1 }, "{report}");
        let engine = std::fs::read(scratch.0.join("autosaves/autosave-1.sav")).unwrap();
        let original = std::fs::read(openmt2001::fixtures::path(
            "CAMPAIGN_STARTING_OUT_EASY_DAY1",
        ))
        .unwrap();
        let section = |bytes: &[u8], tag: u32| {
            openmt2001::save::SaveFile::parse(bytes)
                .unwrap()
                .sections
                .iter()
                .find(|s| s.tag == tag)
                .unwrap()
                .payload
                .to_vec()
        };
        let (businesses, original_businesses) = (section(&engine, 0x20), section(&original, 0x20));
        let mut priced = 0;
        for slot in 0..businesses.len() / 0x220 {
            let (a, b) = (
                &businesses[slot * 0x220..(slot + 1) * 0x220],
                &original_businesses[slot * 0x220..(slot + 1) * 0x220],
            );
            assert_eq!(a[0x21c], b[0x21c], "business {slot} active");
            if b[0x21c] != 0 {
                assert_eq!(a[0x18..0x1a], b[0x18..0x1a], "business {slot} rent");
                priced += 1;
            }
        }
        assert_eq!(priced, 9);
        // The building records (0x40 bytes each, 600 before the property rows).
        let (buildings, original_buildings) = (section(&engine, 4), section(&original, 4));
        for slot in 0..600 {
            let at = slot * 0x40 + 0x38;
            assert_eq!(
                buildings[at..at + 4],
                original_buildings[at..at + 4],
                "building {slot} value"
            );
        }
    }

    #[test]
    #[ignore = "requires original assets and the in-progress original save"]
    fn original_save_advances_deterministically() {
        let report = twice(&fixture_options(
            Start::Save {
                path: openmt2001::fixtures::path("SAVE_ONE"),
                seed: 0,
            },
            500,
        ));
        assert!(
            report.ends_with("{\"end\":\"ticks\",\"ticks\":500}\n"),
            "{report}"
        );
    }

    #[test]
    #[ignore = "requires original assets and the in-progress original save"]
    fn ai_trace_preserves_digest_lines() {
        let mut options = fixture_options(
            Start::Save {
                path: openmt2001::fixtures::path("SAVE_ONE"),
                seed: 0,
            },
            500,
        );
        options.rng = true;
        let (plain_end, plain) = run_once(&options);
        assert_eq!(plain_end, End::Ticks, "{plain}");
        let start: u32 = plain
            .lines()
            .next()
            .unwrap()
            .strip_prefix("{\"tick\":")
            .unwrap()
            .split(',')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        options.trace_ai = Some((start, start.saturating_add(options.ticks)));
        let (traced_end, traced) = run_once(&options);
        assert_eq!(traced_end, plain_end);
        // All digest, RNG and end lines must remain byte-for-byte identical.
        assert_eq!(traced, plain);
        options.trace_ai = None;
        assert_eq!(run_once(&options), (plain_end, plain));
    }

    #[test]
    #[ignore = "requires original assets and the in-progress original save"]
    fn fine_window_checkpoints_preserve_shared_states() {
        use std::collections::BTreeMap;
        let tick_of = |line: &str| -> u32 {
            line.strip_prefix("{\"tick\":")
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let mut plain = fixture_options(
            Start::Save {
                path: openmt2001::fixtures::path("SAVE_ONE"),
                seed: 0,
            },
            100,
        );
        plain.rng = true;
        let (end, plain_report) = run_once(&plain);
        assert_eq!(end, End::Ticks, "{plain_report}");
        let start = tick_of(plain_report.lines().next().unwrap());
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_FINE_WINDOW");
        let root = scratch.0.clone();
        let mut fine = plain.clone();
        fine.fine_window = Some(FineWindow {
            start: start + 26,
            end: start + 100,
            step: 1,
        });
        fine.checkpoint_saves = Some(root.clone());
        let (end, fine_report) = run_once(&fine);
        assert_eq!(end, End::Ticks, "{fine_report}");
        let mut digests = BTreeMap::new();
        let mut rngs = BTreeMap::new();
        for line in split_capability_report(&fine_report).0 {
            let reports = if line.contains("\"state\":") {
                &mut digests
            } else if line.contains("\"rng\":") {
                &mut rngs
            } else {
                continue;
            };
            assert!(
                reports.insert(tick_of(line), line).is_none(),
                "duplicate: {line}"
            );
        }
        for line in split_capability_report(&plain_report).0 {
            let reports = if line.contains("\"state\":") {
                &digests
            } else if line.contains("\"rng\":") {
                &rngs
            } else {
                continue;
            };
            assert_eq!(reports.get(&tick_of(line)), Some(&line));
        }
        assert!(digests.len() > 5, "no extra fine samples: {fine_report}");
        for tick in digests.keys().copied().filter(|&tick| tick != start) {
            assert!(rngs.contains_key(&tick));
            let bytes = std::fs::read(root.join(format!("checkpoint-{tick}.sav"))).unwrap();
            let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            assert_eq!(save.clock().unwrap().timing[0], tick);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The first midnight digest of a run, without the state hash: a V2 reload
    /// rebuilds resident movement, so only the clock, cash and owners are
    /// compared across a reload.
    fn first_midnight(report: &str) -> String {
        let line = report
            .lines()
            .find(|line| line.contains("\"day\":2,\"hour\":0,"))
            .unwrap_or_else(|| panic!("no midnight digest in {report}"));
        line.split(",\"state\"").next().unwrap().to_owned()
    }

    #[test]
    #[ignore = "requires original assets and an original day-1 autosave of campaign level 9 (Last Man Standing, Bronze/Easy)"]
    fn ai_auction_checkpoints_save_and_resume() {
        let source = openmt2001::fixtures::path("CAMPAIGN_LMS_EASY_DAY1");
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_AI_AUCTION");
        let root = scratch.0.clone();
        let start = |path: &Path| Start::Save {
            path: path.to_owned(),
            seed: 0,
        };
        let midnight = |dir: &str| {
            let mut options = fixture_options(start(&source), u32::MAX);
            options.every = None;
            options.auctions = AuctionPolicy::Wait;
            options.autosave_dir = Some(root.join(dir));
            options.autosaves = Some(1);
            options
        };
        // Hourly checkpoints through the AI auction the opponents start in the
        // afternoon of day 1, to the first midnight.
        let mut straight = midnight("straight");
        straight.checkpoint_saves = Some(root.join("checkpoints"));
        let (end, straight_report) = run_once(&straight);
        assert_eq!(end, End::Autosaves { count: 1 }, "{straight_report}");
        let mut announcements = 0;
        for entry in std::fs::read_dir(root.join("checkpoints")).unwrap() {
            let path = entry.unwrap().path();
            // The durable writer keeps its lock file beside the saves.
            if path.extension().is_none_or(|extension| extension != "sav") {
                continue;
            }
            let bytes = std::fs::read(path).unwrap();
            let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            if let Some(record) = save.auction().unwrap() {
                assert_eq!(save.clock().unwrap().timing[5], 1);
                assert_eq!((record[0x7c], record[0x7d]), (0, 1));
                announcements += 1;
            }
        }
        assert!(announcements > 0, "no checkpoint fell in the AI auction");
        // The bidding scene freezes the game clock, so no hourly checkpoint
        // lands in it; save there at the end of a bounded run instead. The
        // AIs bid between about 13,600 and 15,900 ticks after this load.
        let mut bidding = fixture_options(start(&source), 14_688);
        bidding.auctions = AuctionPolicy::Wait;
        bidding.write_save = Some(root.join("bidding.sav"));
        let (end, report) = run_once(&bidding);
        assert_eq!(end, End::Ticks, "{report}");
        let bytes = std::fs::read(root.join("bidding.sav")).unwrap();
        let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        assert_eq!(
            save.clock().unwrap().timing[5],
            2,
            "save is not in the bidding scene"
        );
        let record = save
            .auction()
            .unwrap()
            .expect("bidding save has an auction snapshot");
        assert_eq!((record[0x7c], record[0x7d]), (1, 0));
        let mut resumed = midnight("resumed");
        resumed.start = start(&root.join("bidding.sav"));
        let (end, resumed_report) = run_once(&resumed);
        assert_eq!(end, End::Autosaves { count: 1 }, "{resumed_report}");
        assert_eq!(
            first_midnight(&resumed_report),
            first_midnight(&straight_report),
            "the bidding save resumes to a different auction outcome"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
