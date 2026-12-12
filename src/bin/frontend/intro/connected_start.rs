//! Connected construction pins the command adapter to the admitted roster and
//! actual world. Construction, short property transfers and deadlines are
//! qualified; auction barriers, chat, other command families and peer-loss
//! handling remain follow-ons.
use super::*;
use openmt2001::network::{
    self, Content, RowKind,
    lobby::worker::{Handle, Ticket, Update},
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub enum Request {
    Fresh {
        ticket: Box<Ticket>,
        worker: Handle,
    },
    Snapshot {
        snapshot: Box<network::snapshot_transfer::CompletedSnapshot>,
        worker: Handle,
    },
}
pub(crate) enum Prepared {
    Fresh {
        ticket: Box<Ticket>,
        worker: Handle,
        stage: Box<Staged>,
    },
    Snapshot {
        snapshot: Box<network::snapshot_transfer::CompletedSnapshot>,
        worker: Handle,
    },
}
pub(super) struct Pending {
    request: Option<Request>,
    staged: Option<mpsc::Receiver<Staged>>,
    ready: Option<Staged>,
    validated: bool,
    /// An authority-side map notice for the lobby to show (0x450870).
    map_notice: Option<network::lobby::worker::MapStatus>,
}
impl Pending {
    pub(super) fn start(request: Request, inputs: Arc<SceneInputs>) -> Result<Self, String> {
        match request {
            Request::Fresh { ticket, worker } => {
                let (tx, staged) = mpsc::sync_channel(1);
                let stage_ticket = ticket.clone();
                worker.stage(move || {
                    let _scope = inputs.capabilities.enter();
                    let stage = inputs.stage_connected(&stage_ticket)?;
                    let content = stage.content;
                    tx.try_send(stage)
                        .map_err(|_| "Connected staging was cancelled".to_string())?;
                    Ok(content)
                })?;
                Ok(Self {
                    request: Some(Request::Fresh { ticket, worker }),
                    staged: Some(staged),
                    ready: None,
                    validated: false,
                    map_notice: None,
                })
            }
            Request::Snapshot { snapshot, worker } => {
                worker.validate()?;
                Ok(Self {
                    request: Some(Request::Snapshot { snapshot, worker }),
                    staged: None,
                    ready: None,
                    validated: true,
                    map_notice: None,
                })
            }
        }
    }
    pub(super) fn poll(&mut self) -> Result<(), String> {
        let worker = match self
            .request
            .as_ref()
            .ok_or("Connected startup already consumed")?
        {
            Request::Fresh { worker, .. } | Request::Snapshot { worker, .. } => worker,
        };
        while let Some(update) = worker.poll() {
            match update {
                Update::Validated => self.validated = true,
                Update::Map(status) => self.map_notice = Some(status),
                Update::Failed(error) => return Err(error),
                _ => (),
            }
        }
        worker.validate()?;
        if self.ready.is_none()
            && let Some(rx) = &self.staged
        {
            self.ready = rx.try_recv().ok();
        }
        Ok(())
    }
    pub(super) fn take_map_notice(&mut self) -> Option<network::lobby::worker::MapStatus> {
        self.map_notice.take()
    }
    pub(super) fn take_ready(&mut self) -> Option<Prepared> {
        if !self.validated {
            return None;
        }
        match self.request.as_ref()? {
            Request::Fresh { .. } => {
                let stage = self.ready.take()?;
                let Some(Request::Fresh { ticket, worker }) = self.request.take() else {
                    return None;
                };
                Some(Prepared::Fresh {
                    ticket,
                    worker,
                    stage: Box::new(stage),
                })
            }
            Request::Snapshot { .. } => {
                let Some(Request::Snapshot { snapshot, worker }) = self.request.take() else {
                    return None;
                };
                Some(Prepared::Snapshot { snapshot, worker })
            }
        }
    }
}
// The Session's multiplayer link moved into the library (#99).
pub use openmt2001::network::SessionLink as Connection;

// The staged connected content moved into the library (#99).
pub(crate) use openmt2001::skirmish::launch::Staged;
fn hash_part(hash: &mut Sha256, name: &str, bytes: &[u8]) {
    hash.update((name.len() as u64).to_le_bytes());
    hash.update(name);
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}
impl SceneInputs {
    fn stage_connected(&self, ticket: &Ticket) -> Result<Staged, String> {
        let snapshot = &ticket.view.snapshot;
        if !snapshot.start_enabled() {
            return Err("Invalid admitted connected roster".into());
        }
        let image = self.image()?;
        let scripts_root = self
            .maps
            .parent()
            .ok_or("Missing connected script directory")?;
        let mut catalog = crate::campaign_store::load_catalog(&image, scripts_root)?;
        catalog.reset_progress();
        let selected = catalog
            .find(snapshot.settings.level)
            .ok_or("Missing connected level")?;
        let level = &catalog.levels[selected];
        let directory = std::str::from_utf8(level.directory())
            .map_err(|_| "Invalid connected level directory")?
            .to_owned();
        if !(300000..=300006).contains(&level.id())
            || level.single_player()
            || !directory.eq_ignore_ascii_case(&format!("net{}", level.id() - 300000))
        {
            return Err("Invalid connected level identity".into());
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
            match crate::campaign_store::original_path(scripts_root, &relative)? {
                Some(path) => {
                    let bytes = fs::read(path)
                        .map_err(|e| format!("Missing connected content {relative}: {e}"))?;
                    scripts.insert(relative.to_ascii_lowercase(), bytes);
                }
                None if relative == format!("{directory}/ai.lua") => (),
                None => return Err(format!("Missing connected content: {relative}")),
            }
        }
        // Nested map helpers must agree between peers and remain available
        // after validation, even when the source tree changes or disappears.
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
            .ok_or("Unknown connected objective")?;
        if !target.is_finite()
            || target.fract() != 0.
            || target < rule.minimum as f32
            || target > rule.maximum as f32
        {
            return Err("Connected parameter bits outside original objective bounds".into());
        }
        let map_name = std::str::from_utf8(&snapshot.settings.map)
            .map_err(|_| "Invalid connected map name")?;
        let map = connected_map(scripts_root, image.release(), map_name)?;
        let rows: Vec<_> = snapshot
            .rows
            .iter()
            .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
            .collect();
        let peers: Vec<_> = rows.iter().map(|r| r.peer).collect();
        if peers.first() != Some(&Some(0)) {
            return Err("Connected host must occupy compact slot zero".into());
        }
        let local_slot = peers
            .iter()
            .position(|&p| p == Some(ticket.view.local_peer))
            .ok_or("Local peer absent from compact connected roster")?;
        let launch = crate::fresh_city::SkirmishLaunch {
            level_id: level.id(),
            directory: directory.clone(),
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
        let parameters_root = self.installer.content_join("parameters");
        let read_text = |name: &str| {
            fs::read_to_string(parameters_root.content_join(name))
                .map_err(|e| format!("Missing connected content {name}: {e}"))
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
            .map_err(|_| "Connected era bank size")?;
        let road_routes = fs::read(self.installer.content_join("Standard/route_smalltable.bin"))
            .map_err(|e| format!("Missing connected road routes: {e}"))?;
        let mut hash = Sha256::new();
        hash_part(
            &mut hash,
            "startup-version",
            concat!(env!("CARGO_PKG_VERSION"), "/connected-city-6").as_bytes(),
        );
        for (name, bytes) in [
            ("original-executable", self.executable.as_slice()),
            ("archive-directory", &self.directory),
            ("archive", &self.archive),
            ("build-file", &self.build_file),
            ("suncols", &self.suncols),
            ("parameters", parameters.as_bytes()),
            ("timetable", timetable.as_bytes()),
            ("road-routes", &road_routes),
            ("map", &map.bytes),
        ] {
            hash_part(&mut hash, name, bytes);
        }
        let palette: Vec<_> = self
            .style
            .pavement
            .into_iter()
            .chain(self.style.text)
            .flat_map(u32::to_le_bytes)
            .collect();
        hash_part(&mut hash, "district-palette", &palette);
        for (name, bytes) in &scripts {
            hash_part(&mut hash, name, bytes);
        }
        for (i, text) in era_text.iter().enumerate() {
            hash_part(&mut hash, &format!("era-{i}"), text.as_bytes());
        }
        // The exact admitted six-row snapshot pins compaction, peers and owner order.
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
            return Err("Connected startup version/content digest mismatch".into());
        }
        Ok(Staged {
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
        })
    }
    pub(super) fn fresh_connected_joined(
        &self,
        prepared: Prepared,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        let mut session = self.connect_joined(prepared, dispatch)?;
        let loaded = self.inspect_fresh(&mut session, camera, cache)?;
        Ok((loaded, session))
    }
    /// Construct the validated connected city and attach its network link:
    /// command adapter, 5 Hz synchronization task and the startup barrier.
    /// The windowed session worker and `game headless` both start here.
    fn connect_joined(
        &self,
        prepared: Prepared,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<crate::fresh_city::Session<'_>, String> {
        let (ticket, worker, stage) = match prepared {
            Prepared::Fresh {
                ticket,
                worker,
                stage,
            } => (ticket, worker, stage),
            Prepared::Snapshot { snapshot, worker } => {
                return self.connect_snapshot_joined(*snapshot, worker, dispatch);
            }
        };
        worker.validate()?;
        let mut session = self.construct_connected(&ticket, &stage, dispatch)?;
        let binding = worker.bind_world(session.world.topology.epoch().serial())?;
        let commands = network::commands::Adapter::new(
            binding,
            ticket.view.host,
            ticket.view.local_peer,
            stage.peers.clone(),
        )
        .map_err(|e| e.to_string())?;
        let mut synchronization = network::synchronization::Synchronization::new(
            binding,
            ticket.view.host,
            ticket.view.local_peer,
            stage.peers.clone(),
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
        session.connected = Some(Connection {
            synchronization,
            commands,
            binding,
            worker,
        });
        eprintln!(
            "Connected city initialized: level {}, local compact slot {}, players {}, seed {}, initial deadline 25. Qualified command families: construction, business lifecycle/settings, property transfers/offers, event cards, auctions, player messages, and player status/results/removal; other command kinds/schemas remain unsupported.",
            stage.launch.level_id,
            stage.local_slot,
            session.roster.manager.players.len(),
            ticket.seed
        );
        Ok(session)
    }
    /// Restore a mid-game reconnect or read-only spectator session from an
    /// authority-verified V2 world snapshot and attach its lockstep link.
    fn connect_snapshot_joined(
        &self,
        completed: network::snapshot_transfer::CompletedSnapshot,
        worker: Handle,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<crate::fresh_city::Session<'_>, String> {
        worker.validate()?;
        let header = &completed.header;
        let image = self.image()?;
        let scripts = self
            .maps
            .parent()
            .ok_or("Missing connected script directory")?;
        let catalog = crate::campaign_store::load_catalog(&image, scripts)?;
        let (save, index, [_, _, _, difficulty]) = crate::load::refusal::validate(
            &completed.bytes,
            &image.session_save_compatibility()?,
            &catalog,
        )
        .map_err(|e| e.to_string())?;
        let level = &catalog.levels[index];
        let scenario = std::str::from_utf8(level.directory())
            .map_err(|_| "snapshot scenario directory is not UTF-8")?;
        let scenario_path = crate::campaign_store::original_relative(scripts, scenario)?
            .ok_or("snapshot scenario script directory is missing")?;
        let scenario = scenario_path
            .to_str()
            .ok_or("snapshot scenario directory is not UTF-8")?;
        let difficulty =
            i32::try_from(difficulty).map_err(|_| "snapshot difficulty exceeds signed range")?;
        let board = self.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
        let archive_index = self.archive_index()?;
        let parameters =
            fs::read_to_string(self.installer.content_join("parameters/parameter.prm"))
                .map_err(|e| e.to_string())?;
        let timetable = fs::read_to_string(self.installer.content_join("parameters/timetable.prm"))
            .map_err(|e| e.to_string())?;
        let road_routes = fs::read(self.installer.content_join("Standard/route_smalltable.bin"))
            .map_err(|e| format!("road route table: {e}"))?;
        let mut restored_presentation = Vec::new();
        let mut session = crate::fresh_city::Session::load_original_joined(
            crate::fresh_city::Inputs {
                tree_locators: Some(openmt2001::trees::ambient_locators(
                    &image,
                    &archive_index,
                    &self.archive,
                )?),
                image: &image,
                board: &board,
                file: &file,
                people: openmt2001::people::PeopleModels::load(
                    &image,
                    &archive_index,
                    &self.archive,
                )?,
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image,
                    &archive_index,
                    &self.archive,
                )?,
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image,
                    &archive_index,
                    &self.archive,
                )?,
                road_routes,
                scripts,
                parameters: &parameters,
                era_styles: crate::fresh_city::load_era_styles(
                    &self.installer.content_join("parameters"),
                )?,
                timetable: &timetable,
                scenario,
                difficulty,
                selected_character: 0,
                profile_name: b"Connected Snapshot",
                character_names: &self.character_names,
            },
            crate::fresh_city::Policy {
                seed: 0,
                auxiliary_prior_bytes: [0; 0x11c],
            },
            &completed.bytes,
            None,
            None,
            Some(&mut restored_presentation),
            Some(&self.style),
            self.process_runtime.clone(),
            dispatch,
        )?;
        session
            .chimney_smoke
            .bind_archive(&archive_index, &self.archive)?;
        crate::process_dispatch::native_load_completed(&mut session)?;
        let _ = session.restore_v2_extension_with_image(&save, &image, self.compatibility)?;
        // Bind local current_player to the reconnected human's compact row (or
        // the first active player for a read-only spectator).
        if let Some(compact) = header
            .owners
            .iter()
            .position(|&peer| peer == Some(header.slot))
            && let Some(player) = session.roster.manager.players.get(compact)
        {
            session.roster.status.current_player = player.reference;
        }
        let binding = worker.bind_world(session.world.topology.epoch().serial())?;
        let commands = network::commands::Adapter::from_snapshot(binding, header)
            .map_err(|e| e.to_string())?;
        let mut synchronization =
            network::synchronization::Synchronization::from_snapshot(binding, header)
                .map_err(|e| e.to_string())?;
        session.network_command_timer = Some(
            synchronization
                .enable(&mut session.hooks.timers)
                .map_err(|e| e.to_string())?,
        );
        session.connected = Some(Connection {
            synchronization,
            commands,
            binding,
            worker,
        });
        eprintln!(
            "Connected snapshot restored: slot {} (spectator={}), tick {}, next_commit {}, deadline {}",
            header.slot,
            network::is_spectator_slot(header.slot),
            header.tick,
            header.next_commit,
            header.deadline
        );
        Ok(session)
    }
    fn construct_connected<'s>(
        &'s self,
        ticket: &Ticket,
        stage: &Staged,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<crate::fresh_city::Session<'s>, String> {
        let image = self.image()?;
        let board = self.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
        let index =
            openmt2001::archive::ArchiveIndex::parse(&self.directory, self.archive.len() as u64)
                .map_err(|e| e.to_string())?;
        let process = self
            .process_runtime
            .clone()
            .ok_or("Connected startup requires the process seed boundary")?;
        let session = crate::fresh_city::Session::initialize_connected_joined(
            crate::fresh_city::Inputs {
                tree_locators: Some(openmt2001::trees::ambient_locators(
                    &image,
                    &index,
                    &self.archive,
                )?),
                image: &image,
                board: &board,
                file: &file,
                people: openmt2001::people::PeopleModels::load(&image, &index, &self.archive)?,
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                road_routes: stage.road_routes.clone(),
                scripts: self.maps.parent().ok_or("Missing scripts")?,
                parameters: &stage.parameters,
                timetable: &stage.timetable,
                era_styles: stage.era_styles.clone(),
                scenario: &stage.launch.directory,
                difficulty: stage.launch.difficulty,
                selected_character: stage.launch.participants[stage.local_slot].token.unwrap(),
                profile_name: &stage.launch.participants[stage.local_slot].name,
                character_names: &self.character_names,
            },
            crate::fresh_city::Policy {
                seed: ticket.seed,
                auxiliary_prior_bytes: [0; 0x11c],
            },
            stage,
            Some(&self.style),
            process,
            dispatch,
        )?;
        Ok(session)
    }
}

/// Save extension tags that hold the portable gameplay records every peer of
/// a connected game must agree on (V2 save, `shared_state`).
pub(crate) const SHARED_TAGS: [u16; 15] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18];

/// The shared gameplay records of `session`, one per `SHARED_TAGS` entry.
/// The local current-player selection, the camera pose and the local
/// cash-arrow display cache (player +1c0, `player_tick`) are outside the
/// shared contract, so they are normalized for the capture and restored.
/// State each peer keeps for itself in the original too is blanked in the
/// captured records (`per_peer_players`, `own_demolition_marks`, tag 3
/// allocator, tag 8 deck, tag 12 dispatch block).
#[cfg(test)]
pub(crate) fn shared_state(
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
) -> Result<Vec<Vec<u8>>, String> {
    shared_state_with(session, image, 1, None)
}

// A departed host remains in row 0 as inactive kind 2. Selecting that row
// would make the save guard mistake a surviving peer for an ended local game.
// Every peer instead uses the same first surviving human for diagnostics.
/// The connected game's map from this game folder. A game version that never
/// had the multiplayer map folder is complete without it and raises no notice.
fn connected_map(
    scripts_root: &std::path::Path,
    release: openmt2001::executable::release::Release,
    map_name: &str,
) -> Result<openmt2001::skirmish_maps::ResolvedMap, String> {
    crate::skirmish_maps::Catalog::discover_for(scripts_root, release)?
        .resolve_launch(scripts_root, map_name)
        .map_err(|e| format!("Missing or invalid connected map content: {e}"))
}
fn shared_current_player(players: &[openmt2001::player_manager::Player]) -> Option<u32> {
    players
        .iter()
        .find(|player| {
            player.bytes[0x10] != 0 && openmt2001::session_save::word(&player.bytes, 0x154) == 0
        })
        .map(|player| player.reference)
}

/// `shared_state` captured with the game mode and the Host's auction widgets,
/// as the live save does (`save_v2_with_auction`), so it also works while
/// an auction is open or after one has settled.
pub(crate) fn shared_state_with(
    session: &mut crate::fresh_city::Session<'_>,
    image: &openmt2001::pe::PeImage<'_>,
    game_mode: u32,
    auction: Option<openmt2001::session_save::AuctionHostState>,
) -> Result<Vec<Vec<u8>>, String> {
    let current = session.roster.status.current_player;
    let canonical = shared_current_player(&session.roster.manager.players)
        .ok_or("Connected city has no active human players")?;
    let cash_display: Vec<[u8; 4]> = session
        .roster
        .manager
        .players
        .iter_mut()
        .map(|p| {
            let mut old = [0; 4];
            old.copy_from_slice(&p.bytes[0x1c0..0x1c4]);
            p.bytes[0x1c0..0x1c4].fill(0);
            old
        })
        .collect();
    let own_demolitions = own_demolition_marks(session, current);
    session.roster.status.current_player = canonical;
    let (camera, _) = fresh_city_camera();
    let bytes = crate::save_menu::cameras(None, camera)
        .and_then(|cameras| session.save_v2_with_auction(image, cameras, game_mode, auction));
    session.roster.status.current_player = current;
    for (player, cache) in session.roster.manager.players.iter_mut().zip(cash_display) {
        player.bytes[0x1c0..0x1c4].copy_from_slice(&cache);
    }
    let bytes = bytes?;
    let save = openmt2001::save::SaveFile::parse(&bytes)?;
    let extension = openmt2001::save::extension::Extension::parse(&save)?
        .ok_or("Connected save has no V2 extension")?;
    // Tag 12 embeds the process-owned pause bytes and activity-timer records
    // (`skip_saved_dispatch`): wall-clock scheduler state each process keeps
    // for itself, which a load never restores. Blank that block.
    let utilities = &session.hooks.utilities;
    let properties = &session.population.properties;
    let dispatch = 4
        * (utilities.owners.len()
            + utilities.enabled.len()
            + utilities.totals.len()
            + properties.owners.len()
            + properties.totals.len());
    SHARED_TAGS
        .iter()
        .map(|&tag| {
            let mut record = extension.required(u32::from(tag))?.to_vec();
            match tag {
                2 => per_peer_players(&mut record)?,
                4 => {
                    for &building in &own_demolitions {
                        *record
                            .get_mut(building * openmt2001::building_pool::RECORD_SIZE + 0x3c)
                            .ok_or("V2 building pool record too short")? = 0;
                    }
                }
                // The emulated allocation cursor: peers allocate different
                // inbox descriptors (see `per_peer_players`).
                3 => record
                    .get_mut(32..36)
                    .ok_or("V2 random registry record too short")?
                    .fill(0),
                // Only the authority draws event cards (broadcast 0x31 goes
                // to its 0x48c1c0 broadcaster); a client's deck copy is unused.
                8 => record.fill(0),
                // AI profiles, category counts and proposal state: computer
                // controllers run on the authority alone (0x481680), so a
                // client's copy is never advanced (and the authority's grows).
                6 => record.clear(),
                // The AI neighbour cache (52 rows of 56 bytes, six owned and
                // six completed-group counts) and the ownership/business count
                // caches with their ages and six counts. Only the authority's
                // computer strategy rebuilds them on use; elsewhere they only
                // age. The market runtime after them stays compared.
                10 => record
                    .get_mut(..52 * 56 + 48 + 8 + 24)
                    .ok_or("V2 runtime record too short")?
                    .fill(0),
                // The timed command queue. The authority enqueues a commit
                // when it schedules it (Total+25, 0x451720) and a client when
                // the commit arrives, so an hour can catch one in flight. Its
                // effects are compared once it applies.
                9 => record.clear(),
                // The build planner's random state: a planner drag advances it
                // on the clicking peer only; the construction command carries
                // its result.
                16 => record.clear(),
                _ => {}
            }
            if tag == 12 {
                per_peer_economy(&mut record, dispatch)?;
            }
            Ok(record)
        })
        .collect()
}

/// Buildings whose pending-demolition mark (+0x3c) is this peer's own. The
/// property panel sets it on the requesting peer only, after sending the
/// command (0x407560), and every peer clears it when the command applies
/// (0x4075e0). Only the panel reads it (0x4085e0); the original's state sample
/// (0x481340) does not. The panel offers demolition to the business owner
/// alone, and the apply takes the building out of standing status, so a mark
/// anywhere else is still compared.
fn own_demolition_marks(session: &crate::fresh_city::Session<'_>, local: u32) -> Vec<usize> {
    let word = |row: &[u8], at: usize| u32::from_le_bytes(row[at..at + 4].try_into().unwrap());
    let players = &session.roster.manager.players;
    let Some(slot) = players.iter().position(|p| p.reference == local) else {
        return Vec::new();
    };
    let city = &session.world.city;
    city.buildings
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            row[0x3c] == 1
                && word(*row, 0x14) == 4
                && city
                    .ledgers
                    .businesses
                    .get(word(*row, 0x1c) as usize)
                    // Business owners count player slots from 1.
                    .is_some_and(|b| b[0x21c] != 0 && usize::from(b[0xa]) == slot + 1)
        })
        .map(|(building, _)| building)
        .collect()
}

/// Normalize process dispatch and construction/AI scratch in tag 12 only.
/// The authority alone runs the AI's 0x471d00 footprint-cache refresh; a
/// client's older ranges are not shared gameplay state. Replicated building
/// records remain compared.
/// Promotion resets the successor's AI controllers (`promote_connected`);
/// only that authority subsequently reads these ranges for AI decisions.
/// Other peers apply its commands, without consulting their own cache.
/// Neither the native-style 0x481340 samples nor the original compare it.
fn per_peer_economy(record: &mut [u8], dispatch: usize) -> Result<(), String> {
    let rest = record
        .get(dispatch..)
        .ok_or("V2 economy record too short")?;
    let mut input = openmt2001::session_save::Input::new(rest);
    openmt2001::session_save::skip_saved_dispatch(&mut input)?;
    let end = dispatch + input.position();
    record[dispatch..end].fill(0);
    // Keep the building selection pair; the quote components and the 52
    // [minimum, maximum] vacant-footprint cache rows following it are local.
    record
        .get_mut(end + 8..end + 24 + 52 * 8)
        .ok_or("V2 economy record too short")?
        .fill(0);
    Ok(())
}

/// Blank, in a captured tag-2 player roster, what each peer keeps for its own
/// players only. A message for a human is queued only on that human's peer and
/// computer rows' messages only on the authority (0x451720, 0x450a30), and
/// each peer ticks only its local player's event receiver (0x47f4b0 ->
/// 0x41cd70). So the inbox words (+0x20c message, +0x210 current, +0x214
/// count, +0x218 head), the held event card (+0x1b8, until it is played as a
/// replicated command) and the auxiliary descriptors differ between peers in
/// the original as well, and its state sample (0x481340) reads none of them.
/// The same holds for a computer row's controller state.
fn per_peer_players(record: &mut Vec<u8>) -> Result<(), String> {
    const SHORT: &str = "V2 player roster record too short";
    let word = |record: &[u8], at: usize| -> Result<usize, String> {
        let bytes = record.get(at..at + 4).ok_or(SHORT)?;
        Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| SHORT)?) as usize)
    };
    let count = word(record, 0)?;
    let mut normalized = record.get(..48).ok_or(SHORT)?.to_vec();
    let mut at = 48;
    for _ in 0..count {
        let length = word(record, at + 4)?;
        let mut player = record.get(at..at + 8 + length).ok_or(SHORT)?.to_vec();
        for range in [0x1b8..0x1bc, 0x20c..0x21c] {
            if let Some(bytes) = player.get_mut(8 + range.start..8 + range.end) {
                bytes.fill(0);
            }
        }
        // A computer row's controller (its offer delay +8, context +0xc and everything
        // after the native account, from +0x1bc) runs on the authority alone
        // (0x48cea0). Offer execution stores its identity at +0xc (0x469c4c;
        // negotiation also writes it at 0x477c0b). Messages carry that context
        // (0x48cab0), but do not replicate the controller field; 0x481340
        // samples only cash and share. Every peer applies gameplay commands,
        // so the account stays compared.
        if player.get(8 + 0x154..8 + 0x158) == Some(&1u32.to_le_bytes()[..]) {
            for range in [8..16, 0x1bc..length] {
                if let Some(bytes) = player.get_mut(8 + range.start..8 + range.end) {
                    bytes.fill(0);
                }
            }
        }
        normalized.extend_from_slice(&player);
        at += 8 + length;
        let auxiliaries = word(record, at)?;
        at += 4 + auxiliaries * 52;
        normalized.extend_from_slice(&0u32.to_le_bytes());
    }
    if at != record.len() {
        return Err("V2 player roster record has trailing bytes".into());
    }
    *record = normalized;
    Ok(())
}

/// Original files a connected city is staged and built from, for
/// `game headless --host/--join`. The same `SceneInputs` the windowed game
/// loads, without its intro scene.
pub(crate) fn headless_inputs(
    installer: &std::path::Path,
    scene: &std::path::Path,
    executable: &std::path::Path,
    scripts: &std::path::Path,
    language: &std::path::Path,
    process: crate::live_host::process_runtime::Handle,
    game_data: Arc<openmt2001::game_data::GameDataStore>,
) -> Result<Arc<SceneInputs>, String> {
    let read = |path: PathBuf| fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
    let executable = read(executable.to_path_buf())?;
    let image = openmt2001::pe::PeImage::parse(&executable)?;
    let style = crate::block_sidewalk_labels::load_style(&image, installer)?;
    let character_names = crate::fresh_city::character_names(&image, language)?;
    Ok(Arc::new(SceneInputs {
        offline_seed: None,
        game_data,
        capabilities: openmt2001::executable::notice::Report::current(),
        process_runtime: Some(process),
        compatibility: crate::compatibility::Mode::default(),
        style,
        time_runtime: Default::default(),
        // A connected city has no profile and never saves.
        profile_root: PathBuf::new(),
        character_names,
        installer: installer.to_path_buf(),
        language: language.to_path_buf(),
        maps: scripts.content_join("MAPS"),
        build_file: read(scene.content_join("BuildEditorModels/BuildFile.dat"))?,
        directory: read(scene.content_join("archive.DIR"))?,
        archive: read(scene.content_join("archive.bin"))?,
        suncols: read(installer.content_join("Standard/SUNCOLS.tga"))?,
        executable,
        shared_assets: Default::default(),
    }))
}

/// Stage the admitted roster on its lobby worker and wait until every peer
/// has validated the same content, as the windowed start route does
/// (`start_routes.rs`), without a frame loop to poll from.
pub(crate) fn stage_headless(
    inputs: &Arc<SceneInputs>,
    request: Request,
) -> Result<Prepared, String> {
    let mut pending = Pending::start(request, inputs.clone())?;
    loop {
        pending.poll()?;
        if let Some(prepared) = pending.take_ready() {
            return Ok(prepared);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Construct a validated connected city and attach its link (`connect_joined`).
pub(crate) fn connect_headless(
    inputs: &SceneInputs,
    prepared: Prepared,
    dispatch: Option<crate::process_dispatch::Seed>,
) -> Result<crate::fresh_city::Session<'_>, String> {
    inputs.connect_joined(prepared, dispatch)
}

#[cfg(test)]
mod maps_notice_tests {
    use openmt2001::executable::{notice::Report, release::Release};
    #[test]
    fn connected_start_raises_no_maps_notice_for_older_versions() {
        for (release, expected) in [
            (Release::V1_0, false),
            (Release::V1_2, false),
            (Release::V1_3, false),
            (Release::V1_4, true),
            (Release::Unrecognized, true),
        ] {
            let scripts = tempfile::tempdir().unwrap();
            let report = Report::default();
            let _scope = report.enter();
            let _ = super::connected_map(scripts.path(), release, "empty.lua");
            let raised = report
                .notices()
                .iter()
                .any(|n| n.feature == "Optional maps");
            assert_eq!(raised, expected, "{release:?}");
        }
    }
}

#[cfg(test)]
#[path = "connected_start_tests.rs"]
mod tests;
