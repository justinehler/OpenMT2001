//! One peer of a connected game for `game headless --host/--join`.
//!
//! The lobby is the real worker and TCP transport. Each human readies itself
//! and the host starts once the expected humans are ready, after adding any
//! computer rows. The start is the windowed game's connected start, and every
//! frame is the same `Host::frame`, on virtual frame time. The host runs
//! ahead freely; a client waits at its tick ceiling for the host's grants
//! (0x481680), which is the only synchronization between them.
use super::{End, Options, Start, line, respond};
use openmt2001::executable::release::Release;
use openmt2001::network::{
    RowKind,
    lobby::{
        Action, Settings, Snapshot,
        worker::{Handle, MapStatus, Open, Ticket, Update},
    },
    synchronization::Comparison,
};
use std::io::Write;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

/// How long the lobby waits for the other humans or the host.
const LOBBY_TIMEOUT: Duration = Duration::from_secs(300);
/// A city whose clock stands this long (wall time) is waiting for a peer
/// that is not coming: host construction and the startup barrier fit well
/// inside it.
const STALL: Duration = Duration::from_secs(120);

#[cfg(test)]
thread_local! {
    /// In-process soak tests run each peer on a transport owner of its own.
    static ISOLATED_OWNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Let a client reach the grant before the test authority clicks at 1000.
    static CEILING_TEST: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicU32>>> = const { std::cell::RefCell::new(None) };
    /// Player messages the test authority sends once its client has paused.
    static CEILING_BURST: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}
/// `scripts` is this peer's own scripts folder, which serves or receives the
/// selected map when a joining peer lacks it.
fn open_worker(open: Open, scripts: Option<&std::path::Path>) -> Result<Handle, String> {
    #[cfg(test)]
    if ISOLATED_OWNER.get() {
        return Handle::open_isolated(open, scripts.map(Into::into));
    }
    match scripts {
        Some(scripts) => Handle::open_with_scripts(open, scripts.into()),
        None => Handle::open(open),
    }
}

/// This process's place in the started game.
#[derive(Clone, Debug, Default)]
pub struct Peer {
    /// Compact player slot (Sample sender, owner order).
    pub slot: u8,
    pub seed: u32,
    /// Compact slots of the other humans. The host waits for each one's
    /// final sample before it stops.
    pub remote: Vec<u8>,
}
impl Peer {
    fn from_ticket(ticket: &Ticket) -> Result<Self, String> {
        let rows: Vec<_> = ticket
            .view
            .snapshot
            .rows
            .iter()
            .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
            .collect();
        let slot = rows
            .iter()
            .position(|r| r.peer == Some(ticket.view.local_peer))
            .ok_or("local peer absent from the started roster")?;
        Ok(Self {
            slot: slot as u8,
            seed: ticket.seed,
            remote: rows
                .iter()
                .enumerate()
                .filter(|(i, r)| r.peer.is_some() && *i != slot)
                .map(|(i, _)| i as u8)
                .collect(),
        })
    }
}

/// Host settings for a multiplayer level, as the host setup panel hands
/// them to the lobby (`skirmish_setup::Handoff`).
fn host_settings(
    image: &openmt2001::pe::PeImage<'_>,
    scripts: &std::path::Path,
    level: &str,
    map: &str,
    target: Option<u32>,
    difficulty: u8,
    release: Release,
) -> Result<Settings, String> {
    let choice = super::choose_level(image, scripts, "--scenario", level, target)?;
    Ok(Settings {
        name: b"Headless".to_vec(),
        level: choice.id,
        parameter_bits: (choice.target as f32).to_bits(),
        difficulty,
        map: map.as_bytes().to_vec(),
        map_checksum: 0,
        release,
    })
}

/// The original release of the executable this process was started with.
fn own_release(paths: &super::Paths) -> Release {
    std::fs::read(&paths.executable)
        .map(|bytes| Release::identify(&bytes))
        .unwrap_or(Release::Unrecognized)
}

/// The original files a connected city is staged from (`SceneInputs`).
pub type Inputs = std::sync::Arc<crate::intro::SceneInputs>;
/// A roster every peer has validated, ready to construct.
pub type Staged = crate::intro::connected_start::Prepared;

pub fn inputs(
    paths: &super::Paths,
    process: crate::live_host::process_runtime::Handle,
    game_data: std::sync::Arc<openmt2001::game_data::GameDataStore>,
) -> Result<Inputs, String> {
    crate::intro::connected_start::headless_inputs(
        &paths.installer,
        &paths.scene,
        &paths.executable,
        &paths.scripts,
        &paths.language,
        process,
        game_data,
    )
}

pub fn stage(
    inputs: &Inputs,
    request: crate::intro::connected_start::Request,
) -> Result<Staged, String> {
    crate::intro::connected_start::stage_headless(inputs, request)
}

pub fn connect<'a>(
    inputs: &'a Inputs,
    staged: Staged,
    dispatch: Option<crate::process_dispatch::Seed>,
) -> Result<crate::fresh_city::Session<'a>, String> {
    crate::intro::connected_start::connect_headless(inputs, staged, dispatch)
}

/// Run the lobby until the worker hands over the admitted roster.
pub fn lobby(
    start: &Start,
    image: &openmt2001::pe::PeImage<'_>,
    paths: &super::Paths,
    names: &[Vec<u8>; 10],
) -> Result<Option<(crate::intro::connected_start::Request, Peer)>, String> {
    let (worker, ticket) = match start {
        Start::Host {
            port,
            level,
            map,
            target,
            difficulty,
            character,
            players,
            ai,
            password,
        } => {
            let settings = host_settings(
                image,
                &paths.scripts,
                level,
                map,
                *target,
                *difficulty,
                own_release(paths),
            )?;
            let snapshot = Snapshot::host(settings, b"Host".to_vec(), *character as i8)
                .map_err(|e| e.to_string())?;
            let mut open = Open::Host {
                address: SocketAddr::from(([0, 0, 0, 0], *port)),
                snapshot,
                token_names: names.clone(),
            };
            if let Some(password) = password {
                open = open.with_password(password.as_bytes());
            }
            let worker = open_worker(open, Some(&paths.scripts))?;
            let Some(ticket) = host_lobby(&worker, *players, *ai)? else {
                return Ok(None);
            };
            (worker, ticket)
        }
        Start::Join {
            address,
            password,
            spectate: true,
            ..
        } => {
            let mut open = Open::Spectate {
                address: *address,
                name: b"Spectator".to_vec(),
                release: own_release(paths),
            };
            if let Some(password) = password {
                open = open.with_password(password.as_bytes());
            }
            let worker = open_worker(open, Some(&paths.scripts))?;
            let completed = spectator_snapshot(&worker)?;
            let peer = Peer {
                slot: completed.header.slot,
                seed: 0,
                remote: Vec::new(),
            };
            eprintln!(
                "spectator: received snapshot at tick {} ({} bytes), slot {}",
                completed.header.tick,
                completed.bytes.len(),
                peer.slot
            );
            return Ok(Some((
                crate::intro::connected_start::Request::Snapshot {
                    snapshot: Box::new(completed),
                    worker,
                },
                peer,
            )));
        }
        Start::Join {
            address,
            character,
            password,
            spectate: false,
        } => {
            let selection = probe(*address)?;
            let mut open = Open::Join {
                selection,
                name: b"Client".to_vec(),
                token: *character as i8,
                release: own_release(paths),
            };
            if let Some(password) = password {
                open = open.with_password(password.as_bytes());
            }
            let worker = open_worker(open, Some(&paths.scripts))?;
            let Some(ticket) = client_lobby(&worker)? else {
                return Ok(None);
            };
            (worker, ticket)
        }
        Start::Scenario { .. } | Start::Save { .. } | Start::Skirmish { .. } => {
            return Err("not a connected start".into());
        }
    };
    let peer = Peer::from_ticket(&ticket)?;
    eprintln!(
        "lobby: started as compact slot {} of {} rows, seed {}",
        peer.slot,
        ticket
            .view
            .snapshot
            .rows
            .iter()
            .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
            .count(),
        peer.seed
    );
    Ok(Some((
        crate::intro::connected_start::Request::Fresh {
            ticket: Box::new(ticket),
            worker,
        },
        peer,
    )))
}

fn host_lobby(worker: &Handle, players: usize, ai: usize) -> Result<Option<Ticket>, String> {
    let deadline = Instant::now() + LOBBY_TIMEOUT;
    let (mut computers_added, mut started) = (false, false);
    let mut shown = None;
    loop {
        while let Some(update) = worker.poll() {
            match update {
                Update::Lobby(view) => {
                    let rows = &view.snapshot.rows;
                    let count = |kind| rows.iter().filter(|r| r.player.kind == kind).count();
                    let (humans, computers) = (count(RowKind::Human), count(RowKind::Ai));
                    if shown != Some((humans, computers)) {
                        eprintln!("lobby: {humans}/{players} humans, {computers}/{ai} computers");
                        shown = Some((humans, computers));
                    }
                    // Humans take the first open rows as they join, so the
                    // computer rows go after them.
                    if !computers_added && humans == players {
                        let open = rows
                            .iter()
                            .enumerate()
                            .filter(|(_, r)| r.player.kind == RowKind::Open)
                            .map(|(i, _)| i);
                        for row in open.take(ai) {
                            worker.action(Action::Kind(row))?;
                        }
                        computers_added = true;
                    }
                    if !started
                        && humans == players
                        && computers == ai
                        && view.snapshot.start_enabled()
                    {
                        worker.action(Action::Start)?;
                        started = true;
                    }
                }
                Update::Prepare(ticket) => return Ok(Some(ticket)),
                Update::Removed => return Ok(None),
                Update::Notice(notice) => eprintln!("lobby: {notice}"),
                Update::Refused(reason) => eprintln!("lobby: {reason}"),
                Update::Map(status) => eprintln!("lobby: map {status:?}"),
                Update::Failed(error) => return Err(error),
                Update::Probed(_) | Update::Validated => (),
                Update::Unreachable(reason) => return Err(reason),
            }
        }
        if Instant::now() > deadline {
            return Err("timed out waiting for the humans to join and ready".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Probe the host until it answers; the host may still be loading.
fn probe(address: SocketAddr) -> Result<openmt2001::network::lobby::worker::Selection, String> {
    let deadline = Instant::now() + LOBBY_TIMEOUT;
    loop {
        let probe = open_worker(Open::Probe(address), None)?;
        let result = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break Ok(selection),
                Some(Update::Failed(error) | Update::Unreachable(error)) => break Err(error),
                Some(_) => (),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        // The process owner takes one attempt at a time; retire the probe.
        drop(probe);
        match result {
            Ok(selection) => return Ok(selection),
            Err(error) if Instant::now() > deadline => {
                return Err(format!("probe {address}: {error}"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn spectator_snapshot(
    worker: &Handle,
) -> Result<openmt2001::network::snapshot_transfer::CompletedSnapshot, String> {
    let deadline = Instant::now() + LOBBY_TIMEOUT;
    loop {
        if let Some(completed) = worker.poll_snapshot() {
            return Ok(completed);
        }
        while let Some(update) = worker.poll() {
            match update {
                Update::Refused(reason) => return Err(reason),
                Update::Failed(error) => return Err(error),
                Update::Unreachable(reason) => return Err(reason),
                Update::Removed => return Err("spectator removed before snapshot".into()),
                Update::Notice(notice) => eprintln!("spectator: {notice}"),
                _ => (),
            }
        }
        if Instant::now() > deadline {
            return Err("timed out waiting for spectator snapshot".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn client_lobby(worker: &Handle) -> Result<Option<Ticket>, String> {
    let deadline = Instant::now() + LOBBY_TIMEOUT;
    let mut readied = false;
    let mut needs_ready = false;
    loop {
        while let Some(update) = worker.poll() {
            match update {
                Update::Lobby(view) => {
                    let row = view.snapshot.local_row(view.local_peer);
                    if !readied && row.is_some_and(|row| !view.snapshot.rows[row].player.ready) {
                        needs_ready = true;
                    }
                }
                Update::Prepare(ticket) => return Ok(Some(ticket)),
                Update::Removed => return Ok(None),
                Update::Notice(notice) => eprintln!("lobby: {notice}"),
                // The host plays another version: this peer cannot join.
                Update::Refused(reason) => return Err(reason),
                // With no one to ask, a headless player accepts the overwrite.
                Update::Map(MapStatus::Overwrite) => {
                    eprintln!("lobby: local map differs from the host's; downloading it");
                    worker.download_map()?;
                }
                Update::Map(MapStatus::WriteFailed) => {
                    return Err("cannot write the downloaded map".into());
                }
                Update::Map(status) => eprintln!("lobby: map {status:?}"),
                Update::Failed(error) => return Err(error),
                Update::Probed(_) | Update::Validated => (),
                Update::Unreachable(reason) => return Err(reason),
            }
        }
        // Drain terminal updates before acting on a queued older lobby view.
        // If removal races this send, its update still determines a clean exit;
        // a temporarily full action queue can also be retried on the next pass.
        if needs_ready && worker.action(Action::Ready).is_ok() {
            readied = true;
            needs_ready = false;
        }
        if Instant::now() > deadline {
            return Err("timed out waiting for the host to start".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Eight bytes of SHA-256, as hex.
fn digest(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One hourly line: day, clock, Total tick and a digest per shared tag.
pub fn hour_line(day: u32, hour: u32, tick: u32, shared: &[(u16, Vec<u8>)]) -> String {
    let tags: Vec<String> = shared
        .iter()
        .map(|(tag, bytes)| format!("\"{tag}\":\"{}\"", digest(bytes)))
        .collect();
    format!(
        "{{\"day\":{day},\"clock\":\"{hour:02}:00\",\"tick\":{tick},\"shared\":{{{}}}}}",
        tags.join(",")
    )
}

/// One line per 0x481520 comparison the host made.
pub fn sample_line(comparison: &Comparison) -> String {
    let result = if !comparison.local {
        "\"no local sample\"".to_owned()
    } else if comparison.differences.is_empty() {
        "\"match\"".to_owned()
    } else {
        let differences: Vec<String> = comparison
            .differences
            .iter()
            .map(|d| {
                format!(
                    "{{\"field\":\"{:?}\",\"local\":{},\"remote\":{}}}",
                    d.field, d.local, d.remote
                )
            })
            .collect();
        format!("\"desync\",\"differences\":[{}]", differences.join(","))
    };
    format!(
        "{{\"sample\":{},\"player\":{},\"result\":{result}}}",
        comparison.tick, comparison.sender
    )
}

fn report_hour(
    host: &crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
    shared_dir: Option<&std::path::Path>,
    out: &mut dyn Write,
) -> Result<(), String> {
    // A V2 save, and so a capture, is refused while an auction's bidding
    // scene is being built. Both peers are then in the same auction phase;
    // the hour is printed without tags and the comparison skips it.
    let game_mode = session.world.clock.timing[5];
    let tagged: Vec<_> = match crate::intro::connected_start::shared_state_with(
        session,
        image,
        game_mode,
        host.auction_save_state(),
    ) {
        Ok(shared) => crate::intro::connected_start::SHARED_TAGS
            .into_iter()
            .zip(shared)
            .collect(),
        Err(error) if session.world.auction.controller.reference != 0 => {
            eprintln!("hour capture skipped during an auction: {error}");
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    let clock = &session.world.clock;
    if let Some(dir) = shared_dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (tag, bytes) in &tagged {
            let path = dir.join(format!("{}-{tag}.bin", clock.timing[0]));
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    line(
        out,
        &hour_line(clock.calendar[4], clock.hour(), clock.timing[0], &tagged),
    )
}

/// Auction lifecycle observations, including turns belonging to other peers.
#[derive(Default)]
struct Auctions {
    sequence: u32,
    phase: Option<&'static str>,
}

impl Auctions {
    /// Observe the gameplay controller, rather than the local turn buttons:
    /// every peer sees bidding even when another player has the turn.
    fn report(
        &mut self,
        controller: &openmt2001::ai_messages::offers::auction::admission::Controller,
        tick: u32,
        out: &mut dyn Write,
    ) -> Result<(), String> {
        let record = &controller.record;
        let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let phase = if controller.reference != 0 && record[0x7c] != 0 {
            if word(0x60) == u32::MAX && record[0x70] == 0 {
                "bidding"
            } else {
                "settling"
            }
        } else if self.phase.is_some() && controller.active_count == 0 {
            "resolved"
        } else {
            return Ok(());
        };
        if self.phase == Some(phase) {
            return Ok(());
        }
        if self.phase.is_none() {
            self.sequence += 1;
        }
        line(
            out,
            &format!(
                "{{\"tick\":{tick},\"auction\":\"{phase}\",\"auction_id\":{},\"category\":{},\"winner\":{},\"amount\":{}}}",
                self.sequence,
                word(4),
                word(0x60) as i32,
                word(0x6c),
            ),
        )?;
        self.phase = if phase == "resolved" {
            None
        } else {
            Some(phase)
        };
        Ok(())
    }
}

/// Host-side view of the comparisons made so far.
#[derive(Default)]
struct Samples {
    seen: u64,
    differences: u64,
    /// Senders whose sample for the final tick has been compared.
    finished: Vec<u8>,
    /// Last observed adapter role, retained after a result closes the link.
    host: bool,
    promoted_at: Option<u32>,
    result_kind: Option<String>,
}
impl Samples {
    fn report(
        &mut self,
        session: &crate::fresh_city::Session<'_>,
        target: u32,
        out: &mut dyn Write,
    ) -> Result<(), String> {
        let Some(connection) = &session.connected else {
            return Ok(());
        };
        let host = connection.commands.is_host();
        if host && !self.host && self.promoted_at.is_none() {
            let tick = session.world.clock.timing[0];
            self.promoted_at = Some(tick);
            line(
                out,
                &format!("{{\"tick\":{tick},\"role\":\"host\",\"event\":\"promoted\"}}"),
            )?;
        }
        self.host = host;
        let comparisons = &connection.synchronization.samples.comparisons;
        for comparison in comparisons.since(self.seen) {
            line(out, &sample_line(comparison))?;
            self.differences += comparison.differences.len() as u64;
            if comparison.tick == target && !self.finished.contains(&comparison.sender) {
                self.finished.push(comparison.sender);
            }
        }
        self.seen = comparisons.count;
        Ok(())
    }

    fn summary(&self, end: &End, tick: u32) -> String {
        let outcome = match end {
            End::Menu => "returned to menu",
            End::Result { .. } => "result shown",
            End::Ticks if self.promoted_at.is_some() => "promoted",
            End::Ticks => "tick budget reached",
            End::Quit => "quit",
            _ => "stopped",
        };
        let promotion = self
            .promoted_at
            .map_or(String::new(), |tick| format!(",\"promoted_at\":{tick}"));
        let result = self
            .result_kind
            .as_ref()
            .map_or(String::new(), |kind| format!(",\"result_kind\":\"{kind}\""));
        format!(
            "{{\"peer\":\"{}\",\"tick\":{tick},\"outcome\":\"{outcome}\"{promotion}{result}}}",
            if self.host { "host" } else { "client" }
        )
    }
}

/// Authority can change while a connected session is being pumped.
fn is_host(session: &crate::fresh_city::Session<'_>) -> bool {
    session
        .connected
        .as_ref()
        .is_some_and(|link| link.commands.is_host())
}

/// Advance one connected peer to the tick budget, then end together: the
/// host waits until it has compared every client's sample for the final
/// tick, and each client stays connected until the host has left.
pub fn advance(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    options: &Options,
    peer: &Peer,
    out: &mut dyn Write,
) -> Result<End, String> {
    for &(slot, cash) in &options.starting_cash {
        session
            .world
            .ledgers
            .players
            .get_mut(slot)
            .ok_or("starting cash slot absent from roster")?
            .cash = cash;
    }
    if !options.starting_cash.is_empty() {
        session.roster.publish_accounts(&session.world.city)?;
    }
    let start = session.world.clock.timing[0];
    let target = start.saturating_add(options.ticks);
    let role = if session
        .connected
        .as_ref()
        .is_some_and(|link| link.commands.is_spectator())
    {
        "spectator"
    } else if is_host(session) {
        "host"
    } else {
        "client"
    };
    line(
        out,
        &format!(
            "{{\"connected\":\"{role}\",\"slot\":{},\"seed\":{}}}",
            peer.slot, peer.seed
        ),
    )?;
    report_hour(
        host,
        session,
        assets.image,
        options.shared_dir.as_deref(),
        out,
    )?;
    let mut samples = Samples {
        host: is_host(session),
        ..Samples::default()
    };
    let mut script = options.actions.clone().map(super::actions::Runner::new);
    let mut last_tick = start;
    let mut last_hour = session.world.clock.hour();
    let mut moved = Instant::now();
    let mut still = 0;
    let mut responder = super::Responder::default();
    let mut auctions = Auctions::default();
    let end = loop {
        if session.world.clock.timing[0] >= target {
            break finish(host, session, assets, peer, target, &mut samples, out)?;
        }
        if options
            .quit_at
            .is_some_and(|tick| session.world.clock.timing[0] >= tick)
        {
            break quit(host, session, assets);
        }
        let frame_started = Instant::now();
        #[cfg(test)]
        let receive_ready_before = CEILING_TEST.with_borrow(|test| test.is_some())
            && session.connected.as_ref().unwrap().commands.late_ready();
        host.frame(session, assets, options.frame_ms);
        // A closed barrier asks the session worker to resynchronize its
        // process clock (0x4ebaa0); virtual frame time has nothing to rebase.
        host.synchronize_time = false;
        samples.report(session, target, out)?;
        auctions.report(
            &session.world.auction.controller,
            session.world.clock.timing[0],
            out,
        )?;
        if let Some(error) = &host.failure {
            break End::Failure(error.clone());
        }
        match respond(host, session, assets, options, &mut responder, out)? {
            Some(End::Result { context }) => {
                break play_result(host, session, assets, context, &mut samples, out)?;
            }
            Some(end) => break end,
            None => (),
        }
        #[cfg(test)]
        CEILING_TEST.with_borrow(|progress| {
            if let Some(progress) = progress {
                use std::sync::atomic::Ordering;
                let tick = session.world.clock.timing[0];
                if is_host(session) && tick == 1000 {
                    let deadline = Instant::now() + Duration::from_secs(30);
                    while progress.load(Ordering::SeqCst) < 1025 {
                        assert!(Instant::now() < deadline, "client never reached its granted ceiling");
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    // Sent behind the last grant, so the paused client must
                    // take them all before it reads the next one. They name
                    // the host's row, which a client discards.
                    let link = session.connected.as_ref().unwrap();
                    for index in 0..CEILING_BURST.replace(0) {
                        let packet = openmt2001::player_messages::descriptor(
                            [-1, 0, 0x31, index, 0, 0, 0, 0],
                            0,
                            [0; 48],
                        );
                        link.commands
                            .send_player_message(
                                &link.worker,
                                openmt2001::player_messages::Route::NetworkRecipient { slot: 1 },
                                &packet,
                            )
                            .unwrap();
                    }
                } else if !is_host(session) {
                    progress.store(tick, Ordering::SeqCst);
                    if tick < 950 { std::thread::sleep(Duration::from_millis(2)); }
                    assert!(
                        !receive_ready_before || !session.connected.as_ref().unwrap().commands.late_ready(),
                        "Host::frame left a receive-time command behind its disabled logic timer at {tick}"
                    );
                }
            }
        });
        // The local human's scripted clicks, between frames as the session
        // worker takes the interface's requests.
        if let Some(script) = &mut script {
            let tick = session.world.clock.timing[0];
            let played = script.run_due(
                tick,
                |action| super::connected_actions::apply(host, session, assets, action),
                |text| line(out, text),
            );
            if let Err(error) = played {
                break End::Failure(error);
            }
        }
        if session.connected_host_lost_at_ceiling() && !host.running {
            break End::Menu;
        }
        let tick = session.world.clock.timing[0];
        if tick == last_tick {
            // Waiting for a peer: the startup barrier, or a client at its
            // tick ceiling. Yield the core instead of spinning.
            still += 1;
            if moved.elapsed() > STALL {
                break End::Stalled { frames: still };
            }
            std::thread::sleep(Duration::from_micros(500));
            continue;
        }
        (still, moved) = (0, Instant::now());
        let pace = Duration::from_millis(u64::from(options.pace_ms));
        if let Some(rest) = pace.checked_sub(frame_started.elapsed()) {
            std::thread::sleep(rest);
        }
        let report = match options.every {
            Some(every) => (tick - start) / every != (last_tick - start) / every,
            None => session.world.clock.hour() != last_hour,
        };
        last_tick = tick;
        last_hour = session.world.clock.hour();
        if report {
            report_hour(
                host,
                session,
                assets.image,
                options.shared_dir.as_deref(),
                out,
            )?;
        }
    };
    let end = match end {
        End::Ticks | End::Result { .. } | End::Menu if samples.differences > 0 => End::Desync {
            count: samples.differences,
        },
        end => end,
    };
    if let Some(script) = &script {
        line(out, &script.summary_line())?;
    }
    line(out, &samples.summary(&end, session.world.clock.timing[0]))?;
    if matches!(end, End::Result { .. })
        && let Some(path) = &options.hold_result
    {
        while !path.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(end)
}

/// Options > Quit > Yes, as the windowed game answers it (0x49e940 ->
/// 0x4ba1d0 with completed=0). The finish closes this peer's transport, so
/// the other peers see it leave: the authority removes a client that quits,
/// and the clients of a host that quits lose their host.
fn quit(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
) -> End {
    let reply = openmt2001::human_dialog::Reply {
        callback: openmt2001::human_dialog::quit::CITY_CALLBACK,
        context: 0,
        button: 0,
    };
    let quit = host
        .options(&mut session.world.pause, &mut session.hooks.timers, true)
        .and_then(|()| host.human_dialog_reply(session, assets, reply));
    match quit {
        Err(error) => End::Failure(error),
        Ok(()) if session.connected.is_some() => {
            End::Failure("Options > Quit left the game connected".into())
        }
        Ok(()) => End::Quit,
    }
}

/// A result reached every peer at the same tick (kind 9 then kind 10 at
/// Total+25). Play it out as the windowed game does: answer the 0x48b490
/// modal, run the win or lose sequence to its `Game.End`, and finish
/// (0x4ba1d0) through final statistics, which closes a still-connected
/// peer's transport. The host closes last: it first waits until each
/// client's connection has ended, either at that client's own removal
/// (0x48ca40 -> 0x4e1db0) or at its own `Game.End`.
fn play_result(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    context: u32,
    samples: &mut Samples,
    out: &mut dyn Write,
) -> Result<End, String> {
    let tick = session.world.clock.timing[0];
    let deadline = Instant::now() + STALL;
    while let Some(link) = session
        .connected
        .as_ref()
        .filter(|link| link.commands.is_host())
    {
        if link
            .worker
            .gameplay_owner()
            .connections_ended(link.binding)
            .map_err(|error| error.to_string())?
        {
            break;
        }
        if let Err(error) = host.pump_connected_synchronization(session, assets) {
            return Ok(End::Failure(error));
        }
        samples.report(session, tick, out)?;
        if Instant::now() > deadline {
            return Ok(End::Failure(
                "a client stayed connected after the result".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let reply = openmt2001::human_dialog::Reply {
        callback: 0x48b490,
        context,
        button: 0,
    };
    let sequence = host
        .human_dialog_reply(session, assets, reply)
        .and_then(|()| host.dispatch_result_event(session, assets, "FlybyEnded"))
        .and_then(|()| host.dispatch_result_event(session, assets, "CutSceneEnded"))
        .and_then(|()| host.complete_result_sequence(session));
    let sequence = match sequence {
        Ok(sequence) => sequence,
        Err(error) => return Ok(End::Failure(error)),
    };
    if session.connected.is_some() {
        return Ok(End::Failure("the result left the game connected".into()));
    }
    line(
        out,
        &format!(
            "{{\"tick\":{tick},\"result\":{context},\"sequence\":\"{sequence:?}\",\"statistics\":{}}}",
            host.status(session).stats.is_some()
        ),
    )?;
    samples.result_kind = Some(format!("{sequence:?}"));
    Ok(End::Result { context })
}

/// Keep the link serviced without advancing the city until both sides are
/// done. Only network maintenance runs: no frame, so no logic tick.
fn finish(
    host: &mut crate::live_host::Host,
    session: &mut crate::fresh_city::Session<'_>,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
    peer: &Peer,
    target: u32,
    samples: &mut Samples,
    out: &mut dyn Write,
) -> Result<End, String> {
    if session
        .connected
        .as_ref()
        .is_some_and(|link| link.commands.is_spectator())
    {
        return Ok(End::Ticks);
    }
    let deadline = Instant::now() + STALL;
    let was_host = is_host(session);
    loop {
        let pumped = host.pump_connected_synchronization(session, assets);
        // This peer already completed its budget. If the original authority
        // now closes, promotion needs no further ticks or final samples.
        if !was_host && is_host(session) {
            return Ok(End::Ticks);
        }
        samples.report(session, target, out)?;
        // The host closing after this client's end is the normal end; the
        // session reports it as a lost host (0x4e2740) rather than an error.
        if !is_host(session) && session.connected_host_lost() {
            return Ok(End::Ticks);
        }
        match pumped {
            // The host closing after this client's end is the normal end.
            Err(_) if !is_host(session) => return Ok(End::Ticks),
            Err(error) => {
                return Ok(End::Failure(format!(
                    "a peer left before its final sample: {error}"
                )));
            }
            Ok(_) => (),
        }
        // A client whose player the authority removed (kind 10 after its
        // connection ended, 0x450670) sends no final sample.
        let departed = |slot: &u8| {
            session
                .roster
                .manager
                .players
                .get(usize::from(*slot))
                .is_some_and(|player| player.bytes.get(0x10) == Some(&0))
        };
        if is_host(session)
            && peer
                .remote
                .iter()
                .all(|s| samples.finished.contains(s) || departed(s))
        {
            return Ok(End::Ticks);
        }
        if Instant::now() > deadline {
            return Ok(End::Failure(if is_host(session) {
                "a client never sent its final sample".into()
            } else {
                "the host never closed the game".into()
            }));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One hourly line read back from a peer's output.
#[derive(Debug, PartialEq, Eq)]
struct Hour<'a> {
    day: u32,
    clock: &'a str,
    tick: u32,
    shared: Vec<(&'a str, &'a str)>,
}
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("\"{name}\":");
    let rest = &line[line.find(&key)? + key.len()..];
    match rest.strip_prefix('"') {
        Some(text) => text.split('"').next(),
        None => rest.split([',', '}']).next(),
    }
}
fn hour(line: &str) -> Option<Hour<'_>> {
    let shared = &line[line.find("\"shared\":{")? + 10..];
    let shared = shared.strip_suffix("}}")?;
    let shared = shared
        .split(',')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (tag, value) = pair.split_once(':')?;
            Some((tag.trim_matches('"'), value.trim_matches('"')))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Hour {
        day: field(line, "day")?.parse().ok()?,
        clock: field(line, "clock")?,
        tick: field(line, "tick")?.parse().ok()?,
        shared,
    })
}
fn hours(log: &str) -> Vec<Hour<'_>> {
    log.lines().filter_map(hour).collect()
}
/// The Total ticks a peer ran, from its final `{"end":…,"ticks":N}` line.
fn end_ticks(log: &str) -> Option<u32> {
    log.lines()
        .rev()
        .find(|line| line.starts_with("{\"end\":"))
        .and_then(|line| field(line, "ticks")?.parse().ok())
}

fn end_reason(log: &str) -> Option<&str> {
    log.lines()
        .rev()
        .find(|line| line.starts_with("{\"end\":"))
        .and_then(|line| field(line, "end"))
}

/// The tick of the `{"tick":…,"result":…}` line a peer prints once it has
/// played a result out (`play_result`).
fn result_tick(log: &str) -> Option<u32> {
    log.lines()
        .find(|line| line.starts_with("{\"tick\":") && line.contains("\"result\":"))
        .and_then(|line| field(line, "tick")?.parse().ok())
}

/// Compare a host's output with each client's, hour by hour: the same hours
/// at the same Total tick with the same digest for every shared tag, no
/// desync sample on the host, and a clean end on every peer. Returns the
/// summary line, or the first problem found.
#[cfg(test)]
pub fn compare_logs(host: &str, clients: &[&str]) -> Result<String, String> {
    compare_logs_with(host, clients, &[])
}

/// `compare_logs` for a run in which peers numbered in `lost` (0 is the host)
/// were cut off on purpose. Compare through the lost peer's last hour;
/// surviving clients must finish, including after the host's cut.
pub fn compare_logs_with(host: &str, clients: &[&str], lost: &[usize]) -> Result<String, String> {
    if clients.is_empty() || lost.iter().any(|peer| *peer > clients.len()) {
        return Err("--lost needs a peer number from 0 (host) to the last client".into());
    }
    let host_cut = lost.contains(&0);
    if host_cut && (1..=clients.len()).all(|peer| lost.contains(&peer)) {
        return Err("host loss needs at least one surviving client".into());
    }
    let host_hours = hours(host);
    let (first, last) = match (host_hours.first(), host_hours.last()) {
        (Some(first), Some(last)) => (first, last),
        _ => return Err("the host printed no hourly lines".into()),
    };
    let mut ticks = Vec::new();
    let mut outcomes = Vec::new();
    let mut skipped = 0;
    for (index, client) in clients.iter().enumerate() {
        let name = format!("client {}", index + 1);
        let client_hours = hours(client);
        let cut = lost.contains(&(index + 1));
        let printed = client_hours.last().map(|h| h.tick);
        for expected in &host_hours {
            if cut && printed.is_none_or(|last| expected.tick > last) {
                break;
            }
            let Some(actual) = client_hours
                .iter()
                .find(|h| (h.day, h.clock) == (expected.day, expected.clock))
            else {
                return Err(format!(
                    "{name} has no line for day {} {}",
                    expected.day, expected.clock
                ));
            };
            let at = format!(
                "day {} {} (host tick {}, {name} tick {})",
                expected.day, expected.clock, expected.tick, actual.tick
            );
            if actual.tick != expected.tick {
                return Err(format!("first divergent hour: {at}: Total tick differs"));
            }
            // An hour captured during an auction carries no tags (see
            // `report_hour`); only its tick is compared.
            if expected.shared.is_empty() || actual.shared.is_empty() {
                skipped += 1;
                continue;
            }
            if let Some(((tag, _), _)) = expected
                .shared
                .iter()
                .zip(&actual.shared)
                .find(|(left, right)| left != right)
            {
                return Err(format!("first divergent hour: {at}: shared tag {tag}"));
            }
            if expected.shared.len() != actual.shared.len() {
                return Err(format!(
                    "first divergent hour: {at}: shared tag lists differ"
                ));
            }
        }
        match end_reason(client) {
            _ if cut => (),
            Some("ticks" | "returned to menu") if host_cut => (),
            Some(reason) if host_cut && reason.starts_with("result ") => {
                if result_tick(client).is_none() {
                    return Err(format!("{name} did not report the result tick"));
                }
            }
            Some("ticks") if !end_reason(host).is_some_and(|r| r.starts_with("result ")) => (),
            // A result must reach every peer at the host's tick.
            Some(reason) if reason.starts_with("result ") && end_reason(host) == Some(reason) => {
                let (expected, actual) = (result_tick(host), result_tick(client));
                if expected.is_none() || actual != expected {
                    return Err(format!(
                        "{name} played the result out at tick {actual:?}, the host at {expected:?}"
                    ));
                }
            }
            Some(reason) => return Err(format!("{name} ended with {reason}")),
            None => return Err(format!("{name} did not finish")),
        }
        // A peer that finished reports the tick it reached; a client cut off
        // on purpose, its last hour.
        let reached = match end_ticks(client) {
            Some(ran) if !cut => first.tick + ran,
            _ => client_hours.last().map_or(0, |h| h.tick),
        };
        ticks.push(format!("{name} tick {reached}"));
        if host_cut && !cut {
            let summary = client
                .lines()
                .rev()
                .find(|line| line.starts_with("{\"peer\":"));
            let promotion = summary.and_then(|line| field(line, "promoted_at"));
            let kind = summary.and_then(|line| field(line, "result_kind"));
            let outcome = match end_reason(client) {
                Some("returned to menu") => "returned to menu".to_owned(),
                Some(reason) if reason.starts_with("result ") => {
                    let kind = kind
                        .or_else(|| {
                            client.lines().find_map(|line| {
                                line.starts_with("{\"tick\":")
                                    .then(|| field(line, "sequence"))
                                    .flatten()
                            })
                        })
                        .ok_or_else(|| format!("{name} did not report the result kind"))?;
                    format!("result shown ({kind}, {reason})")
                }
                _ => "tick budget reached".to_owned(),
            };
            let promotion =
                promotion.map_or(String::new(), |tick| format!("promoted at tick {tick}, "));
            outcomes.push(format!("; {name} {promotion}{outcome} at tick {reached}"));
        }
    }
    // A promoted client becomes the comparison authority. Its desyncs must
    // fail the soak just as those printed by the original host do.
    for (index, log) in std::iter::once(host)
        .chain(clients.iter().copied())
        .enumerate()
    {
        if let Some(desync) = log
            .lines()
            .find(|line| line.starts_with("{\"sample\":") && line.contains("\"desync\""))
        {
            let peer = if index == 0 {
                "the host".to_owned()
            } else {
                format!("client {index}")
            };
            return Err(format!("{peer} reported a desync: {desync}"));
        }
    }
    if host_cut {
        let mut remaining: Vec<_> = clients.iter().enumerate().collect();
        remaining.sort_by_key(|(i, log)| {
            if lost.contains(&(i + 1)) {
                hours(log).last().map_or(0, |h| h.tick)
            } else {
                u32::MAX
            }
        });
        if let Some(((reference_index, reference), others)) = remaining.split_first()
            && !others.is_empty()
        {
            let other_logs: Vec<_> = others.iter().map(|(_, log)| **log).collect();
            let remaining_lost: Vec<_> = remaining
                .iter()
                .enumerate()
                .filter(|(_, (i, _))| lost.contains(&(i + 1)))
                .map(|(i, _)| i)
                .collect();
            compare_logs_with(reference, &other_logs, &remaining_lost).map_err(|error| {
                format!(
                    "survivors after host loss (reference client {}): {error}",
                    reference_index + 1
                )
            })?;
        }
    }
    let samples: Vec<_> = host
        .lines()
        .filter(|line| line.starts_with("{\"sample\":"))
        .collect();
    let result = match end_reason(host) {
        _ if host_cut => format!("; host lost{}", outcomes.join("")),
        Some("ticks") => String::new(),
        Some(reason) if reason.starts_with("result ") => format!(
            "; {reason} at tick {} on every peer",
            result_tick(host).unwrap_or_default()
        ),
        Some(reason) => return Err(format!("the host ended with {reason}")),
        None => return Err("the host did not finish".into()),
    };
    let matched = samples.iter().filter(|l| l.contains("\"match\"")).count();
    let reached = end_ticks(host).map_or(last.tick, |ran| first.tick + ran);
    let days = (reached - first.tick) / super::TICKS_PER_DAY;
    let skipped = match skipped {
        0 => String::new(),
        n => format!(
            "; {n} hour{} captured during an auction, tick only",
            if n == 1 { "" } else { "s" }
        ),
    };
    Ok(format!(
        "{days} day{} in sync (host tick {}, {}; {matched} of {} samples compared and matched{skipped}{result})",
        if days == 1 { "" } else { "s" },
        reached,
        ticks.join(", "),
        samples.len()
    ))
}

/// `game headless --compare HOST_LOG CLIENT_LOG…`: print `compare_logs`.
pub fn compare_main(arguments: &[String]) -> i32 {
    // Leading `--lost N` options name peers cut off on purpose (host is 0).
    let mut lost = Vec::new();
    let mut paths = arguments;
    while let [flag, number, rest @ ..] = paths
        && flag == "--lost"
    {
        match number.parse() {
            Ok(n) => lost.push(n),
            Err(_) => {
                eprintln!("--lost needs a peer number (0 is the host)");
                return 2;
            }
        }
        paths = rest;
    }
    let lost = &lost[..];
    let read = |path: &String| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let logs = match paths.iter().map(read).collect::<Result<Vec<_>, _>>() {
        Ok(logs) if logs.len() >= 2 => logs,
        Ok(_) => {
            eprintln!("usage: game headless --compare HOST_LOG CLIENT_LOG...");
            return 2;
        }
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    let clients: Vec<&str> = logs[1..].iter().map(String::as_str).collect();
    match compare_logs_with(&logs[0], &clients, lost) {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(problem) => {
            println!("{problem}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_headless_guest_leaves_the_lobby_successfully() {
        for ready in [false, true] {
            let host = Handle::open_isolated(
                Open::Host {
                    address: "127.0.0.1:0".parse().unwrap(),
                    snapshot: Snapshot::host(
                        Settings {
                            name: b"Synthetic".to_vec(),
                            level: 300001,
                            parameter_bits: 2000f32.to_bits(),
                            difficulty: 0,
                            map: b"default".to_vec(),
                            map_checksum: 0,
                            release: openmt2001::executable::release::Release::V1_4,
                        },
                        b"Host".to_vec(),
                        0,
                    )
                    .unwrap(),
                    token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
                },
                None,
            )
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(30);
            let address = loop {
                if let Some(Update::Lobby(view)) = host.poll() {
                    break view.address;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            };
            let (session, snapshot) =
                openmt2001::network::transport::probe(address, Duration::from_secs(30)).unwrap();
            let client = Handle::open_isolated(
                Open::Join {
                    selection: openmt2001::network::lobby::worker::Selection {
                        address,
                        session,
                        snapshot,
                    },
                    name: b"Guest".to_vec(),
                    token: 1,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap();
            if !ready {
                // Leave the admitted view queued before the host removes this
                // unready guest, so Ready must not fail ahead of Removed.
                while client.chat_view().is_none() {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let remove = std::thread::spawn(move || {
                loop {
                    if let Some(Update::Lobby(view)) = host.poll()
                        && view.snapshot.rows[1].peer.is_some()
                        && (!ready || view.snapshot.rows[1].player.ready)
                    {
                        host.action(Action::Kind(1)).unwrap();
                        // Keep the host alive until the client completes cleanup.
                        return host;
                    }
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            if !ready {
                while client.gameplay_owner().phase() != Ok(openmt2001::network::Phase::Stopped) {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            assert!(client_lobby(&client).unwrap().is_none());
            let _host = remove.join().unwrap();
            assert!(client.validate().is_err());
        }
    }
    use openmt2001::network::synchronization::{Field, Mismatch};

    #[test]
    fn auction_lifecycle_reports_bidding_settlement_and_one_closure() {
        use openmt2001::ai_messages::offers::auction::admission::Controller;
        let mut controller = Controller {
            record: [0; 0x158],
            reference: 0x7f4758,
            active_count: 1,
        };
        controller.record[4..8].copy_from_slice(&1u32.to_le_bytes());
        controller.record[0x60..0x64].copy_from_slice(&u32::MAX.to_le_bytes());
        controller.record[0x7c] = 1;
        let mut auctions = Auctions::default();
        let mut out = Vec::new();
        auctions.report(&controller, 1000, &mut out).unwrap();
        auctions.report(&controller, 1000, &mut out).unwrap();
        controller.record[0x60..0x64].copy_from_slice(&1u32.to_le_bytes());
        auctions.report(&controller, 1000, &mut out).unwrap();
        controller.record[0x7c] = 0;
        controller.active_count = 0;
        auctions.report(&controller, 1001, &mut out).unwrap();
        auctions.report(&controller, 1002, &mut out).unwrap();
        let log = String::from_utf8(out).unwrap();
        assert_eq!(log.lines().count(), 3);
        assert!(
            log.lines()
                .next()
                .unwrap()
                .contains("\"auction\":\"bidding\"")
        );
        assert!(log.contains("\"auction\":\"settling\""));
        assert_eq!(log.matches("\"auction\":\"resolved\"").count(), 1);
        assert!(log.contains("\"auction_id\":1,\"category\":1,\"winner\":1"));
    }

    #[test]
    fn hour_and_sample_lines_have_the_documented_shape() {
        let line = hour_line(2, 9, 15000, &[(2, b"abc".to_vec()), (18, vec![])]);
        assert_eq!(
            line,
            "{\"day\":2,\"clock\":\"09:00\",\"tick\":15000,\"shared\":{\"2\":\"ba7816bf8f01cfea\",\"18\":\"e3b0c44298fc1c14\"}}"
        );
        let mut comparison = Comparison {
            sender: 1,
            tick: 400,
            local: true,
            differences: vec![],
        };
        assert_eq!(
            sample_line(&comparison),
            "{\"sample\":400,\"player\":1,\"result\":\"match\"}"
        );
        comparison.differences.push(Mismatch {
            sender: 1,
            tick: 400,
            field: Field::People,
            local: 3,
            remote: 4,
        });
        assert_eq!(
            sample_line(&comparison),
            "{\"sample\":400,\"player\":1,\"result\":\"desync\",\"differences\":[{\"field\":\"People\",\"local\":3,\"remote\":4}]}"
        );
        comparison.local = false;
        assert!(sample_line(&comparison).ends_with("\"result\":\"no local sample\"}"));
    }

    #[test]
    fn started_roster_gives_compact_slots_and_remote_humans() {
        use openmt2001::network::{
            Row,
            lobby::{Slot, worker::View},
        };
        let mut snapshot = Snapshot::host(
            Settings {
                name: b"Headless".to_vec(),
                level: 300000,
                parameter_bits: 3000f32.to_bits(),
                difficulty: 1,
                map: b"empty.lua".to_vec(),
                map_checksum: 0,
                release: openmt2001::executable::release::Release::V1_4,
            },
            b"Host".to_vec(),
            4,
        )
        .unwrap();
        let row = |kind, token, peer| Slot {
            player: Row {
                kind,
                token,
                ready: true,
                name: b"Row".to_vec(),
            },
            peer,
            difficulty: 0,
        };
        snapshot.rows[1] = row(RowKind::Human, 0, Some(3));
        snapshot.rows[3] = row(RowKind::Ai, 1, None);
        snapshot.rows[4] = row(RowKind::Human, 2, Some(5));
        let ticket = |local_peer| Ticket {
            view: View {
                snapshot: snapshot.clone(),
                local_peer,
                host: local_peer == 0,
                address: "127.0.0.1:2300".parse().unwrap(),
            },
            seed: 7,
            expected: None,
        };
        let host = Peer::from_ticket(&ticket(0)).unwrap();
        assert_eq!((host.slot, host.seed), (0, 7));
        assert_eq!(host.remote, [1, 3]);
        let client = Peer::from_ticket(&ticket(5)).unwrap();
        assert_eq!(client.slot, 3);
        assert_eq!(client.remote, [0, 1]);
        assert!(Peer::from_ticket(&ticket(4)).is_err());
    }

    fn log(lines: &[String], end: &str) -> String {
        let mut text = String::from("{\"connected\":\"host\",\"slot\":0,\"seed\":1}\n");
        for line in lines {
            text += line;
            text += "\n";
        }
        text + &format!("{{\"end\":\"{end}\",\"ticks\":15000}}\n")
    }
    fn day(change: Option<(u32, u16)>) -> Vec<String> {
        (0..=24)
            .map(|h| {
                let tick = h * 625;
                let shared: Vec<_> = [2u16, 3, 18]
                    .into_iter()
                    .map(|tag| {
                        let mut bytes = vec![tag as u8; 4];
                        if change.is_some_and(|(at, t)| tick >= at && t == tag) {
                            bytes[0] ^= 1;
                        }
                        (tag, bytes)
                    })
                    .collect();
                hour_line(1 + (9 + h) / 24, (9 + h) % 24, tick, &shared)
            })
            .collect()
    }

    #[test]
    fn compare_reports_sync_or_the_first_divergent_hour_and_tag() {
        let sample = "{\"sample\":200,\"player\":1,\"result\":\"match\"}".to_owned();
        let mut host_lines = day(None);
        host_lines.insert(1, sample.clone());
        let host = log(&host_lines, "ticks");
        assert_eq!(
            compare_logs(&host, &[&log(&day(None), "ticks")]),
            Ok("1 day in sync (host tick 15000, client 1 tick 15000; 1 of 1 samples compared and matched)".into())
        );
        // Tag 3 diverges from 03:00 on day 2 (tick 11250).
        let divergent = log(&day(Some((11250, 3))), "ticks");
        assert_eq!(
            compare_logs(&host, &[&divergent]),
            Err("first divergent hour: day 2 03:00 (host tick 11250, client 1 tick 11250): shared tag 3".into())
        );
        let short = log(&day(None)[..10], "failure: Host connection ended");
        assert_eq!(
            compare_logs(&host, &[&short]),
            Err("client 1 has no line for day 1 19:00".into())
        );
        let stopped = log(&day(None), "failure: lost");
        assert_eq!(
            compare_logs(&host, &[&stopped]),
            Err("client 1 ended with failure: lost".into())
        );
        let mut late = day(None);
        late[4] = late[4].replace("\"tick\":2500", "\"tick\":2501");
        assert!(
            compare_logs(&host, &[&log(&late, "ticks")])
                .unwrap_err()
                .ends_with("day 1 13:00 (host tick 2500, client 1 tick 2501): Total tick differs")
        );
        let mut desync = host_lines.clone();
        desync
            .push("{\"sample\":400,\"player\":1,\"result\":\"desync\",\"differences\":[]}".into());
        assert!(
            compare_logs(
                &log(&desync, "desync 1 differences"),
                &[&log(&day(None), "ticks")]
            )
            .unwrap_err()
            .starts_with("the host reported a desync")
        );
        assert!(compare_logs("", &[&host]).is_err());
        // A client cut off on purpose must agree up to its last line, and
        // need not finish; a divergence before its cut still fails.
        assert!(compare_logs_with(&host, &[&short], &[1]).is_ok());
        let cut_divergent = log(
            &day(Some((2500, 3)))[..10],
            "failure: Host connection ended",
        );
        assert!(
            compare_logs_with(&host, &[&cut_divergent], &[1])
                .unwrap_err()
                .ends_with("shared tag 3")
        );
    }

    #[test]
    fn a_result_must_reach_every_peer_at_the_same_tick() {
        let result = |tick: u32, sequence: &str| {
            let mut lines = day(None);
            lines.push(format!(
                "{{\"tick\":{tick},\"result\":0,\"sequence\":\"{sequence}\",\"statistics\":true}}"
            ));
            log(&lines, "result 0")
        };
        let host = result(15025, "Win");
        assert_eq!(
            compare_logs(&host, &[&result(15025, "Lose")]),
            Ok("1 day in sync (host tick 15000, client 1 tick 15000; 0 of 0 samples compared and matched; result 0 at tick 15025 on every peer)".into())
        );
        assert_eq!(
            compare_logs(&host, &[&result(15050, "Lose")]),
            Err(
                "client 1 played the result out at tick Some(15050), the host at Some(15025)"
                    .into()
            )
        );
        // A client that ran on to its tick budget missed the result.
        assert_eq!(
            compare_logs(&host, &[&log(&day(None), "ticks")]),
            Err("client 1 ended with ticks".into())
        );
    }

    #[test]
    fn cut_host_compares_every_hour_before_the_cut_and_requires_a_clean_survivor() {
        // SIGKILL leaves no end line. The surviving client can run beyond
        // the host's last hour before returning to the menu at its ceiling.
        let host = day(None)[..14].join("\n") + "\n";
        let menu =
            log(&day(None)[..14], "returned to menu").replace("\"ticks\":15000", "\"ticks\":8400");
        assert_eq!(
            compare_logs_with(&host, &[&menu], &[0]),
            Ok("0 days in sync (host tick 8125, client 1 tick 8400; 0 of 0 samples compared and matched; host lost; client 1 returned to menu at tick 8400)".into())
        );
        // A graceful Options quit is also a cut host, with an end line.
        let quit = host.clone() + "{\"end\":\"quit\",\"ticks\":8125}\n";
        assert!(compare_logs_with(&quit, &[&menu], &[0]).is_ok());
        assert!(compare_logs(&host, &[&menu]).is_err());

        let divergent = log(&day(Some((7500, 3)))[..14], "returned to menu");
        assert!(
            compare_logs_with(&host, &[&divergent], &[0])
                .unwrap_err()
                .ends_with("shared tag 3")
        );
        let missing = log(&day(None)[..13], "returned to menu");
        assert_eq!(
            compare_logs_with(&host, &[&missing], &[0]),
            Err("client 1 has no line for day 1 22:00".into())
        );
        for survivor in [host.clone(), log(&day(None), "failure: lost")] {
            assert!(compare_logs_with(&host, &[&survivor], &[0]).is_err());
        }
        assert!(compare_logs_with(&host, &[&menu], &[0, 1]).is_err());
        assert!(compare_logs_with(&host, &[&menu], &[2]).is_err());
    }

    #[test]
    fn cut_host_allows_promotion_and_results_after_the_cut_but_rejects_desyncs() {
        let host = day(None)[..14].join("\n") + "\n";
        // State after the cut no longer has a host reference to compare.
        let mut survivor = day(Some((8750, 3)));
        let mut samples = Samples {
            host: true,
            promoted_at: Some(8400),
            ..Samples::default()
        };
        survivor.push(samples.summary(&End::Ticks, 15000));
        let promoted = log(&survivor, "ticks");
        assert!(
            compare_logs_with(&host, &[&promoted], &[0])
                .unwrap()
                .contains("client 1 promoted at tick 8400, tick budget reached at tick 15000")
        );
        survivor.pop();
        samples.result_kind = Some("Win".into());
        survivor
            .push("{\"tick\":15000,\"result\":1,\"sequence\":\"Win\",\"statistics\":true}".into());
        survivor.push(samples.summary(&End::Result { context: 1 }, 15000));
        let result = log(&survivor, "result 1");
        assert!(
            compare_logs_with(&host, &[&result], &[0])
                .unwrap()
                .contains(
                    "client 1 promoted at tick 8400, result shown (Win, result 1) at tick 15000"
                )
        );
        let second = log(&day(Some((8750, 3))), "ticks");
        assert!(compare_logs_with(&host, &[&result, &second], &[0]).is_err());
        let desync =
            result + "{\"sample\":9000,\"player\":2,\"result\":\"desync\",\"differences\":[]}\n";
        assert!(
            compare_logs_with(&host, &[&desync], &[0])
                .unwrap_err()
                .starts_with("client 1 reported a desync")
        );
    }

    #[test]
    fn host_cut_compares_survivors_after_the_hosts_last_hour() {
        let host = day(None)[..14].join("\n") + "\n";
        let left = log(&day(None), "ticks");
        let same = log(&day(None), "ticks");
        assert!(compare_logs_with(&host, &[&left, &same], &[0]).is_ok());
        let different = log(&day(Some((8750, 3))), "ticks");
        let error = compare_logs_with(&host, &[&left, &different], &[0]).unwrap_err();
        assert!(
            error.starts_with(
                "survivors after host loss (reference client 1): first divergent hour"
            ),
            "{error}"
        );
        // A lost successor still must agree through its own final hour.
        assert!(compare_logs_with(&host, &[&left, &different], &[0, 2]).is_err());
    }

    #[test]
    fn successive_authority_losses_compare_the_interval_between_losses() {
        let host = day(None)[..8].join("\n") + "\n";
        let successor = day(None)[..17].join("\n") + "\n";
        let survivor = log(&day(None), "ticks");
        assert!(compare_logs_with(&host, &[&successor, &survivor], &[0, 1]).is_ok());
        let divergent = day(Some((7500, 3)))[..17].join("\n") + "\n";
        assert!(
            compare_logs_with(&host, &[&divergent, &survivor], &[0, 1])
                .unwrap_err()
                .contains("shared tag 3")
        );
        let other = log(&day(Some((12500, 3))), "ticks");
        assert!(
            compare_logs_with(&host, &[&successor, &survivor, &other], &[0, 1])
                .unwrap_err()
                .contains("shared tag 3")
        );
    }

    #[test]
    fn hour_captured_during_an_auction_compares_its_tick_only() {
        let host = log(&day(None), "ticks");
        let mut client = day(None);
        client[3] = hour_line(1, 12, 1875, &[]);
        assert_eq!(
            compare_logs(&host, &[&log(&client, "ticks")]),
            Ok("1 day in sync (host tick 15000, client 1 tick 15000; 0 of 0 samples compared and matched; 1 hour captured during an auction, tick only)".into())
        );
    }

    /// A short idle Daily Profit game on empty.lua, both peers in this
    /// process on their own transport owners, through the real lobby, TCP
    /// transport, connected start and frame path.
    #[test]
    #[ignore = "requires original assets; two connected cities over loopback TCP"]
    fn in_process_connected_soak_stays_in_sync() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let options = |start| Options {
            start,
            paths: super::super::Paths::from_fixtures(None, None).unwrap(),
            ticks: 1200,
            every: None,
            fine_window: None,
            trace_ai: None,
            frame_ms: 40,
            dialogs: super::super::DialogPolicy::Last,
            incoming_offers: Vec::new(),
            auctions: super::super::AuctionPolicy::Pass,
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
        let host = options(Start::Host {
            port,
            level: "net0".into(),
            map: "empty.lua".into(),
            target: None,
            difficulty: 1,
            character: 4,
            players: 2,
            ai: 0,
            password: None,
        });
        let client = options(Start::Join {
            address: SocketAddr::from(([127, 0, 0, 1], port)),
            character: 3,
            password: None,
            spectate: false,
        });
        let peer = |options: Options| {
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn(move || {
                    ISOLATED_OWNER.set(true);
                    let mut out = Vec::new();
                    let end = super::super::run(&options, &mut out);
                    (end, String::from_utf8(out).unwrap())
                })
                .unwrap()
        };
        let (host, client) = (peer(host), peer(client));
        let (host_end, host_log) = host.join().unwrap();
        let (client_end, client_log) = client.join().unwrap();
        assert_eq!(host_end, Ok(End::Ticks), "{host_log}");
        assert_eq!(client_end, Ok(End::Ticks), "{client_log}");
        let summary = compare_logs(&host_log, &[&client_log]).unwrap();
        assert!(
            summary.contains("host tick 1200, client 1 tick 1200"),
            "{summary}"
        );
        assert!(host_log.contains("{\"sample\":1200,\"player\":1,\"result\":\"match\"}"));
    }

    #[test]
    #[ignore = "requires original assets; two connected cities over loopback TCP"]
    fn due_now_at_a_paused_ceiling_dispatches_through_the_live_frame() {
        run_to_a_paused_ceiling(0);
    }

    /// The client is paused at its granted ceiling when more player messages
    /// than one batch arrive ahead of the grant that releases it.
    #[test]
    #[ignore = "requires original assets; two connected cities over loopback TCP"]
    fn a_paused_city_takes_a_message_burst_and_the_release_behind_it() {
        run_to_a_paused_ceiling(300);
    }

    fn run_to_a_paused_ceiling(burst: i32) {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let options = |start| Options {
            start,
            paths: super::super::Paths::from_fixtures(None, None).unwrap(),
            ticks: 2400,
            every: None,
            fine_window: None,
            trace_ai: None,
            frame_ms: 40,
            dialogs: super::super::DialogPolicy::Last,
            incoming_offers: Vec::new(),
            auctions: super::super::AuctionPolicy::Pass,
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
        let host = options(Start::Host {
            port,
            level: "net0".into(),
            map: "empty.lua".into(),
            target: None,
            difficulty: 1,
            character: 4,
            players: 2,
            ai: 0,
            password: None,
        });
        let client = options(Start::Join {
            address: SocketAddr::from(([127, 0, 0, 1], port)),
            character: 3,
            password: None,
            spectate: false,
        });
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let peer = |mut options: Options| {
            let authority = matches!(options.start, Start::Host { .. });
            options.actions = Some(
                super::super::actions::Script::parse(if authority {
                    "200 build 1 0\n1000 price 1 0 +1"
                } else {
                    "200 build 11 0"
                })
                .unwrap(),
            );
            let progress = progress.clone();
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn(move || {
                    ISOLATED_OWNER.set(true);
                    CEILING_TEST.set(Some(progress));
                    CEILING_BURST.set(burst);
                    let mut out = Vec::new();
                    let end = super::super::run(&options, &mut out);
                    (end, String::from_utf8(out).unwrap())
                })
                .unwrap()
        };
        let (host, client) = (peer(host), peer(client));
        let (host_end, host_log) = host.join().unwrap();
        let (client_end, client_log) = client.join().unwrap();
        assert!(progress.load(std::sync::atomic::Ordering::SeqCst) >= 2400);
        assert_eq!(host_end, Ok(End::Ticks), "{host_log}");
        assert_eq!(client_end, Ok(End::Ticks), "{client_log}");
        let summary = compare_logs(&host_log, &[&client_log]).unwrap();
        assert!(
            summary.contains("host tick 2400, client 1 tick 2400"),
            "{summary}"
        );
        assert!(host_log.contains("{\"sample\":2400,\"player\":1,\"result\":\"match\"}"));
    }

    /// Real fixture-backed E2E proof for `openmt_headless::dedicated_server::HeadlessMatchBackend`:
    /// passworded dedicated server + wrong-password rejection + 2 real connected clients +
    /// 1 mid-game spectator snapshot + admin console `status`/`say`/`quit` advancing past tick 600
    /// with zero desyncs.
    #[test]
    #[ignore = "requires original assets; live dedicated server + 2 clients + spectator over loopback TCP"]
    fn dedicated_server_advances_ticks_enforces_password_and_serves_midgame_spectator() {
        use openmt_headless::dedicated_server::{DataPaths, HeadlessMatchBackend};
        use openmt2001::network::dedicated::{
            ConsoleReader, MatchBackend, MatchOutcome, PlayingConsole, ServerConfig,
            ShutdownSignal, run_dedicated_server,
        };
        use std::sync::{Arc, Mutex, mpsc};

        struct SharedLog(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for SharedLog {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        struct NotifyingBackend {
            inner: HeadlessMatchBackend,
            ready_tx: mpsc::Sender<SocketAddr>,
        }
        impl MatchBackend for NotifyingBackend {
            type Staged = <HeadlessMatchBackend as MatchBackend>::Staged;
            fn lobby_settings(
                &self,
                config: &ServerConfig,
            ) -> Result<(Settings, [Vec<u8>; 10]), String> {
                self.inner.lobby_settings(config)
            }
            fn scripts_dir(&self) -> Option<std::path::PathBuf> {
                self.inner.scripts_dir()
            }
            fn stage(
                &self,
                ticket: &Ticket,
            ) -> Result<(Self::Staged, openmt2001::network::Content), String> {
                self.inner.stage(ticket)
            }
            fn run_match(
                &mut self,
                worker: Handle,
                ticket: Ticket,
                staged: Self::Staged,
                control: &mut PlayingConsole<'_>,
            ) -> Result<MatchOutcome, String> {
                self.inner.run_match(worker, ticket, staged, control)
            }
            fn on_lobby_ready(&mut self, _match_number: u64, address: SocketAddr) {
                let _ = self.ready_tx.send(address);
            }
        }

        let paths = super::super::Paths::from_fixtures(None, None).unwrap();
        let data_paths = DataPaths {
            installer: paths.installer.clone(),
            scene: paths.scene.clone(),
            executable: paths.executable.clone(),
            scripts: paths.scripts.clone(),
            language: paths.language.clone(),
        };
        let password = "tycoon-dedicated-e2e-42".to_string();
        let config = ServerConfig {
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            session_name: "Dedicated E2E".into(),
            password: password.clone(),
            map: "empty.lua".into(),
            objective: "net0".into(),
            target: None,
            ai_players: 0,
            ai_difficulty: 1,
            max_humans: 3,
            min_humans_to_start: 2,
            auto_start_when_ready: true,
            auto_restart: false,
            lan_discovery: false,
        };
        let (ready_tx, ready_rx) = mpsc::channel();
        let (console_tx, console) = ConsoleReader::channel();
        let shutdown = ShutdownSignal::new();
        let server_shutdown = shutdown.clone();
        let server_log = Arc::new(Mutex::new(Vec::<u8>::new()));
        let server_log_writer = SharedLog(Arc::clone(&server_log));
        let server_config = config.clone();

        let server_thread = std::thread::Builder::new()
            .name("dedicated-e2e-server".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let backend = HeadlessMatchBackend::load(data_paths, 40, 2).unwrap();
                let mut notifying = NotifyingBackend {
                    inner: backend,
                    ready_tx,
                };
                let mut out = server_log_writer;
                run_dedicated_server(
                    &server_config,
                    &mut notifying,
                    &console,
                    &server_shutdown,
                    &mut out,
                )
            })
            .unwrap();

        let addr = ready_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("dedicated server lobby became ready");

        let make_options = |start, ticks| Options {
            start,
            paths: paths.clone(),
            ticks,
            every: None,
            fine_window: None,
            trace_ai: None,
            frame_ms: 40,
            dialogs: super::super::DialogPolicy::Last,
            incoming_offers: Vec::new(),
            auctions: super::super::AuctionPolicy::Pass,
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

        let spawn_peer = |options: Options| {
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn(move || {
                    ISOLATED_OWNER.set(true);
                    let mut out = Vec::new();
                    let end = super::super::run(&options, &mut out);
                    (end, String::from_utf8(out).unwrap())
                })
                .unwrap()
        };

        // 1. Wrong password must be rejected cleanly.
        let (wrong_end, _wrong_log) = spawn_peer(make_options(
            Start::Join {
                address: addr,
                character: 1,
                password: Some("wrong-password".into()),
                spectate: false,
            },
            200,
        ))
        .join()
        .unwrap();
        let wrong_err = wrong_end.expect_err("wrong password must be refused");
        assert!(
            wrong_err.to_ascii_lowercase().contains("password"),
            "unexpected wrong-password error: {wrong_err}"
        );

        // 2. Two authorized human clients join and advance past tick 600+.
        let client1 = spawn_peer(make_options(
            Start::Join {
                address: addr,
                character: 1,
                password: Some(password.clone()),
                spectate: false,
            },
            1000,
        ));
        let client2 = spawn_peer(make_options(
            Start::Join {
                address: addr,
                character: 2,
                password: Some(password.clone()),
                spectate: false,
            },
            1000,
        ));

        let parse_max_playing_tick = |log: &str| -> Option<u32> {
            log.lines()
                .filter(|line| line.contains("phase=playing"))
                .filter_map(|line| {
                    let rest = line.split("tick=").nth(1)?;
                    rest.split_whitespace().next()?.parse::<u32>().ok()
                })
                .max()
        };

        // Wait until the dedicated server is live in-match and past tick >= 200.
        let wait_tick = |min_tick: u32| -> u32 {
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                let _ = console_tx.send("status\n".into());
                std::thread::sleep(Duration::from_millis(50));
                let snapshot = String::from_utf8_lossy(&server_log.lock().unwrap()).into_owned();
                if let Some(tick) = parse_max_playing_tick(&snapshot)
                    && tick >= min_tick
                {
                    return tick;
                }
                assert!(
                    Instant::now() < deadline,
                    "dedicated server did not reach tick {min_tick}; logs:\n{snapshot}"
                );
            }
        };

        let mid_tick = wait_tick(200);
        assert!(mid_tick >= 200);
        let _ = console_tx.send("say mid-match check\n".into());

        // 3. Mid-game spectator joins with password, receives live snapshot, and advances 200 ticks.
        let (spec_end, spec_log) = spawn_peer(make_options(
            Start::Join {
                address: addr,
                character: 0,
                password: Some(password),
                spectate: true,
            },
            200,
        ))
        .join()
        .unwrap();
        assert_eq!(spec_end, Ok(End::Ticks), "spectator failed:\n{spec_log}");
        assert!(
            spec_log.contains("\"connected\":\"spectator\""),
            "spectator log missing role:\n{spec_log}"
        );

        // Wait until the dedicated server advances cleanly past tick 1000.
        let final_tick = wait_tick(1000);
        assert!(final_tick >= 1000);

        // 4. Clean admin `quit` shuts server down and lets both clients finish cleanly.
        let _ = console_tx.send("quit\n".into());
        let (c1_end, c1_log) = client1.join().unwrap();
        let (c2_end, c2_log) = client2.join().unwrap();
        let server_result = server_thread.join().unwrap();
        let server_logs = String::from_utf8_lossy(&server_log.lock().unwrap()).into_owned();
        assert!(
            server_result.is_ok(),
            "dedicated server returned error: {server_result:?}\n{server_logs}"
        );
        assert!(
            server_logs.contains("[server] stopped cleanly"),
            "missing clean stop log:\n{server_logs}"
        );
        assert!(
            server_logs.contains("[chat] Dedicated E2E: mid-match check"),
            "missing admin say output:\n{server_logs}"
        );
        assert_eq!(c1_end, Ok(End::Ticks), "client 1 failed:\n{c1_log}");
        assert_eq!(c2_end, Ok(End::Ticks), "client 2 failed:\n{c2_log}");
        // Verify both remote clients stayed in identical lockstep state at every reported hour.
        let c1_hours: Vec<_> = c1_log.lines().filter_map(hour).collect();
        let c2_hours: Vec<_> = c2_log.lines().filter_map(hour).collect();
        assert!(
            c1_hours.len() >= 2,
            "expected >= 2 hourly checkpoints from client 1:\n{c1_log}"
        );
        assert_eq!(
            c1_hours, c2_hours,
            "client 1 and client 2 diverged!\nc1:\n{c1_log}\nc2:\n{c2_log}"
        );
    }
}
