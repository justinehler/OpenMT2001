//! Host controls for the retained session. A failed simulation boundary latches
//! a stop: resuming must never replay a partially completed original tick.
#[path = "live_host/activity.rs"]
mod activity;
#[path = "live_host/auction_camera.rs"]
mod auction_camera;
#[path = "live_host/auction_map_activity.rs"]
mod auction_map_activity;
#[path = "live_host/autosave_flow.rs"]
mod autosave_flow;
#[path = "live_host/camera_bridge.rs"]
pub mod camera_bridge;
#[path = "live_host/camera_session_service.rs"]
pub mod camera_session_service;
#[path = "live_host/controller.rs"]
pub mod controller;
#[path = "live_host/direct_end.rs"]
mod direct_end;
#[path = "live_host/emergency_save.rs"]
mod emergency_save;
#[path = "live_host/hover_colour_timer.rs"]
mod hover_colour_timer;
#[path = "live_host/planner_activity.rs"]
mod planner_activity;
#[path = "live_host/primary_report_activity.rs"]
mod primary_report_activity;
#[path = "live_host/quicksave.rs"]
mod quicksave;
#[path = "live_host/strategic_activity.rs"]
mod strategic_activity;
use auction_camera::AuctionCamera;
#[path = "live_host/process_runtime.rs"]
pub mod process_runtime;
#[path = "live_host/result_finish.rs"]
mod result_finish;
#[path = "live_host/turbo_speed.rs"]
pub mod turbo_speed;
use openmt2001::auction_panel::Auction;
use openmt2001::{
    audio_requests::auction as auction_audio, audio_requests::era as era_requests,
    audio_requests::gameplay as gameplay_requests, audio_requests::transport as transport_requests,
    hourly, level_script, lua4::Value, render_requests::auction as auction_requests, scheduler,
};
use openmt2001::{
    prompt_queue,
    session::{CommandAssets, Session},
};

fn property_refresh_broadcast(packet: &openmt2001::player_messages::Packet) -> bool {
    u32::from_le_bytes(packet[4..8].try_into().unwrap()) == 0x26
}

fn synchronization_dialog_active(session: &Session<'_>) -> bool {
    session.connected.as_ref().is_some_and(|c| {
        c.synchronization.samples.dialogs.is_active() || c.commands.late_notice.is_waiting()
    })
}

/// A native callback boundary at which headless input can be submitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputPhase {
    Logic,
    Interface,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub hover_colour: openmt2001::hover_colour::Handle,
    /// Pending ordinary-UI effects. Cleanup and completion await their receipts.
    pub end_presentation: Vec<camera_bridge::EndEffect>,
    pub direct_end_pending: bool,
    pub autosave: Option<openmt2001::save_menu::AutosaveStatus>,
    /// Connection-status banner: either waiting on an unanswered peer after a
    /// few seconds of silence, or the notice once the peer is dropped.
    pub connection_lost: Option<[String; 3]>,
    /// Menu notice shown when this peer's own shared session was lost (dropped
    /// by the host, stalled past the silence limit, or replaced in migration).
    pub session_lost_notice: Option<(&'static str, String)>,
    /// True while this connected client is observing as a read-only spectator.
    pub is_spectating: bool,
    /// True when the connected host/authority link ended unexpectedly.
    pub connected_host_lost: bool,
    /// Session-scoped credentials for mid-game reconnect while the player's
    /// seat remains active.
    pub reconnect_credentials: Option<openmt2001::network::lobby::worker::ReconnectCredentials>,
    pub time_display: openmt2001::time_panel::DisplayState,
    pub cash_arrow: openmt2001::cash_arrow::State,
    pub window_texture: Option<openmt2001::window_texture::Publication>,
    pub pulse_lights: openmt2001::pulse_lights::PulseLights,
    pub chimney_smoke: openmt2001::chimney_smoke::Smoke,
    pub demolition_points: Vec<openmt2001::demolition_effect::Point>,
    /// Applied demolition commands, drained by the next interface status.
    pub demolished_buildings: Vec<u16>,
    /// Completed sale/takeover callbacks, drained by the next interface status.
    pub traded_buildings: Vec<usize>,
    pub stats: Option<openmt2001::stats_panel::Snapshot>,
    pub comparison: Option<openmt2001::comparison::Snapshot>,
    pub chat: Option<openmt2001::network::chat::View>,
    pub market_share: Option<openmt2001::market_share_panel::Snapshot>,
    pub result_request: Option<ResultRequest>,
    pub result_notice: bool,
    pub result_review: Option<ResultReview>,
    /// Original normal main57e760 and player-statistics57e778 panel visibility.
    pub player_panels: [bool; 2],
    /// Current original runtime+4 ledgers for the 412810 player report.
    pub financial: Option<openmt2001::player_info::Snapshot>,
    /// Native current player's one-based ownership byte, not character ID.
    pub business_owner: Option<u8>,
    /// Original current-player +10 activity byte used by construction input.
    pub current_player_active: bool,
    /// Current original 4112a0 resident counts and ratios for the City tab.
    pub city_people_rows: Option<Vec<openmt2001::city_people::Row>>,
    pub tutorial_controls: TutorialControls,
    pub source_picking: Option<process_runtime::PickingProjection>,
    pub tutorial_arrows: Vec<[i32; 2]>,
    /// Diagnostic view of the active zero-button tutorial record.
    pub tutorial_message: Option<prompt_queue::Request>,
    /// Close operations, indexed between the requests in `prompts`.
    pub prompt_closes: Vec<usize>,
    pub tutorial_enabled_controls: Vec<u32>,
    pub tutorial_interaction: openmt2001::tutorial_two_interaction::State,
    /// Ordered native Camera callbacks from the retained tutorial VM.
    pub tutorial_camera_events: Vec<TutorialCameraAction>,
    /// Effective native builder+788 gate; tutorial byte1 activates restriction,
    /// while -1 permits either building type.
    pub tutorial_build_type: i32,
    /// Original builder+78c use-list index gate; 999 permits every row.
    pub tutorial_build_use: i32,
    pub tutorial_completed: bool,
    /// Authoritative active-level tutorial byte for original disabled menus.
    pub tutorial_session: bool,
    /// Normal static EventList571378 shown by original Interface.CreateEventList.
    pub event_list_visible: bool,
    ///43bce0 clears the one-frame window's opening state at its first UI callback.
    pub event_list_settled: bool,
    pub card: Option<openmt2001::card_panel::Panel>,
    pub card_entry: openmt2001::card_panel::Entry,
    pub card_visual: openmt2001::card_panel::EntryVisual,
    /// Original822b0c/822b0e/822af4, retained independently of clock arithmetic.
    pub day_night_flags: [u8; 3],
    pub notices: Vec<openmt2001::notifications::Notice>,
    pub auction: Option<Auction>,
    pub running: bool,
    pub speed: u32,
    pub network_enabled: bool,
    pub synchronization: Option<openmt2001::network::synchronization::Status>,
    pub script_paused: bool,
    /// 0x4ba580 admits panel traversal independently of other pause reasons.
    pub interface_input_enabled: bool,
    /// 0x8b0700 cuts the whole 0x4ba580 branch, including the world pick; a
    /// player pause alone only freezes the widget traversal.
    pub input_suppressed: bool,
    /// Text identifier of the 4bad40 pause banner, while the session is active.
    pub pause_banner: Option<u32>,
    pub ticks: u32,
    pub interface_ticks: u64,
    /// Delivered normal-modal panel visits, including promotion revisits.
    pub prompt_updates: u64,
    pub prompt_state: prompt_queue::SharedState,
    pub year: u32,
    pub hour: u32,
    /// Original822d48 fraction within the625-tick hour.
    pub hour_fraction: u32,
    pub failure: Option<String>,
    /// Recoverable AI script diagnostics since this host was created.
    pub ai_warning_count: u64,
    /// Most recent warning, formatted like the retained stderr diagnostic.
    pub last_ai_warning: Option<String>,
    pub pending_presentation: Vec<u32>,
    pub prompts: Vec<prompt_queue::Request>,
    pub auction_seconds: Option<i32>,
    pub auction_notice: Option<openmt2001::auction_notice::Notice>,
    pub auction_locked_categories: Vec<usize>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TutorialControls {
    pub all_disabled: bool,
    pub picking_disabled: bool,
    pub camera_disabled: bool,
}
impl TutorialControls {
    /// Whether the script has taken the player's mouse and keys away from the
    /// camera. Only `Interface.DisableCameraControl` (0x4dba50) clears the
    /// camera-input byte at 0x920889. `DisableAllControls` (0x4db7f0) walks the
    /// UI control list and writes nothing there, so a tutorial that disables
    /// all controls but not the camera (the 3D view rotation lesson) still
    /// lets the player drag the view.
    pub fn camera_input_disabled(self) -> bool {
        self.camera_disabled
    }
}
/// Terminal diagnostics replace the intrusive city overlay. Emit only a state,
/// speed or hour transition; clock polling must not flood the console.
pub fn report_status(status: &Status, previous: Option<&Status>) {
    if previous.is_none() {
        eprintln!(
            "[controls] F1/P pauses/resumes; Options opens the game menu. Diagnostics stay in this terminal."
        );
    }
    if !status.pending_presentation.is_empty()
        && previous
            .is_none_or(|previous| previous.pending_presentation != status.pending_presentation)
    {
        eprintln!(
            "[presentation] Pending callbacks: {:x?}",
            status.pending_presentation
        );
    }
    let key = |s: &Status| {
        (
            s.running,
            s.script_paused,
            s.failure.is_some(),
            s.speed,
            s.year,
            s.hour,
            s.stats.is_some(),
            s.tutorial_completed,
        )
    };
    if previous.is_some_and(|previous| key(previous) == key(status)) {
        return;
    }
    let state = if status.failure.is_some() {
        "STOPPED"
    } else if status.tutorial_completed {
        "COMPLETED"
    } else if status.script_paused {
        "PROMPT PAUSED"
    } else if !status.running {
        "PAUSED"
    } else {
        "RUNNING"
    };
    eprintln!(
        "[session] {state}: year {}, {:02}:{:02}, tick {}, speed {}x{}",
        status.year,
        status.hour,
        status.hour_fraction * 60 / 625,
        status.ticks,
        status.speed,
        if status.stats.is_some() {
            ", statistics open"
        } else {
            ""
        }
    );
}
#[derive(Default)]
struct AiWarnings {
    count: u64,
    last_message: Option<String>,
    #[cfg(any(test, feature = "test-support"))]
    expected_count: u64,
}

#[cfg(any(test, feature = "test-support"))]
impl Drop for AiWarnings {
    fn drop(&mut self) {
        // Preserve an existing test failure instead of panicking during unwind.
        if !std::thread::panicking() {
            assert_eq!(
                self.count, self.expected_count,
                "unexpected AI warning count; last warning: {:?}",
                self.last_message
            );
        }
    }
}

/// Native 4e6960 kind 1 returns after acknowledgement; kind 0 terminates.
/// The frontend's game prompts need resource IDs and gameplay dismissal events,
/// so native debug dialogs are recorded in the terminal instead.
fn ai_diagnostic(
    diagnostic: openmt2001::ai_diagnostic::Diagnostic,
    warnings: &mut AiWarnings,
) -> Result<u32, String> {
    use openmt2001::ai_diagnostic::Kind;
    match diagnostic.kind {
        Kind::RecoverableWarning => {
            warnings.count = warnings.count.saturating_add(1);
            warnings.last_message = Some(diagnostic.to_string());
            eprintln!("[AI warning] {diagnostic}");
            Ok(0)
        }
        Kind::Fatal => Err(format!("AI fatal diagnostic: {diagnostic}")),
    }
}

fn ai_callback(
    call: openmt2001::ai_runtime::Call,
    warnings: &mut AiWarnings,
) -> Result<u32, String> {
    match call {
        openmt2001::ai_runtime::Call::Diagnostic(diagnostic) => ai_diagnostic(diagnostic, warnings),
        other => Err(format!("Live session requires Ai({other:?})")),
    }
}

/// Presentation of the player messages routed as network input arrives, which
/// happens whether or not the city is paused.
fn received_message_callback(
    event: openmt2001::session::tick::Event<'_>,
    pending_presentation: &mut std::collections::BTreeSet<u32>,
    warnings: &mut AiWarnings,
) -> Result<u32, String> {
    use openmt2001::{live_commands, player_messages::Route, session::tick::Event};
    match event {
        Event::Command(live_commands::Event::PlayerMessageRoute {
            route: Route::PropertyRefresh { .. },
            ..
        }) => {
            // Core has already performed the405260 category lock mutation.
            pending_presentation.insert(0x405260);
            Ok(0)
        }
        Event::Command(live_commands::Event::PlayerMessageRoute {
            route: Route::Broadcast,
            packet,
        }) if property_refresh_broadcast(&packet) => Ok(0),
        Event::Ai(call) => ai_callback(call, warnings),
        other => Err(format!("Live session requires {other:?}")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TutorialCameraAction {
    Mode { mode: u32, target: u32 },
    CityView,
    PlanView,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultRequest {
    pub sequence: openmt2001::outcome_notice::Sequence,
    pub characters: (u32, u32),
    pub music_address: u32,
}
/// The stopped graph owns the session until its Close action reaches a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultReview {
    Statistics,
    Menu(ResultMenu),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultMenu {
    Scenarios,
    Tutorials,
    Custom,
    /// The multiplayer session list (0x86da48), where a network game ends.
    Sessions,
    Main,
}
impl ResultMenu {
    /// Screen after an abandoned city, 4ba313..4ba385 in finish_city_runtime
    /// (4ba1d0) with completed=false. A nonzero session option word (0x8fca9c:
    /// Skirmish 1, Sandbox 2, Custom 3) takes the main menu first. Otherwise a
    /// tutorial opens the tutorial picker (0x88d384), a campaign scenario or
    /// Bonus level (single-player, not Custom) the scenario picker (0x885e7c),
    /// and a network game the session list. Everything else is the main menu.
    /// A game loaded from a save keeps the option word it was saved with.
    fn after_abandonment(
        level: &openmt2001::level_catalog::Level,
        session_option_word: u32,
        network: bool,
    ) -> Self {
        if session_option_word != 0 {
            Self::Main
        } else if level.tutorial() {
            Self::Tutorials
        } else if level.single_player() && level.bytes[2] == 0 {
            Self::Scenarios
        } else if network {
            Self::Sessions
        } else {
            Self::Main
        }
    }
    fn for_level(level: &openmt2001::level_catalog::Level) -> Self {
        //49e722: the single-player flag without the sandbox flag.
        if level.single_player() && level.bytes[2] == 0 {
            Self::Scenarios
        } else {
            Self::Main
        }
    }
}

/// Caller chooses the actual install path. CameraOnly does not capture C
/// tables/inputs or fabricate F globals for an inactive ordinary UI graph.
pub enum CameraSupplierPolicy {
    CameraOnly,
    Graph {
        upper: Box<openmt2001::navigator_inputs::Producer>,
    },
}
pub enum CameraSuppliers {
    CameraOnly,
    Graph {
        tables: Option<std::sync::Arc<openmt2001::strategic_inputs::Tables>>,
        upper: Box<openmt2001::navigator_inputs::Producer>,
    },
}

pub struct Host {
    hover_colour: openmt2001::hover_colour::Handle,
    pub navigator_input: Option<navigator_input::Worker>,
    /// Barrier completion requests 0x4ebaa0 on the retained process clock.
    pub synchronize_time: bool,
    ai_warnings: AiWarnings,
    //Missing process source is explicit for legacy CPU Hosts. Production binds
    //the SAME Assets-born handle before commands/startup are consumed.
    pub process_runtime: Option<process_runtime::Handle>,
    /// None retains existing callers. Installation is an explicit ack barrier.
    pub camera_bridge: Option<camera_bridge::Worker>,
    /// Explicit legacy UI snapshot source, mutually exclusive with the native
    /// camera bridge. Absence retains the pre-connection supported routes.
    ui_camera_source: Option<openmt2001::save_menu::camera_source::Reader>,
    /// Authority supplied only by Inputs::session_worker selected profile.
    pub autosave_profile_root: Option<std::path::PathBuf>,
    pub autosave_status: Option<openmt2001::save_menu::AutosaveStatus>,
    /// Headless only: the camera records and interface view an autosave
    /// writes when neither camera owner is installed.
    pub fixed_save_cameras: Option<([[u8; 196]; 2], u32)>,
    pub camera_suppliers: Option<CameraSuppliers>,
    pub time_runtime: std::sync::Arc<std::sync::Mutex<openmt2001::time_panel::Runtime>>,
    presentation_started: bool,
    /// Native8b22dc denotes an active session, independently of player pause.
    game_active: bool,
    stats: Option<openmt2001::stats_panel::State>,
    comparison: Option<openmt2001::comparison::Runtime>,
    strategic_activity:
        Option<std::sync::Weak<std::sync::Mutex<openmt2001::strategic_inputs::activity::Activity>>>,
    planner_activity: Option<std::sync::Weak<std::sync::Mutex<openmt2001::build_panel::Activity>>>,
    auction_map_activity:
        Option<std::sync::Weak<std::sync::Mutex<openmt2001::auction_panel::map_hover::Activity>>>,
    pub report_activity: Option<openmt2001::business_report::activity::Subscription>,
    operations_activity: Option<openmt2001::primary_report_activity::OperationsWatch>,
    resident_activity: Option<openmt2001::primary_report_activity::ResidentWatch>,
    market_share: openmt2001::market_share_panel::State,
    market_share_players: Vec<Vec<u8>>,
    cached_block_random: Option<(u32, u32)>,
    cached_city_people: Option<(u32, [[u32; 3]; 3], Vec<openmt2001::city_people::Row>)>,
    pub cash_arrow: openmt2001::cash_arrow::State,
    player_panels: [bool; 2],
    card: Option<openmt2001::card_panel::Panel>,
    card_visible: bool,
    day_night_flags: [u8; 3],
    notices: openmt2001::notifications::Queue,
    pub auction_renderer: Option<std::sync::mpsc::Sender<auction_requests::Request>>,
    pub auction_actor_events: Option<std::sync::mpsc::Sender<auction_requests::ActorEvent>>,
    pub auction_audio: Option<std::sync::mpsc::Sender<auction_audio::Request>>,
    pub transport_audio: Option<std::sync::mpsc::Sender<transport_requests::Request>>,
    pub era_audio: Option<std::sync::mpsc::Sender<era_requests::Request>>,
    pub gameplay_sound: Option<std::sync::mpsc::Sender<gameplay_requests::Request>>,
    pub auction: Option<Auction>,
    pub running: bool,
    player_paused: bool,
    pub failure: Option<String>,
    /// Saved on the worker, rather than inferred from an asynchronous UI poll.
    options_resume: Option<bool>,
    pub policy: openmt2001::session::tick::Policy,
    pub commands_seen: usize,
    tutorial_started: bool,
    pub tutorial_controls: TutorialControls,
    tutorial_arrows: Vec<[i32; 2]>,
    pending_prompt_closes: Vec<usize>,
    script_closes_seen: usize,
    tutorial_enabled_controls: std::collections::BTreeSet<u32>,
    pub tutorial_interaction: openmt2001::tutorial_two_interaction::State,
    tutorial_camera_events: Vec<TutorialCameraAction>,
    demolished_buildings: Vec<u16>,
    traded_buildings: Vec<usize>,
    tutorial_build_type: i32,
    tutorial_build_use: i32,
    direct_end: direct_end::State,
    tutorial_end_requested: Option<bool>,
    tutorial_completed: bool,
    event_list_visible: bool,
    event_list_opening: bool,
    tutorial_applied: bool,
    pending_presentation: std::collections::BTreeSet<u32>,
    pending_prompts: Vec<prompt_queue::Request>,
    prompt_promotions_seen: usize,
    prompt_closes_seen: usize,
    /// The city's own modal queue (Primary group, 0x575d98).
    prompt_state: prompt_queue::SharedState,
    /// The room's modal queue (`g_auction_modal`, Tertiary group): see
    /// `active_prompts`.
    room_prompts: prompt_queue::SharedState,
    room_prompts_active: bool,
    announcement_dispatch: openmt2001::ai_messages::offers::auction::announcement::Dispatch,
    interface_ticks: u64,
    prompt_updates: u64,
    auction_seconds: Option<i32>,
    result_request: Option<ResultRequest>,
    result_applied: bool,
    result_completed: bool,
    /// Set by an Options Quit abandonment; replaces the completion route.
    abandoned_menu: Option<ResultMenu>,
    outcome_callback_seen: bool,
    outcome_context: Option<u32>,
    result_context: Option<u32>,
}
impl Host {
    /// Declare the exact number of deliberately injected warnings in a test.
    /// All other session tests reject warnings when their host is dropped.
    #[cfg(any(test, feature = "test-support"))]
    pub fn expect_ai_warnings(&mut self, count: u64) {
        self.ai_warnings.expected_count = count;
    }
    ///4ba17e (fresh) /4bbd6b (loaded) shows the persistent normal Time
    /// instance. Re-showing an already visible widget has no activation call.
    pub fn begin_presentation(&mut self, session: &Session<'_>) -> Result<(), String> {
        if self.presentation_started {
            return Ok(());
        }
        self.bind_direct_end(session);
        let cash = current_cash(session)?;
        let mut runtime = self
            .time_runtime
            .lock()
            .map_err(|_| "Time runtime poisoned")?;
        runtime.bind_panels();
        runtime.show(cash, 0)?;
        drop(runtime);
        self.notices = session.restored_notices.clone();
        if session.world.city.auction.presentation.visible {
            self.announcement_dispatch.show_announcement();
        }
        self.presentation_started = true;
        self.game_active = true;
        self.restore_player_pause(&session.world.pause);
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn cash_arrow_state(&self) -> openmt2001::cash_arrow::State {
        self.cash_arrow
    }
    /// Consume original load-stage effects once, after the actual UI channels
    /// exist. These calls already changed the loaded world during restoration.
    pub fn apply_restored_presentation(
        &mut self,
        calls: Vec<openmt2001::session::restore::Presentation>,
    ) -> Result<(), String> {
        use openmt2001::session::restore::Presentation;
        for call in calls {
            match call {
                Presentation::AccountPosted(posting) => {
                    // Locality was resolved at the original posting boundary.
                    account_ui_post(posting, u8::try_from(posting.player).ok(), |amount| {
                        ledger_ui_post(&mut self.cash_arrow, &self.gameplay_sound, true, amount, 0.)
                    })?;
                }
                Presentation::TargetedSound { actor_is_current } => {
                    gameplay_requests::enqueue(
                        &self.gameplay_sound,
                        gameplay_requests::Operation::Targeted { actor_is_current },
                    )?;
                }
                Presentation::BuildingAppearance { .. } => {
                    // As in live card dispatch, the scene uses the final world;
                    // dynamic appearance callbacks remain visible as pending.
                    self.pending_presentation.insert(0x485520);
                }
                Presentation::RefreshInterface => (),
                Presentation::EventCardNotice(request) => self.admit_script_prompt(*request),
            }
        }
        Ok(())
    }
    /// Original424010 completes the independent placement RNG stores, then88.
    /// The visible builder enters state3 only after this callback returns.
    pub fn complete_build_drag(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<[i32; 3], String> {
        if self.failure.is_some() {
            return Err("Stopped session cannot begin build placement".into());
        }
        let styles = session
            .era_styles
            .get(openmt2001::building_styles::bank(
                session.world.clock.calendar[2],
            ))
            .ok_or("build era outside original parameter banks")?;
        let choices = openmt2001::build_panel::placement_choices(
            &mut session.build_random_state,
            styles.qualities.each_ref().map(Vec::len),
        )?;
        self.dispatch_tutorial_callback(session, assets, 88)?;
        Ok(choices)
    }
    /// 465490 re-enters 464aa0 after a mode-2 auction record is restored.
    /// The renderer exists only after the loaded inspection reaches the UI,
    /// so the worker performs this ordered presentation step at that seam.
    pub fn activate_saved_auction(&mut self, session: &mut Session<'_>) -> Result<(), String> {
        if session.saved_logic_mode != Some(2)
            || session.world.city.auction.controller.reference == 0
            || session.world.city.auction.controller.record[0x7d] == 0
        {
            return Ok(());
        }
        let prior = u32::from_le_bytes(
            session.world.city.auction.controller.record[0x150..0x154]
                .try_into()
                .unwrap(),
        );
        if prior != 0 && prior != 3 {
            return Err(format!(
                "saved auction prior interface mode {prior} has no V2 presenter"
            ));
        }
        let characters = session
            .roster
            .manager
            .players
            .iter()
            .map(|player| u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap()))
            .collect::<Vec<_>>();
        let (actor_sender, actor_events) = std::sync::mpsc::channel();
        auction_requests::request(
            &self.auction_renderer,
            auction_requests::Operation::Prepare {
                characters,
                actor_events,
            },
        )?;
        self.auction_actor_events = Some(actor_sender);
        self.policy.ai_event_gate = false;
        self.auction = Some(Auction::default());
        let mut omitted = std::collections::BTreeSet::new();
        let tutorial_state = session.tutorial_state;
        let renderer = &self.auction_renderer;
        let actor_events = &self.auction_actor_events;
        let bid_gate = std::cell::Cell::new(false);
        let gameplay_sound = &self.gameplay_sound;
        let auction = &mut self.auction;
        let cash = current_cash(session)?;
        let time_runtime = &self.time_runtime;
        let camera_bridge = &mut self.camera_bridge;
        let mut auction_camera = AuctionCamera::new(
            self.ui_camera_source
                .as_ref()
                .map(|source| (source, session.world.topology.epoch())),
            session.saved_cameras,
        );
        openmt2001::ai_messages::offers::auction::activation::activate(
            &mut session.world.city.auction.controller,
            &mut session.world.city.auction.presentation,
            &mut session.roster.manager.players,
            &session.world.city.categories,
            false,
            |call, _, _| {
                use openmt2001::ai_messages::offers::auction::activation::Call;
                match call {
                    Call::Ambient => gameplay_requests::request(
                        gameplay_sound,
                        gameplay_requests::Operation::AuctionAmbientCreate,
                    ),
                    Call::CameraWord(index) => auction_camera.word(index, camera_bridge),
                    Call::Camera => {
                        auction_requests::request(renderer, auction_requests::Operation::Activate)
                    }
                    Call::Action(action) => {
                        if action
                            == openmt2001::ai_messages::offers::auction::Call::ShowPanel(0x565ba8)
                        {
                            time_runtime
                                .lock()
                                .map_err(|_| "Time runtime poisoned")?
                                .show(cash, 1)?;
                        } else {
                            auction_action(
                                action,
                                auction,
                                &mut omitted,
                                tutorial_state,
                                actor_events,
                                &bid_gate,
                            )?;
                        }
                        Ok(0)
                    }
                    Call::RefreshPanel => {
                        auction
                            .as_mut()
                            .ok_or("Auction labels have no prepared scene")?
                            .participants
                            .clear();
                        Ok(0)
                    }
                    Call::NormalSpeed => Ok(0),
                }
            },
        )?;
        self.auction
            .as_mut()
            .unwrap()
            .refresh_participants(session)?;
        Ok(())
    }

    pub fn new(camera: [f32; 3]) -> Self {
        Self {
            synchronize_time: false,
            ai_warnings: AiWarnings::default(),
            hover_colour: Default::default(),
            process_runtime: None,
            camera_bridge: None,
            ui_camera_source: None,
            autosave_profile_root: None,
            autosave_status: None,
            fixed_save_cameras: None,
            camera_suppliers: None,
            time_runtime: Default::default(),
            presentation_started: false,
            game_active: false,
            stats: None,
            comparison: None,
            strategic_activity: None,
            planner_activity: None,
            auction_map_activity: None,
            report_activity: None,
            operations_activity: None,
            resident_activity: None,
            market_share: Default::default(),
            market_share_players: Vec::new(),
            cached_block_random: None,
            cached_city_people: None,
            cash_arrow: openmt2001::cash_arrow::State::default(),
            player_panels: [true; 2],
            card: None,
            card_visible: false,
            day_night_flags: [0; 3],
            notices: Default::default(),
            auction_renderer: None,
            auction_actor_events: None,
            auction_audio: None,
            transport_audio: None,
            era_audio: None,
            gameplay_sound: None,
            auction: None,
            running: false,
            player_paused: false,
            failure: None,
            options_resume: None,
            commands_seen: 0,
            tutorial_started: false,
            tutorial_controls: TutorialControls::default(),
            tutorial_arrows: Vec::new(),
            pending_prompt_closes: Vec::new(),
            script_closes_seen: 0,
            tutorial_enabled_controls: Default::default(),
            tutorial_interaction: Default::default(),
            tutorial_camera_events: Vec::new(),
            demolished_buildings: Vec::new(),
            traded_buildings: Vec::new(),
            tutorial_build_type: -1,
            tutorial_build_use: 999,
            direct_end: Default::default(),
            tutorial_end_requested: None,
            tutorial_completed: false,
            event_list_visible: false,
            event_list_opening: false,
            tutorial_applied: false,
            pending_presentation: Default::default(),
            pending_prompts: Vec::new(),
            prompt_promotions_seen: 0,
            prompt_closes_seen: 0,
            prompt_state: prompt_queue::SharedState::for_worker(),
            room_prompts: prompt_queue::SharedState::for_worker(),
            room_prompts_active: false,
            announcement_dispatch: Default::default(),
            interface_ticks: 0,
            navigator_input: None,
            prompt_updates: 0,
            auction_seconds: None,
            result_request: None,
            result_applied: false,
            result_completed: false,
            abandoned_menu: None,
            outcome_callback_seen: false,
            outcome_context: None,
            result_context: None,
            policy: openmt2001::session::tick::Policy {
                scheduler: scheduler::Controls {
                    iterations: 1,
                    abort: false,
                    alternate_script_active: false,
                    network_enabled: false,
                    network_override: false,
                    deadline: u32::MAX,
                    gate_32: false,
                    gate_32_offset: false,
                    before_six_sound: 0,
                },
                calendar: openmt2001::clock::Controls {
                    years_per_day: 0,
                    suppress_rollover_query: false,
                    rollover_events_enabled: true,
                    autosave_disabled: false,
                },
                hourly: hourly::Controls {
                    suppressed: false,
                    world_mode: 1,
                    before_six_sound: 0,
                    network_enabled: false,
                    network_override: false,
                },
                camera,
                distance_disabled: false,
                notifications: true,
                // Local portable texture1 corresponds to the first original
                //billboard-repeat registration687c78 selected by4b0c39.
                effect_model: 1,
                market_share_prior: openmt2001::player_share::INACTIVE_SLOT_RESIDUE,
                player_message_prior: [0; 48],
                ai_event_gate: false,
            },
        }
    }
    pub fn camera_bridge_installed(&self) -> bool {
        self.camera_bridge
            .as_ref()
            .is_some_and(camera_bridge::Worker::installed)
    }
    pub fn camera_retired(&self) -> bool {
        self.camera_bridge
            .as_ref()
            .is_some_and(camera_bridge::Worker::retired)
    }
    /// Unlike fail(), this records no simulation fault and sends no new work.
    /// The retired generation cannot resume, including through Options/Run.
    fn stop_retired_camera(&mut self) -> bool {
        if !self.camera_retired() {
            return false;
        }
        self.running = false;
        true
    }
    fn camera_error(&mut self, error: camera_bridge::RequestError) {
        match error {
            camera_bridge::RequestError::Retired => {
                self.stop_retired_camera();
            }
            // Only a save's raw capture can be refused, and its callers handle
            // that themselves; anywhere else a refusal is a broken protocol.
            camera_bridge::RequestError::Failed(error)
            | camera_bridge::RequestError::Rejected(error) => self.fail(error),
        }
    }
    fn camera_admission(&self, session: &Session<'_>) -> camera_bridge::Admission {
        camera_bridge::Admission {
            strategic: None,
            upper: None,
            tutorial_session: session.tutorial_state == 1,
            all_disabled: self.tutorial_controls.all_disabled,
            camera_disabled: self.tutorial_controls.camera_disabled,
            enabled_controls: self.tutorial_enabled_controls.iter().copied().collect(),
        }
    }
    /// UI must already be servicing the Inbox before this call. Resolve initial
    /// script camera effects at their real pre-pair boundary before installing;
    /// dropping queued legacy events here would silently change startup history.
    pub fn install_camera_bridge(
        &mut self,
        session: &mut Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        supplier_policy: CameraSupplierPolicy,
        mut worker: camera_bridge::Worker,
        capture: openmt2001::camera::bank::Capture,
        pavement: openmt2001::pavement_resource::LocalPavementHandle,
    ) -> Result<(), camera_bridge::RequestError> {
        if self.failure.is_some() || self.camera_bridge.is_some() || self.ui_camera_source.is_some()
        {
            return Err("Camera bridge cannot replace an installed/stopped host".into());
        }
        if !self.tutorial_camera_events.is_empty() {
            return Err("Install camera after resolving prior tutorial camera events".into());
        }
        // Retain a failed endpoint too: a partially completed install cannot
        // silently fall back to legacy camera progression or be retried.
        self.camera_suppliers = Some(match supplier_policy {
            CameraSupplierPolicy::CameraOnly => CameraSuppliers::CameraOnly,
            CameraSupplierPolicy::Graph { upper } => CameraSuppliers::Graph {
                tables: openmt2001::strategic_inputs::Tables::capture_optional(image)?
                    .map(std::sync::Arc::new),
                upper,
            },
        });
        let admission = self.supplied_camera_admission(session, true)?;
        let operation = camera_bridge::Operation::Install {
            capture: Box::new(capture),
            admission,
            property: Some(std::sync::Arc::new(camera_bridge::PropertySource::capture(
                session, pavement,
            ))),
        };
        let result = worker.request_with_handler(operation, |call| {
            camera_session_service::handle(session, call)
        });
        let script_result = if result.is_ok() {
            session.hooks.install_script_camera(worker.script_handler())
        } else {
            Ok(())
        };
        self.camera_bridge = Some(worker);
        match result.and_then(|mut observation| {
            if let Err(error) = script_result {
                if self.camera_retired() {
                    // Install committed; retirement during the subsequent Adopt
                    // is the same benign stop as retirement after any request.
                    self.stop_retired_camera();
                    return Ok(());
                }
                return Err(camera_bridge::RequestError::Failed(error));
            }
            Self::check_camera_finalization(&observation)?;
            if let Some(writeback) = observation.strategic_writeback.take() {
                writeback.commit(session)?;
            }
            self.observe_camera(&observation).map_err(Into::into)
        }) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.camera_error(error.clone());
                Err(error)
            }
        }
    }
    /// Bind only the actual Session topology epoch. Missing initial publication
    /// is retained as an explicit unavailable source, never legacy fallback.
    pub fn install_ui_camera_source(
        &mut self,
        session: &Session<'_>,
        source: openmt2001::save_menu::camera_source::Reader,
    ) -> Result<(), String> {
        if self.failure.is_some() || self.camera_bridge.is_some() || self.ui_camera_source.is_some()
        {
            return Err("UI camera source cannot replace an installed/stopped host".into());
        }
        source.check_epoch(session.world.topology.epoch())?;
        self.ui_camera_source = Some(source);
        Ok(())
    }
    pub fn has_ui_camera_source(&self) -> bool {
        self.ui_camera_source.is_some()
    }
    /// Producer-dependent ordinary SaveSelected consumer. The same atomic
    /// pair/mode source is used by autosave below; no cached request pose is
    /// overlaid and Options stays held throughout encoding/publication.
    pub fn save_selected_from_ui_snapshot(
        &self,
        session: &mut Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        root: &std::path::Path,
        target: &openmt2001::save_menu::Target,
        game_mode: u32,
    ) -> Result<std::path::PathBuf, String> {
        if !self.options_save_allowed(&session.world.pause, &session.hooks.timers) {
            return Err("Save requires the active Options hold".into());
        }
        let source = self
            .ui_camera_source
            .as_ref()
            .ok_or("UI camera source is not installed")?;
        let snapshot = source.read(session.world.topology.epoch())?;
        let view = self.save_view(session)?;
        let bytes = session.save_v2_with_options_view(
            image,
            snapshot.capture().into_records(),
            game_mode,
            view,
            snapshot.interface_mode(),
        )?;
        openmt2001::save_menu::write_target_from_snapshot(root, target, &bytes, source, &snapshot)
    }
    /// Legacy Status clients supply their render sample. An installed owner
    /// already supplies current vectors at the acknowledged boundaries; a
    /// sampled Status argument must never replace those world inputs.
    pub fn observe_presentation_camera(&mut self, eye: [f32; 3]) {
        if self.camera_bridge.is_none() {
            self.policy.camera = eye;
        }
    }
    fn check_camera_finalization(observation: &camera_bridge::Observation) -> Result<(), String> {
        match &observation.finalization_fault {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
    fn observe_camera(&mut self, observation: &camera_bridge::Observation) -> Result<(), String> {
        Self::check_camera_finalization(observation)?;
        let eye = observation.current.eye.map(f32::from_bits);
        if eye.iter().any(|v| !v.is_finite()) {
            return Err(
                "Acknowledged current camera eye is unsupported by live world consumers".into(),
            );
        }
        self.policy.camera = eye;
        Ok(())
    }
    fn request_camera(
        &mut self,
        operation: camera_bridge::Operation,
    ) -> Result<Option<camera_bridge::Observation>, camera_bridge::RequestError> {
        let observation = self.exchange_camera(operation)?;
        if let Some(observation) = &observation {
            self.observe_camera(observation)?;
        }
        Ok(observation)
    }
    // Exchange without fallible world projection. Callers must commit the
    // completed boundary's scheduler effects before projection can fail.
    pub fn exchange_camera(
        &mut self,
        operation: camera_bridge::Operation,
    ) -> Result<Option<camera_bridge::Observation>, camera_bridge::RequestError> {
        if let Some(error) = &self.failure {
            return Err(error.clone().into());
        }
        let Some(worker) = &mut self.camera_bridge else {
            return Ok(None);
        };
        worker.request(operation).map(Some)
    }
    /// Actual Session remains on this Host stack throughout the UI operation.
    /// Both Worker and Session are exclusively borrowed, so a callback cannot
    /// re-enter this request or send dependent work to the blocked Host.
    pub fn exchange_camera_with_session(
        &mut self,
        session: &mut Session<'_>,
        operation: camera_bridge::Operation,
    ) -> Result<Option<camera_bridge::Observation>, camera_bridge::RequestError> {
        if let Some(error) = &self.failure {
            return Err(error.clone().into());
        }
        let Some(worker) = &mut self.camera_bridge else {
            return Ok(None);
        };
        let process = self.process_runtime.as_ref();
        let started = openmt2001::bridge_cost::enabled().then(std::time::Instant::now);
        let result = worker.request_with_handler(operation, |call| {
            camera_session_service::handle_with_process(session, process, call)
        });
        if let Some(started) = started {
            openmt2001::bridge_cost::worker_waited(
                started.elapsed(),
                session.world.clock.timing[0],
            );
        }
        result.map(Some)
    }
    fn tutorial_camera_action(&mut self, session: &Session<'_>, action: TutorialCameraAction) {
        if self.camera_bridge.is_none() {
            self.tutorial_camera_events.push(action);
            return;
        }
        let operation = match action {
            TutorialCameraAction::Mode { mode, target } => {
                camera_bridge::NativeOperation::TutorialMode { mode, target }
            }
            TutorialCameraAction::CityView => camera_bridge::NativeOperation::TutorialCityView,
            TutorialCameraAction::PlanView => camera_bridge::NativeOperation::TutorialPlanView,
        };
        let result = (|| {
            let admission = self.supplied_camera_admission(session, false)?;
            self.request_camera(camera_bridge::Operation::Apply {
                operation,
                admission,
            })
        })();
        if let Err(error) = result {
            self.camera_error(error);
        }
    }
    fn supplied_camera_admission(
        &self,
        session: &Session<'_>,
        protected: bool,
    ) -> Result<camera_bridge::Admission, String> {
        let mut admission = self.camera_admission(session);
        match self
            .camera_suppliers
            .as_ref()
            .ok_or("Camera supplier policy not installed")?
        {
            CameraSuppliers::CameraOnly => {}
            CameraSuppliers::Graph { tables, upper } => {
                if protected && let Some(tables) = tables {
                    admission.strategic = Some(std::sync::Arc::new(
                        openmt2001::strategic_inputs::Inputs::capture(session, tables.clone())?,
                    ));
                }
                admission.upper = Some(upper.capture(session)?);
            }
        }
        Ok(admission)
    }
    ///Bind at the actual presentation policy writer; count belongs to World topology.
    pub fn upper_presentation_mode(&mut self, mode8b2318: u32) -> Result<(), String> {
        let Some(CameraSuppliers::Graph { upper, .. }) = &mut self.camera_suppliers else {
            return Err("F globals before actual graph producer install".into());
        };
        upper.mode8b2318 = mode8b2318;
        Ok(())
    }
    pub fn camera_central_tail(
        &mut self,
        session: &mut Session<'_>,
    ) -> Result<(), camera_bridge::RequestError> {
        if self.camera_bridge.is_none() {
            return Ok(());
        }
        let admission = self.supplied_camera_admission(session, true)?;
        let central = if let Some(process) = &self.process_runtime {
            let identity = self
                .camera_bridge
                .as_ref()
                .expect("checked camera bridge")
                .central_identity()?;
            Some(process.begin_central(identity).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let exchanged = self.exchange_camera_with_session(
            session,
            camera_bridge::Operation::CentralTail { admission },
        );
        let mut observation = match exchanged {
            Ok(Some(value)) => value,
            Ok(None) => {
                if let (Some(process), Some(token)) = (&self.process_runtime, central) {
                    let _ = process.fail_central(token);
                }
                return Err("Camera bridge disappeared during admitted central".into());
            }
            Err(error) => {
                if let (Some(process), Some(token)) = (&self.process_runtime, central) {
                    let _ = process.fail_central(token);
                }
                return Err(error);
            }
        };
        {
            //All already-committed camera effects precede fallible C/world projection.
            Self::apply_camera_effects(&mut session.hooks.timers, &observation);
            //A completed ack's timers survive even a later process-token/lock
            //failure. Only this operation can satisfy its quit tail obligation.
            if let (Some(process), Some(token)) = (&self.process_runtime, central) {
                process
                    .complete_central_tail(token)
                    .map_err(|e| e.to_string())?;
            }
            Self::check_camera_finalization(&observation)?;
            if let Some(writeback) = observation.strategic_writeback.take() {
                writeback.commit(session)?;
            }
            self.observe_camera(&observation)?;
        }
        Ok(())
    }
    #[cfg(test)]
    fn complete_camera_central(
        &mut self,
        tasks: &mut [openmt2001::timers::Task],
        observation: camera_bridge::Observation,
    ) -> Result<(), String> {
        Self::apply_camera_effects(tasks, &observation);
        self.observe_camera(&observation)
    }
    fn apply_camera_effects(
        tasks: &mut [openmt2001::timers::Task],
        observation: &camera_bridge::Observation,
    ) {
        for effect in &observation.task_effects {
            match *effect {
                camera_bridge::TaskEffect::SetEnabled { mask, enabled } => {
                    for task in tasks.iter_mut() {
                        if u32::from_le_bytes(task[4..8].try_into().unwrap()) & mask != 0 {
                            task[0] = u8::from(enabled);
                        }
                    }
                }
                camera_bridge::TaskEffect::ClearElapsed => {
                    for task in tasks.iter_mut() {
                        task[12..16].fill(0);
                    }
                }
            }
        }
    }
    pub fn prompt_updates(&self) -> u64 {
        self.prompt_updates
    }
    pub fn interface_ticks(&self) -> u64 {
        self.interface_ticks
    }
    pub fn auction_save_state(&self) -> Option<openmt2001::session_save::AuctionHostState> {
        Some(openmt2001::session_save::AuctionHostState {
            controls: self
                .auction
                .as_ref()
                .map(|auction| auction.controls.clone())
                .unwrap_or_default(),
            visible: self.auction.as_ref().is_some_and(|auction| auction.visible),
            interface_ticks: self.interface_ticks,
            announcement_seconds: self.auction_seconds,
            announcement_dispatch: self.saved_announcement_dispatch(),
        })
    }
    pub fn restore_auction_widgets(
        &mut self,
        state: Option<&openmt2001::session_save::AuctionHostState>,
        session: &Session<'_>,
    ) -> Result<(), String> {
        if let Some(state) = state {
            self.collect_prompt_promotions();
            self.announcement_dispatch = state.announcement_dispatch;
            self.prompt_promotions_seen = self.pending_prompts.len();
            self.interface_ticks = state.interface_ticks;
            self.auction_seconds = state.announcement_seconds;
            if session.saved_logic_mode == Some(2) {
                let auction = self
                    .auction
                    .as_mut()
                    .ok_or("V2 auction widgets have no rebuilt auction scene")?;
                let rebuilt_sound = auction.controls.timer.sound;
                auction.controls = state.controls.clone();
                auction.controls.timer.sound = rebuilt_sound;
                auction.visible = state.visible;
                auction.info = Some(openmt2001::auction_panel::Info::from_session(session)?);
                auction.refresh_participants(session)?;
                // V2 restores the retained phase-two widget group. Native
                //464ee0 shows565b9c and565ba8 together (464f0f..464f41).
                // Vanilla465490/464aa0 only rebuilds the scene/turn labels;
                // it does not issue this show after the constructor reset.
                // Reconstruct only Time visibility from the saved group,
                // without replaying the phase setter or gameplay callbacks.
                let mut runtime = self
                    .time_runtime
                    .lock()
                    .map_err(|_| "Time runtime poisoned")?;
                if state.visible {
                    runtime.show(current_cash(session)?, 1)?;
                } else {
                    runtime.hide(1)?;
                }
            } else {
                // Announcement has not prepared a scene; settlement releases it.
                self.auction = None;
                if session.world.auction.controller.record[0x7d] != 0 {
                    // 41d700 opens with empty seconds; 41d900 writes the
                    // next whole-second boundary from the restored count.
                    self.auction_seconds = None;
                }
            }
        }
        Ok(())
    }
    pub fn set_running(&mut self, running: bool) {
        if self.stop_retired_camera() {
            return;
        }
        let was_running = self.running;
        self.running = running
            && !self.camera_retired()
            && self.failure.is_none()
            && (self.options_resume.is_none() || self.policy.scheduler.network_enabled)
            && !self.result_completed
            && !self.direct_end_started();
        if self.running != was_running {
            eprintln!(
                "[simulation] {}{}",
                if self.running { "RUNNING" } else { "PAUSED" },
                if self.options_resume.is_some() {
                    " (Options)"
                } else {
                    ""
                }
            );
        }
    }
    /// V2 saves retain the reason bytes. A cold Host must recover the player
    /// latch before its initial focus snapshot, or the first press adds a second hold.
    pub fn restore_player_pause(&mut self, pause: &openmt2001::pause::State) {
        self.player_paused = pause.bytes[3] != 0;
    }
    pub fn player_paused(&self) -> bool {
        self.player_paused
    }
    /// 43e5f0 toggles only its own reason3, then calls the process audio
    /// wrapper. Options and script pauses retain their independent counts.
    pub fn toggle_player_pause(
        &mut self,
        pause: &mut openmt2001::pause::State,
        timers: &mut [openmt2001::timers::Task],
        audio: impl FnOnce(bool, i8) -> Result<(), String>,
    ) -> Result<(), String> {
        let network = if let Some(process) = &self.process_runtime {
            process
                .byte(process_runtime::Byte::Network93bbb9)
                .map_err(|e| e.to_string())?
                != 0
        } else {
            self.policy.scheduler.network_enabled
        };
        if network
            || self.options_resume.is_some()
            || self.stats.is_some()
            || self.result_request.is_some()
            || self.failure.is_some()
            || self.camera_retired()
        {
            return Ok(());
        }
        self.player_paused = !self.player_paused;
        let mut apply = |change: openmt2001::pause::Timers, _: &mut openmt2001::pause::State| {
            change.apply(timers);
            Ok(())
        };
        if self.player_paused {
            pause.pause(3, &mut apply)?;
        } else {
            pause.unpause(3, &mut apply)?;
        }
        let result = audio(!self.player_paused, pause.bytes[3] as i8);
        if let Err(error) = &result {
            self.fail(error.clone());
        }
        result
    }
    /// Apply one received offline host focus operation, before the next frame.
    /// The required provider finishes device/input and guarded frontend-audio
    /// effects first. Player running and all ordinary pause owners stay intact.
    pub fn focus(
        &mut self,
        pause: &mut openmt2001::pause::State,
        timers: &mut [openmt2001::timers::Task],
        focused: bool,
        prefix: impl FnOnce(i8) -> Result<openmt2001::native_input::focus::Prefix, String>,
    ) -> Result<(), String> {
        if self.stop_retired_camera() {
            return Err("Focus Session retired".into());
        }
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        let result = (|| {
            let prefix = prefix(pause.bytes[3] as i8)?;
            if prefix == openmt2001::native_input::focus::Prefix::ReceiverAbsent {
                return Ok(());
            }
            // Native tests this gate after the frontend callback, not instead
            // of it. No fabricated success when a required provider is absent.
            let blocked = if let Some(process) = &self.process_runtime {
                process
                    .byte(process_runtime::Byte::Network93bbb9)
                    .map_err(|e| e.to_string())?
                    != 0
            } else {
                self.policy.scheduler.network_enabled
            };
            if focused {
                pause.focus_gained(blocked, |change, _| {
                    change.apply(timers);
                    Ok(())
                })
            } else {
                pause.focus_lost(blocked, |change, _| {
                    change.apply(timers);
                    Ok(())
                })
            }
        })();
        if let Err(error) = &result {
            self.fail(error.clone());
        }
        result
    }
    ///49e860/49e994 local Options owns one reason0 transition. The UI's
    ///oneshot acknowledgement is sent only after this actual owner operation.
    ///Keep the existing player-run latch distinct from native pause bytes.
    ///In a network game (93bbb9) 49e860 pauses nothing: the menu opens over
    ///the running simulation, and the deadline and barrier reasons stay
    ///owned by their network producers.
    pub fn options(
        &mut self,
        pause: &mut openmt2001::pause::State,
        timers: &mut [openmt2001::timers::Task],
        open: bool,
    ) -> Result<(), String> {
        if self.stop_retired_camera() {
            return Err("Options session retired".into());
        }
        let network = self.policy.scheduler.network_enabled;
        if open {
            // 48b560 already holds the terminal modal, before 48b490 runs.
            if self.outcome_callback_seen || self.result_request.is_some() || self.result_completed
            {
                return Ok(());
            }
            if let Some(error) = &self.failure {
                return Err(error.clone());
            }
            if self.options_resume.is_none() {
                if !network {
                    pause.pause(0, |change, _| {
                        change.apply(timers);
                        Ok(())
                    })?;
                }
                self.options_resume = Some(self.running);
                if !network {
                    self.set_running(false);
                }
            }
        } else if let Some(running) = self.options_resume {
            self.options_resume = None;
            if !network {
                pause.unpause(0, |change, _| {
                    change.apply(timers);
                    Ok(())
                })?;
                self.set_running(running);
            }
        }
        Ok(())
    }

    ///Recheck the SAME worker/Session at ordinary captured-save consumption.
    ///This is a current modal hold check, not a native construction token.
    pub fn options_save_allowed(
        &self,
        pause: &openmt2001::pause::State,
        timers: &[openmt2001::timers::Task],
    ) -> bool {
        // A network game never holds the simulation for Options, and 49e860
        // disables its Save action, so no manual save is ever consumed there.
        !self.policy.scheduler.network_enabled
            && !self.outcome_callback_seen
            && self.result_request.is_none()
            && !self.result_completed
            && !self.direct_end_started()
            && self.options_resume.is_some()
            && !self.running
            && self.failure.is_none()
            && !self.camera_retired()
            && pause.bytes[0] != 0
            && pause.bytes[8] != 0
            && timers
                .iter()
                .filter(|t| u32::from_le_bytes([t[4], t[5], t[6], t[7]]) & 2 != 0)
                .all(|t| t[0] == 0)
    }
    /// Project only this live Options owner's transient pause into a cold-load
    /// continuation. The actual Session stays held until the UI closes Options.
    /// Other reason0 holders, other reasons, timer padding and accumulators stay.
    pub fn options_save_projection(
        &self,
        pause: &openmt2001::pause::State,
        timers: &[openmt2001::timers::Task],
    ) -> Result<Option<(openmt2001::pause::State, Vec<openmt2001::timers::Task>)>, String> {
        if self.options_resume.is_none() {
            return Ok(None);
        }
        if !self.options_save_allowed(pause, timers) {
            return Err("Options save owner is not held".into());
        }
        // Native unpause is signed. A wrapped/nonpositive count cannot account
        // for the one owned release: refuse rather than clear or repair it.
        if pause.bytes[0] as i8 <= 0 {
            return Err("Options save pause count cannot release one owner".into());
        }
        let mut continuation = pause.clone();
        let mut tasks = timers.to_vec();
        continuation.unpause(0, |change, _| {
            change.apply(&mut tasks);
            Ok(())
        })?;
        Ok(Some((continuation, tasks)))
    }
    /// Everything a manual save of `session` reads from this Host. Every
    /// manual write reads this view, so it is where a network game's disabled
    /// Save (49e860) is enforced against a stale menu that still offers it.
    pub fn save_view(
        &self,
        session: &Session<'_>,
    ) -> Result<openmt2001::session_save::HostSaveView, String> {
        if self.policy.scheduler.network_enabled || session.connected.is_some() {
            return Err("Save is disabled in a network game".into());
        }
        if self.direct_end_started() {
            return Err("Save is disabled while Game.End retires the session".into());
        }
        Ok(openmt2001::session_save::HostSaveView {
            options: self.options_save_projection(&session.world.pause, &session.hooks.timers)?,
            auction: self.auction_save_state(),
        })
    }
    /// Native 481910 chooses one or four logic/interface passes per timer
    /// callback in an offline game; 481940 toggles between those settings.
    pub fn set_fast(&mut self, fast: bool) {
        if !self.policy.scheduler.network_enabled {
            self.policy.scheduler.iterations = if fast { 4 } else { 1 };
        }
    }
    pub fn toggle_speed(&mut self) {
        self.set_fast(self.policy.scheduler.iterations == 1);
    }
    /// Admit a window control using the same gate as the panel traversal.
    pub fn toggle_speed_control(&mut self, pause: &openmt2001::pause::State) {
        if self.interface_input_enabled(pause) {
            self.toggle_speed();
        }
    }
    /// Step game speed (`1x/2x/4x` or opt-in single-player turbo `8x/16x`),
    /// enforcing the multiplayer `<= 4x` lockstep safety cap.
    pub fn step_speed(&mut self, action: turbo_speed::Action, turbo_enabled: bool) {
        self.policy.scheduler.iterations = turbo_speed::step(
            self.policy.scheduler.iterations,
            action,
            turbo_enabled,
            self.policy.scheduler.network_enabled,
        );
    }
    /// Admit a speed-stepping hotkey using the same pause gate as the HUD speed
    /// button, except `ClampStandard` which always drops turbo speed back to `<= 4x`.
    pub fn step_speed_control(
        &mut self,
        pause: &openmt2001::pause::State,
        action: turbo_speed::Action,
        turbo_enabled: bool,
    ) {
        turbo_speed::enforce_multiplayer_cap(
            &mut self.policy.scheduler.iterations,
            self.policy.scheduler.network_enabled,
        );
        if action == turbo_speed::Action::ClampStandard || self.interface_input_enabled(pause) {
            self.step_speed(action, turbo_enabled);
        }
    }
    pub fn interface_input_enabled(&self, pause: &openmt2001::pause::State) -> bool {
        !self.policy.calendar.suppress_rollover_query && pause.bytes[3] as i8 <= 0
    }
    /// Original428dc0 child1 ->428b30. This informational prompt changes
    /// neither GUI/camera mode nor any pause owner;429b50 selects offline1x.
    pub fn scenario_reminder(&mut self, level: &openmt2001::level_catalog::Level, objective: i32) {
        self.sync_prompt_owner();
        let request = prompt_queue::scenario_reminder(
            level,
            self.policy.scheduler.network_enabled,
            objective,
        );
        if self.room_prompts_active {
            // 0x428b30 presents g_auction_modal while an auction runs: the
            // room's own owner and four-slot queue (429b50 allocates in the
            // panel's own queue), never the city's.
            self.submit_room_prompt(request);
        } else {
            self.pending_prompts.push(request);
        }
        if !self.policy.scheduler.network_enabled {
            self.policy.scheduler.iterations = 1;
        }
    }
    /// Original Manager12/2 reaches49dcb0; local games add pause reason0.
    /// Repeated UI polls cannot reopen the modal or add another pause reason.
    pub fn stats_action(
        &mut self,
        session: &mut Session<'_>,
        action: openmt2001::stats_panel::Action,
    ) -> Result<(), String> {
        match action {
            openmt2001::stats_panel::Action::Open => {
                if self.stats.is_some() || self.result_completed {
                    return Ok(());
                }
                let state = openmt2001::stats_panel::State::show(
                    session.world.objective.kind,
                    self.game_active,
                    session.roster.manager.players.len(),
                )?;
                if self.game_active && !self.policy.scheduler.network_enabled {
                    let timers = &mut session.hooks.timers;
                    session.world.pause.pause(0, |change, _| {
                        change.apply(timers);
                        Ok(())
                    })?;
                }
                self.stats = Some(state);
            }
            openmt2001::stats_panel::Action::Close => {
                self.close_statistics(&mut session.world.pause, &mut session.hooks.timers)?;
            }
            openmt2001::stats_panel::Action::Cycle(right) => {
                if let Some(state) = &mut self.stats {
                    state.cycle(right, session.world.objective.kind, self.game_active);
                }
            }
            openmt2001::stats_panel::Action::Toggle(slot) => {
                if let Some(state) = &mut self.stats {
                    state.toggle(slot)?;
                }
            }
        }
        Ok(())
    }
    fn close_statistics(
        &mut self,
        pause: &mut openmt2001::pause::State,
        timers: &mut [openmt2001::timers::Task],
    ) -> Result<(), String> {
        if self.stats.take().is_some() && self.game_active && !self.policy.scheduler.network_enabled
        {
            pause.unpause(0, |change, _| {
                change.apply(timers);
                Ok(())
            })?;
        }
        Ok(())
    }
    /// Queue 48a6d0's refusal modal: Blake's portrait, the insufficient-cash
    /// title, one confirm button. Outside network play its 43be20 also ends the current
    /// scheduler batch, as for a property offer.
    pub fn refuse_insufficient_cash(&mut self) -> Result<(), String> {
        for &(address, args) in &openmt2001::construction::INSUFFICIENT_CASH_CALLS {
            if address == 0x43be20 && !self.policy.scheduler.network_enabled {
                self.policy.scheduler.iterations = 1;
            }
            let mut arguments = [0; 4];
            arguments[..args.len()].copy_from_slice(args);
            human_dialog_ui(
                &mut self.pending_prompts,
                address,
                arguments,
                args.len(),
                None,
            )?;
        }
        Ok(())
    }
    pub fn dismiss_market_share(&mut self) {
        self.market_share.dismiss();
    }
    pub fn fail(&mut self, error: String) {
        self.running = false;
        let _ = transport_requests::submit(
            &self.transport_audio,
            transport_requests::Operation::Construction([[None; 2]; 4]),
        );
        if self.failure.is_none() {
            eprintln!("[simulation error] {error}");
            eprintln!(
                "[simulation] Stopped at an incomplete boundary; this session cannot safely resume."
            );
            self.failure = Some(error);
        }
    }
    fn comparison_data(
        session: &Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<openmt2001::comparison::Data, String> {
        let players = openmt2001::player_info::Snapshot::from_runtime(
            &session.roster.manager,
            &session.world.ledgers.players,
            session.roster.status.current_player,
        )?;
        openmt2001::comparison::Data::from_runtime(
            &session.world,
            &players.records,
            assets.image,
            0x591318,
        )
    }
    fn refresh_comparison(
        &mut self,
        session: &Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        let data = Self::comparison_data(session, assets)?;
        if let Some(runtime) = &mut self.comparison {
            runtime.refresh(data);
        } else {
            self.comparison = Some(openmt2001::comparison::Runtime::new(data));
        }
        Ok(())
    }
    /// Tick the retained subscription independently of how its city sample is read.
    fn tick_report_activity(
        &mut self,
        sample: impl FnOnce(
            &openmt2001::business_report::activity::Subscription,
        ) -> openmt2001::business_report::activity::Update,
    ) -> Result<bool, String> {
        // This host never runs the media probe, so 8fca98 stays awaiting for
        // the whole process (see intro/pause_keys.rs). No result means the
        // media branch is not taken; it must not end the session.
        let blocked = match self
            .process_runtime
            .as_ref()
            .map(|process| process.byte(process_runtime::Byte::Media8fca98))
        {
            None | Some(Err(process_runtime::Error::MediaProbeUnavailable)) => false,
            Some(Ok(byte)) => byte != 0,
            Some(Err(error)) => return Err(error.to_string()),
        };
        let mut closed = false;
        if let Some(report) = &self.report_activity {
            let retained = report.tick(blocked, || {
                let sample = sample(report);
                closed = matches!(sample, Ok(None));
                sample
            });
            if !retained {
                self.report_activity = None;
            }
        }
        Ok(closed)
    }
    fn refresh_reports(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        if self.tick_report_activity(|report| report.sample(session))? {
            // 43bed0 clears open345, then B418f70/H40c500 hide callbacks
            // submit the current player's pending terms and restore A.
            // Automatic invalidation emits no click sound or tutorial event.
            let player = session
                .roster
                .manager
                .players
                .iter()
                .find(|p| p.reference == session.roster.status.current_player)
                .ok_or("Report close current player missing")?;
            let player = i32::from(player.bytes[0x1bc]);
            let mut commands = Vec::new();
            openmt2001::economy::submit_business_terms(
                &mut session.world.ledgers.businesses,
                player,
                |command, _| {
                    commands.push(command);
                    Ok(())
                },
            )?;
            for command in commands {
                session.submit_command(
                    openmt2001::live_commands::Command::Terms(command),
                    assets,
                    |event| {
                        Err(format!(
                            "Immediate report-close callback requires {event:?}"
                        ))
                    },
                )?;
            }
        }
        Ok(())
    }
    pub fn select_comparison(
        &mut self,
        session: &Session<'_>,
        assets: &CommandAssets<'_, '_>,
        mode: usize,
    ) -> Result<(), String> {
        if self.comparison.is_none() {
            self.refresh_comparison(session, assets)?;
        }
        let data = Self::comparison_data(session, assets)?;
        self.comparison.as_mut().unwrap().select(mode, data)
    }
    /// Headless interaction poll: drains prompts and refreshes active auction
    /// controls identically to [`Self::status`], skipping UI-only report panels.
    pub fn poll_headless_interaction(
        &mut self,
        session: &Session<'_>,
    ) -> (Option<Auction>, Vec<prompt_queue::Request>) {
        self.collect_script_prompts(session);
        let _ = self.publish_prompts();
        let prompts = std::mem::take(&mut self.pending_prompts);
        self.prompt_promotions_seen = 0;
        self.prompt_closes_seen = 0;
        let mut auction = self.auction.clone();
        if let Some(auction) = &mut auction {
            auction.hidden_bid_toggle_enabled = !self.policy.scheduler.network_enabled;
            auction.bid_voice_gate = self.policy.ai_event_gate;
            if let Err(error) = auction.refresh_participants(session) {
                self.fail(error);
            }
            match openmt2001::auction_panel::Info::from_session(session) {
                Ok(info) => auction.info = Some(info),
                Err(error) => self.fail(error),
            }
        }
        (auction, prompts)
    }

    pub fn status(&mut self, session: &Session<'_>) -> Status {
        self.collect_script_prompts(session);
        let prompt_state = self.publish_prompts();
        let prompts = std::mem::take(&mut self.pending_prompts);
        self.prompt_promotions_seen = 0;
        self.prompt_closes_seen = 0;
        let auction_notice =
            match openmt2001::auction_notice::Notice::from_session(session, self.auction_seconds) {
                Ok(notice) => notice,
                Err(error) => {
                    self.fail(error);
                    None
                }
            };
        let mut auction = self.auction.clone();
        if let Some(auction) = &mut auction {
            auction.hidden_bid_toggle_enabled = !self.policy.scheduler.network_enabled;
            auction.bid_voice_gate = self.policy.ai_event_gate;
            // Publish names, authoritative cash and the final controller state
            // together, including AI actions and restored auction sessions.
            if let Err(error) = auction.refresh_participants(session) {
                self.fail(error);
            }
            match openmt2001::auction_panel::Info::from_session(session) {
                Ok(info) => auction.info = Some(info),
                Err(error) => self.fail(error),
            }
        }
        let notices = match self.notices.view(session) {
            Ok(notices) => notices,
            Err(error) => {
                self.fail(error);
                Vec::new()
            }
        };
        let card_entry = match session
            .roster
            .manager
            .players
            .iter()
            .find(|p| p.reference == session.roster.status.current_player)
            .ok_or_else(|| "Card entry current player missing".to_string())
            .and_then(|p| {
                openmt2001::card_panel::Entry::player(
                    p,
                    session.world.city.auction.controller.reference != 0
                        && session.world.city.auction.controller.record[0x7c] != 0,
                )
            }) {
            Ok(entry) => entry,
            Err(error) => {
                self.fail(error);
                Default::default()
            }
        };
        let financial = match openmt2001::player_info::Snapshot::from_runtime(
            &session.roster.manager,
            &session.world.ledgers.players,
            session.roster.status.current_player,
        ) {
            Ok(snapshot) => Some(snapshot),
            Err(error) => {
                self.fail(error);
                None
            }
        };
        let city_people_rows = match openmt2001::city_people::Report::live_counts(&session.world) {
            Ok((total, counts)) => {
                if let Some((cached_total, cached_counts, rows)) = &self.cached_city_people
                    && *cached_total == total
                    && *cached_counts == counts
                {
                    Some(rows.clone())
                } else {
                    match openmt2001::city_people::Report::rows_from_counts(total, counts) {
                        Ok(rows) => {
                            self.cached_city_people = Some((total, counts, rows.clone()));
                            Some(rows)
                        }
                        Err(error) => {
                            self.fail(error);
                            None
                        }
                    }
                }
            }
            Err(error) => {
                self.fail(error);
                None
            }
        };
        let (time_display, card_visual) = {
            let runtime = self.time_runtime.lock().expect("Time runtime poisoned");
            let instance = usize::from(self.auction.is_some());
            (
                runtime.widgets[instance].display(),
                runtime.chance_visuals[instance],
            )
        };
        let stats = match self
            .stats
            .as_ref()
            .map(|state| openmt2001::stats_panel::Snapshot::from_session(session, state))
            .transpose()
        {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.fail(error);
                None
            }
        };
        Status {
            direct_end_pending: self.direct_end_pending(),
            end_presentation: self.direct_end.take_presentation(),
            autosave: self.autosave_status.clone(),
            connection_lost: session.connected.as_ref().and_then(|link| {
                let limit = openmt2001::network::transport::SILENCE_LIMIT.as_secs();
                if let Some(peer) = link.worker.waiting_peer() {
                    Some(openmt2001::engine_wording::waiting_for_peer_lines(
                        &peer.name,
                        peer.was_host,
                        limit,
                    ))
                } else {
                    link.worker.silent_peer().map(|peer| {
                        openmt2001::engine_wording::silent_peer_lines(
                            &peer.name,
                            peer.was_host,
                            limit,
                        )
                    })
                }
            }),
            session_lost_notice: session
                .connected
                .as_ref()
                .and_then(|link| link.worker.session_lost())
                .map(|reason| {
                    (
                        openmt2001::engine_wording::SESSION_LOST_TITLE,
                        openmt2001::engine_wording::session_lost_notice(
                            reason,
                            openmt2001::network::transport::SILENCE_LIMIT.as_secs(),
                        ),
                    )
                }),
            is_spectating: session
                .connected
                .as_ref()
                .is_some_and(|link| link.commands.is_spectator()),
            connected_host_lost: session.connected_host_lost(),
            reconnect_credentials: session
                .connected
                .as_ref()
                .filter(|link| !link.commands.is_spectator())
                .and_then(|link| link.worker.reconnect_credentials()),
            time_display,
            cash_arrow: self.cash_arrow,
            window_texture: session.window_texture.pending(),
            hover_colour: self.hover_colour.clone(),
            pulse_lights: session.pulse_lights.clone(),
            chimney_smoke: session.chimney_smoke.clone(),
            demolition_points: session.demolition_points.clone(),
            demolished_buildings: std::mem::take(&mut self.demolished_buildings),
            traded_buildings: std::mem::take(&mut self.traded_buildings),
            stats,
            comparison: self.comparison.as_ref().map(|state| {
                let mut snapshot = state.snapshot.clone();
                snapshot.presentation.observe_cash_status(
                    &session.world.objective.cash_statuses,
                    session.world.clock.timing[0],
                );
                snapshot
            }),
            chat: session
                .connected
                .as_ref()
                .and_then(|c| c.worker.chat_view()),
            market_share: self.market_share.snapshot.clone(),
            result_request: self.result_request,
            result_notice: session.world.city.result_notice,
            result_review: self.result_review(&session.catalog),
            player_panels: self.player_panels,
            financial,
            business_owner: session
                .roster
                .manager
                .players
                .iter()
                .find(|p| p.reference == session.roster.status.current_player)
                .map(|p| p.bytes[0x1bc].wrapping_add(1)),
            current_player_active: session
                .roster
                .manager
                .players
                .iter()
                .find(|p| p.reference == session.roster.status.current_player)
                .is_some_and(|p| p.bytes[0x10] != 0),
            city_people_rows,
            tutorial_controls: self.tutorial_controls,
            source_picking: self
                .process_runtime
                .as_ref()
                .and_then(|p| p.picking_projection().ok()),
            tutorial_arrows: self.tutorial_arrows.clone(),
            tutorial_message: session
                .hooks
                .script_prompt()
                .filter(|r| r.dialog.is_some_and(|d| d.button_count == 0)),
            prompt_closes: std::mem::take(&mut self.pending_prompt_closes),
            tutorial_enabled_controls: self.tutorial_enabled_controls.iter().copied().collect(),
            tutorial_interaction: self.tutorial_interaction,
            tutorial_camera_events: self.tutorial_camera_events.clone(),
            tutorial_build_type: if session.tutorial_state == 1 {
                self.tutorial_build_type
            } else {
                -1
            },
            tutorial_build_use: if session.tutorial_state == 1 {
                self.tutorial_build_use
            } else {
                999
            },
            tutorial_completed: self.tutorial_completed,
            tutorial_session: session.tutorial_state == 1,
            event_list_visible: self.event_list_visible,
            event_list_settled: self.event_list_visible && !self.event_list_opening,
            card: self.card.filter(|_| self.card_visible),
            card_visual,
            card_entry,
            day_night_flags: self.day_night_flags,
            notices,
            auction,
            running: self.running,
            speed: self.policy.scheduler.iterations,
            synchronization: session
                .connected
                .as_ref()
                .map(|c| c.synchronization.samples.status.clone()),
            network_enabled: self.policy.scheduler.network_enabled,
            script_paused: session.world.pause.has_reason(),
            interface_input_enabled: self.interface_input_enabled(&session.world.pause),
            input_suppressed: self.policy.calendar.suppress_rollover_query,
            pause_banner: self
                .game_active
                .then(|| session.world.pause.banner_caption())
                .flatten(),
            ticks: session.world.clock.timing[0],
            interface_ticks: self.interface_ticks,
            prompt_updates: self.prompt_updates,
            prompt_state,
            year: 1930 + session.world.clock.calendar[2] * 10 + session.world.clock.calendar[1],
            hour: session.world.clock.hour(),
            hour_fraction: session.world.clock.timing[2],
            failure: self.failure.clone(),
            ai_warning_count: self.ai_warnings.count,
            last_ai_warning: self.ai_warnings.last_message.clone(),
            pending_presentation: self.pending_presentation.iter().copied().collect(),
            prompts,
            auction_seconds: self.auction_seconds,
            auction_notice,
            auction_locked_categories: openmt2001::property_status::locked_categories(
                &session.world.categories,
            ),
        }
    }
    pub fn take_prompts(&mut self, session: &Session<'_>) -> Vec<prompt_queue::Request> {
        self.collect_script_prompts(session);
        self.collect_prompt_promotions();
        self.prompt_promotions_seen = 0;
        std::mem::take(&mut self.pending_prompts)
    }
    /// Deliver an enabled tutorial control action through the original Lua
    /// CATCHEVENT, then close the queued message when the script requests it.
    /// An admitted list hyperlink owns callback 6 without a registered button.
    pub fn tutorial_link_event(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        self.player_panels[0] = true;
        if !self.tutorial_started {
            return Ok(());
        }
        self.dispatch_tutorial_callback(session, assets, 6)
    }
    pub fn tutorial_event(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        control: u32,
    ) -> Result<(), String> {
        if self.failure.is_some() || session.tutorial_state != 1 || !self.tutorial_started {
            // Original48dc40 returns without dispatch when level+85c !=1.
            // Campaign builder controls share these producers with tutorials.
            return Ok(());
        }
        self.collect_script_prompts(session);
        if !self.tutorial_enabled_controls.contains(&control) {
            // Admission can change between the UI snapshot and this queued
            // input. A disabled control has no callback or simulation mutation.
            return Ok(());
        }
        self.dispatch_tutorial_callback(session, assets, control)
    }
    /// Native48dc40 receives a callback from an already admitted producer.
    /// Callback7 from numeric/list edits differs from registered controls
    /// 41..44/40. The producer owns input admission; this helper preserves the
    /// original active-level byte gate and synchronous prompt continuation.
    pub fn tutorial_producer_event(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        control: u32,
        callback: u32,
    ) -> Result<(), String> {
        if self.failure.is_some() || session.tutorial_state != 1 || !self.tutorial_started {
            return Ok(());
        }
        self.collect_script_prompts(session);
        if callback != 7 || !matches!(control, 40..=44) {
            return Err(format!(
                "Unsupported tutorial producer {control}/{callback}"
            ));
        }
        if !self.tutorial_enabled_controls.contains(&control) {
            return Ok(());
        }
        self.dispatch_tutorial_callback(session, assets, callback)
    }
    fn dispatch_tutorial_callback(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        callback: u32,
    ) -> Result<(), String> {
        if self.failure.is_some() || session.tutorial_state != 1 {
            return Ok(());
        }
        self.collect_script_prompts(session);
        session.dispatch_session_event("TutorialEvent", callback as i32, assets, false)?;
        self.collect_script_prompts(session);
        self.settle_direct_end(session, assets);
        Ok(())
    }
    /// A committed 3D navigation pick is admitted by the original tutorial
    /// whitelist before the retained CATCHEVENT_Picked3D callback. Native
    /// 4c3929/4c3979 dispatch 0 for block selection, 4c3beb/4c3cf6 dispatch
    /// 1 for block entry, 4c3958 sends 2 for building selection, and
    /// 4c3c82 sends 3 before the building-action UI.
    /// The script owns dismissal and the following prompt.
    pub fn tutorial_pick_callback(
        &self,
        pick: openmt2001::tutorial_two_interaction::Pick,
    ) -> Option<i32> {
        if self.tutorial_controls.picking_disabled || self.direct_end_started() {
            None
        } else {
            self.tutorial_interaction.callback(pick)
        }
    }
    pub fn tutorial_pick(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        pick: openmt2001::tutorial_two_interaction::Pick,
    ) -> Result<bool, String> {
        if self.failure.is_some() {
            return Ok(false);
        }
        self.collect_script_prompts(session);
        // 4c38d0/4c3b80 have no tutorial-byte or active-prompt gate. The
        // admitted world pick and the live picking flags own this callback.
        let dispatched =
            self.dispatch_picked3d(pick, session.world.pause.bytes[3] as i8, |callback| {
                session.dispatch_session_event("Picked3D", callback, assets, false)
            })?;
        self.collect_script_prompts(session);
        self.settle_direct_end(session, assets);
        Ok(dispatched)
    }
    fn dispatch_picked3d(
        &self,
        pick: openmt2001::tutorial_two_interaction::Pick,
        reason3: i8,
        mut dispatch: impl FnMut(i32) -> Result<(), String>,
    ) -> Result<bool, String> {
        // Central 4ba95a suppresses actions for a positive signed pause byte.
        // Selection itself does not use this gate.
        if pick.is_action() && reason3 > 0 {
            return Ok(false);
        }
        let Some(callback) = self.tutorial_pick_callback(pick) else {
            return Ok(false);
        };
        dispatch(callback)?;
        Ok(true)
    }
    pub fn human_card(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        action: openmt2001::session::cards::Action,
    ) -> Result<(), String> {
        if self.failure.is_some() {
            return Err("Stopped session cannot accept card controls".into());
        }
        if !self.interface_input_enabled(&session.world.pause) {
            return Ok(());
        }
        if matches!(action, openmt2001::session::cards::Action::Open) {
            let player = session
                .roster
                .manager
                .players
                .iter()
                .find(|p| p.reference == session.roster.status.current_player)
                .ok_or("Card current player missing")?;
            if !openmt2001::card_panel::Entry::player(
                player,
                session.world.city.auction.controller.reference != 0
                    && session.world.city.auction.controller.record[0x7c] != 0,
            )?
            .can_open()
            {
                return Ok(());
            }
        }
        if let openmt2001::session::cards::Action::Button { button, .. } = action
            && (!self.card_visible
                || !self
                    .card
                    .is_some_and(|p| p.buttons.get(button as usize) == Some(&true)))
        {
            return Ok(());
        }
        let network = [
            self.policy.scheduler.network_enabled,
            self.policy.scheduler.network_override,
        ];
        session.human_card(action, assets, network, |call, player| {
            match call {
                openmt2001::event_cards::human::Call::Present(card) => {
                    self.card = Some(openmt2001::card_panel::Panel::present(
                        card,
                        player,
                        assets.image,
                    )?)
                }
                openmt2001::event_cards::human::Call::Activate => {
                    if !self.card_visible {
                        self.pending_presentation.insert(0x41b430);
                        let card = self
                            .card
                            .as_ref()
                            .ok_or("Card activation has no presented panel")?
                            .card;
                        let positive = gameplay_requests::card_open_positive(assets.image, card)?;
                        gameplay_requests::enqueue(
                            &self.gameplay_sound,
                            gameplay_requests::Operation::CardOpen { positive },
                        )?;
                    }
                    self.card_visible = true;
                }
                openmt2001::event_cards::human::Call::Close => self.card_visible = false,
                other => return Err(format!("Unresolved card presentation {other:?}")),
            }
            Ok(())
        })
    }
    pub fn business_operation(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        building: usize,
        action: openmt2001::business_controls::Action,
    ) -> Result<bool, String> {
        if self.failure.is_some() {
            return Err("Stopped session cannot accept building operations".into());
        }
        let network = [
            self.policy.scheduler.network_enabled,
            self.policy.scheduler.network_override,
        ];
        session.business_operation(building, action, assets.image, network, |call| {
            match call {
                openmt2001::business_controls::Call::Ui {
                    address,
                    arguments,
                    count,
                } => {
                    if address == 0x43be20 && !network[0] {
                        self.policy.scheduler.iterations = 1;
                    }
                    human_dialog_ui(
                        &mut self.pending_prompts,
                        address,
                        [arguments[0], arguments[1], arguments[2], 0],
                        count,
                        None,
                    )
                }
                // Building pending bytes were retained by the original producer;
                // the next authoritative inspection determines disabled controls.
                openmt2001::business_controls::Call::Disable(_)
                | openmt2001::business_controls::Call::ClearConversionSelection => Ok(()),
                other => Err(format!(
                    "Unresolved building operation presentation {other:?}"
                )),
            }
        })
    }
    pub fn property_rights(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        category: u32,
        panel_mode: u8,
        activate: bool,
    ) -> Result<openmt2001::property_rights::Inspection, String> {
        if activate {
            if self.failure.is_some() {
                return Err("Stopped session cannot activate building rights".into());
            }
            let inspection = session.activate_property_rights(category, panel_mode)?;
            // Original 41ffef calls 4050d0 before 41fff4 publishes event91.
            // Keep the worker transaction ahead of the tutorial continuation.
            self.tutorial_event(session, assets, 91)?;
            Ok(inspection)
        } else {
            session.inspect_property_rights(category, panel_mode)
        }
    }
    pub fn inspect_property_offer(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        category: u32,
        panel: openmt2001::property_offer::Panel,
        initialize_amount: bool,
    ) -> Result<openmt2001::session::property::Inspection, String> {
        session.inspect_property_offer_display(
            category,
            panel,
            initialize_amount,
            self.auction.as_ref().is_some_and(|auction| auction.visible),
            assets,
        )
    }
    pub fn property_offer(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        category: u32,
        panel: openmt2001::property_offer::Panel,
    ) -> Result<openmt2001::session::property::Inspection, String> {
        if self.failure.is_some() {
            return Err("Stopped session cannot accept property offers".into());
        }
        let inspection = self.inspect_property_offer(session, assets, category, panel, false)?;
        if inspection.panel.action_visible == 0 {
            return Ok(inspection);
        }
        session.submit_property_offer_panel(category, inspection.panel, assets, |event| {
            use openmt2001::{live_commands::Event, property_offer::Call};
            match event {
                Event::PropertyOffer(Call::Ui {
                    address,
                    arguments,
                    count,
                }) => {
                    if openmt2001::construction::INSUFFICIENT_CASH_CALLS
                        .iter()
                        .any(|(expected, _)| *expected == address)
                    {
                        if address == 0x43be20 && !self.policy.scheduler.network_enabled {
                            self.policy.scheduler.iterations = 1;
                        }
                        human_dialog_ui(
                            &mut self.pending_prompts,
                            address,
                            [arguments[0], arguments[1], arguments[2], 0],
                            usize::from(count),
                            None,
                        )
                    } else if matches!(
                        address,
                        0x442960 | 0x441940 | 0x441220 | 0x42efb0 | 0x42ee70 | 0x442af0
                    ) {
                        // The returned authoritative panel carries these widget
                        // changes. The UI owns its geometry and pointer state.
                        Ok(())
                    } else {
                        Err(format!("Unresolved property offer widget {address:08x}"))
                    }
                }
                Event::PropertyOffer(Call::RefreshProperty)
                | Event::PlayerMessageRoute {
                    route: openmt2001::player_messages::Route::PropertyRefresh { .. },
                    ..
                } => {
                    self.pending_presentation.insert(0x405260);
                    Ok(())
                }
                other => Err(format!("Unresolved property offer presentation {other:?}")),
            }
        })
    }
    fn collect_script_closes(&mut self, session: &Session<'_>, boundary: usize) {
        while session
            .hooks
            .script_prompt_closes
            .get(self.script_closes_seen)
            == Some(&boundary)
        {
            self.route_script_close();
            self.script_closes_seen += 1;
        }
    }
    /// ui_dismiss_prompt (lua/bridge/scripter_window.cpp) closes the room's modal
    /// while auction_camera_changed == 2, else the city modal.
    fn route_script_close(&mut self) {
        self.sync_prompt_owner();
        if self.room_prompts_active {
            self.room_prompts.lock().dismiss_with(|_, _| {});
        } else {
            self.pending_prompt_closes.push(self.pending_prompts.len());
        }
    }
    pub fn collect_script_prompts(&mut self, session: &Session<'_>) {
        if self.stop_retired_camera() || (self.camera_bridge.is_some() && self.failure.is_some()) {
            return;
        }
        self.bind_direct_end(session);
        for index in self.commands_seen..session.hooks.commands.len() {
            self.collect_script_closes(session, index);
            let (command, arguments) = &session.hooks.commands[index];
            if let Err(error) = self.apply_tutorial_controls(command, arguments) {
                self.fail(error);
                return;
            }
            match command {
                level_script::Command::PlaySound => {
                    let result = match arguments.as_slice() {
                        [Value::Bytes(name)] => std::str::from_utf8(name)
                            .map_err(|_| "script sound filename is not UTF-8".to_owned())
                            .and_then(|name| {
                                gameplay_requests::enqueue(
                                    &self.gameplay_sound,
                                    gameplay_requests::Operation::Script {
                                        name: name.to_owned(),
                                    },
                                )
                            }),
                        _ => Err("script sound requires one filename".to_owned()),
                    };
                    if let Err(error) = result {
                        self.fail(error);
                    }
                }
                level_script::Command::Prompt | level_script::Command::TutorialMessage => {
                    let request = script_request(
                        arguments,
                        session.tutorial_state == 1,
                        matches!(command, level_script::Command::Prompt),
                    );
                    match request {
                        Ok(request) => {
                            self.tutorial_arrows.clear();
                            self.admit_script_message(request);
                        }
                        Err(error) => self.fail(error),
                    }
                }
                level_script::Command::TutorialArrow => {
                    if let [Value::Number(x), Value::Number(y)] = arguments.as_slice() {
                        self.tutorial_arrows.push([*x as i32, *y as i32]);
                    } else {
                        self.fail("Tutorial arrow coordinates changed".into());
                    }
                }
                level_script::Command::TutorialDismissPrompt => {
                    self.tutorial_arrows.clear();
                }
                level_script::Command::TutorialPositionPrompt => {
                    if let [x, y] = arguments.as_slice() {
                        let part = |value: &Value| match value {
                            Value::Number(number) => Some(*number as f32),
                            _ => None,
                        };
                        self.tutorial_interaction
                            .position_prompt_parts(part(x), part(y));
                    } else {
                        self.fail("Tutorial prompt position arguments changed".into());
                    }
                }
                level_script::Command::TutorialEnableBlockPicking => {
                    match tutorial_pick_target(arguments) {
                        Ok(target) => {
                            self.tutorial_interaction.enable_block_picking(target);
                            self.tutorial_controls.picking_disabled = false;
                        }
                        Err(error) => self.fail(error),
                    }
                }
                level_script::Command::TutorialEnableBuildingPicking => {
                    match tutorial_pick_target(arguments) {
                        Ok(target) => {
                            self.tutorial_interaction
                                .enable_building_picking(target.map(|v| v as usize));
                            self.tutorial_controls.picking_disabled = false;
                        }
                        Err(error) => self.fail(error),
                    }
                }
                level_script::Command::ResultCameraMode
                    if session.result_presentation().is_none() =>
                {
                    if let [Value::Number(mode)] = arguments.as_slice() {
                        let mode = openmt2001::lua4::openmt_lua4_ftol(*mode) as u32;
                        if matches!(mode, 3 | 6) {
                            if self.camera_bridge.is_some() {
                                let result = self.request_camera(camera_bridge::Operation::Apply {
                                    operation: camera_bridge::NativeOperation::SetKind(mode),
                                    admission: self.camera_admission(session),
                                });
                                if let Err(error) = result {
                                    self.camera_error(error);
                                }
                            } else {
                                self.tutorial_camera_events
                                    .push(TutorialCameraAction::Mode { mode, target: 0 });
                            }
                        }
                    }
                }
                level_script::Command::TutorialCameraMode => {
                    if let [Value::Number(mode), Value::Number(target)] = arguments.as_slice() {
                        self.tutorial_camera_action(
                            session,
                            TutorialCameraAction::Mode {
                                mode: *mode as u32,
                                target: *target as u32,
                            },
                        );
                    } else {
                        self.fail("Tutorial Camera.SetMode arguments changed".into());
                    }
                }
                level_script::Command::TutorialCityView => {
                    self.tutorial_camera_action(session, TutorialCameraAction::CityView)
                }
                level_script::Command::TutorialPlanView => {
                    self.tutorial_camera_action(session, TutorialCameraAction::PlanView)
                }
                level_script::Command::TutorialBuildType => {
                    if let [Value::Number(value)] = arguments.as_slice() {
                        self.tutorial_build_type = *value as i32;
                    } else {
                        self.fail("Tutorial builder type requires its native integer".into());
                    }
                }
                level_script::Command::TutorialBuildUse => {
                    if let [Value::Number(value)] = arguments.as_slice() {
                        self.tutorial_build_use = *value as i32;
                    } else {
                        self.fail("Tutorial builder use requires its native integer".into());
                    }
                }
                level_script::Command::CreateEventList => {
                    //43be20 returns immediately for an already visible instance.
                    if !self.event_list_visible {
                        self.event_list_visible = true;
                        self.event_list_opening = true;
                    }
                }
                level_script::Command::ResultEnd => {
                    if session.connected.is_none() && session.result_presentation().is_none() {
                        // Final history must precede inactive/hide. The ordered
                        // transaction consumes this request at this callback boundary.
                        self.observe_direct_end(arguments);
                    } else {
                        // Connected End clears activity only after its network
                        // termination, preserving the shared connected path.
                        if session.connected.is_none() {
                            self.game_active = false;
                            self.running = false;
                        }
                        let hidden = self
                            .time_runtime
                            .lock()
                            .map_err(|_| "Time runtime poisoned".to_owned())
                            .and_then(|mut runtime| runtime.hide(0));
                        if let Err(error) = hidden {
                            self.fail(error);
                        }
                    }
                    if (session.connected.is_some() || session.result_presentation().is_some())
                        && session.tutorial_state == 1
                    {
                        self.tutorial_end_requested = Some(matches!(arguments.first(),
                            Some(Value::Number(value)) if *value != 0.));
                    }
                }
                _ => (),
            }
            // Send each admission mutation in command order, before a following
            // camera setter. Status continues to carry presentation information;
            // bridged actions are never also appended to its camera event list.
            if self.camera_bridge.is_some()
                && matches!(
                    command,
                    level_script::Command::TutorialDisableAllControls
                        | level_script::Command::TutorialEnableAllControls
                        | level_script::Command::TutorialDisableCameraControl
                        | level_script::Command::TutorialEnableCameraControl
                        | level_script::Command::TutorialEnableControl
                        | level_script::Command::TutorialEnableControlAndChildren
                        | level_script::Command::TutorialDisableControl
                )
            {
                let result = self.request_camera(camera_bridge::Operation::Admission(
                    self.camera_admission(session),
                ));
                if let Err(error) = result {
                    self.camera_error(error);
                }
            }
            if self.stop_retired_camera()
                || (self.camera_bridge.is_some() && self.failure.is_some())
            {
                return;
            }
        }
        self.collect_script_closes(session, session.hooks.commands.len());
        self.commands_seen = session.hooks.commands.len();
    }
    fn pump_connected_commands(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        // The host holds a lost player's seat so Reconnect has time to work.
        if let Some(link) = session
            .connected
            .as_mut()
            .filter(|link| link.commands.is_host())
        {
            link.commands.hold_seats_for_reconnect();
        }
        session.pump_connected_commands(assets.image, &mut self.policy, |event, _| {
            received_message_callback(event, &mut self.pending_presentation, &mut self.ai_warnings)
        })
    }

    /// The 0x450410 network maintenance pass; true once a barrier has closed.
    pub fn pump_connected_synchronization(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<bool, String> {
        session.pump_connected_synchronization(assets.image, &mut self.policy, |event, _| {
            received_message_callback(event, &mut self.pending_presentation, &mut self.ai_warnings)
        })
    }

    pub fn service_pending_snapshots(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) {
        loop {
            let next = session
                .connected
                .as_ref()
                .filter(|link| link.commands.is_host())
                .and_then(|link| link.commands.next_snapshot_request());
            let Some(target) = next else {
                break;
            };
            if self.result_completed || self.result_request.is_some() {
                if let Some(link) = &mut session.connected {
                    let _ = link.commands.reject_snapshot(&link.worker, target);
                }
                continue;
            }
            let lobby = session
                .connected
                .as_ref()
                .and_then(|link| link.worker.lobby_snapshot());
            let Some(lobby) = lobby else {
                if let Some(link) = &mut session.connected {
                    let _ = link.commands.reject_snapshot(&link.worker, target);
                }
                continue;
            };
            let tick = session.world.clock.timing[0];
            let cameras = openmt2001::save_menu::cameras(
                session.saved_cameras,
                openmt2001::flyby::CameraSample {
                    eye: [0.0, 40.0, 40.0],
                    target: [0.0, 0.0, 0.0],
                    up: [0.0, 1.0, 0.0],
                    vertical_fov: 45.0,
                },
            );
            let bytes = cameras
                .and_then(|cameras| session.save_v2_with_auction(assets.image, cameras, 1, None));
            match bytes {
                Ok(bytes) => {
                    if let Some(link) = &mut session.connected
                        && let Err(error) =
                            link.commands
                                .deliver_snapshot(&link.worker, target, tick, lobby, bytes)
                    {
                        eprintln!("[multiplayer] snapshot delivery failed: {error}");
                        let _ = link.commands.reject_snapshot(&link.worker, target);
                    }
                }
                Err(error) => {
                    eprintln!("[multiplayer] snapshot capture failed: {error}");
                    if let Some(link) = &mut session.connected {
                        let _ = link.commands.reject_snapshot(&link.worker, target);
                    }
                }
            }
        }
    }

    pub fn tick(&mut self, session: &mut Session<'_>, assets: &CommandAssets<'_, '_>) {
        turbo_speed::enforce_multiplayer_cap(
            &mut self.policy.scheduler.iterations,
            self.policy.scheduler.network_enabled,
        );
        if let Err(error) = self.pump_connected_commands(session, assets) {
            self.fail(error);
            return;
        }
        self.service_pending_snapshots(session, assets);
        if self.end_lost_connected_city(session)
            || session
                .connected
                .as_ref()
                .is_some_and(|c| c.commands.publication_blocked())
        {
            return;
        }
        if self.stop_retired_camera() {
            return;
        }
        self.collect_script_prompts(session);
        if self.settle_direct_end(session, assets) || self.stop_retired_camera() {
            return;
        }
        if session
            .connected
            .as_ref()
            .is_some_and(|c| c.commands.late_notice.is_waiting())
        {
            self.collect_synchronization_dialog(session);
            return;
        }
        let late_ready = session
            .connected
            .as_ref()
            .is_some_and(|c| c.commands.late_ready());
        if self.failure.is_some()
            || ((!self.running || session.world.pause.has_reason()) && !late_ready)
        {
            return;
        }
        if let Err(error) = self.request_camera(camera_bridge::Operation::CurrentPose) {
            self.camera_error(error);
            return;
        }
        if self.stop_retired_camera() {
            return;
        }
        // Original93bbb9 is the network gate, not a new save preference.
        self.policy.calendar.autosave_disabled = self.policy.scheduler.network_enabled;
        let autosave_root = &self.autosave_profile_root;
        let autosave_status = &mut self.autosave_status;
        let ai_warnings = &mut self.ai_warnings;
        let camera_bridge = &mut self.camera_bridge;
        let ui_camera_source = &self.ui_camera_source;
        let fixed_save_cameras = self.fixed_save_cameras;
        let ui_camera_epoch = session.world.topology.epoch();
        let mut auction_camera = AuctionCamera::new(
            ui_camera_source
                .as_ref()
                .map(|source| (source, ui_camera_epoch)),
            session.saved_cameras,
        );
        let interface_ticks = self.interface_ticks;
        let mut autosave_retired = false;
        let demolished_buildings = &mut self.demolished_buildings;
        let traded_buildings = &mut self.traded_buildings;
        let omitted = &mut self.pending_presentation;
        let transport_audio = self.transport_audio.clone();
        let auction_audio = self.auction_audio.clone();
        let camera = self.policy.camera;
        let block_previous_tick = session.world.clock.timing[0];
        let block_random_state = match self.cached_block_random {
            Some((seed, state)) if seed == session.policy.seed => state,
            _ => {
                let state = openmt2001::startup_rng::Snapshot::from_seed(session.policy.seed)
                    .state(0x8af3ec);
                self.cached_block_random = Some((session.policy.seed, state));
                state
            }
        };
        let mut construction_sounds = transport_requests::ConstructionSources::default();
        let era_audio = self.era_audio.clone();
        let gameplay_sound = self.gameplay_sound.clone();
        let day_night_flags = &mut self.day_night_flags;
        let player_panels = &mut self.player_panels;
        let market_share = &mut self.market_share;
        let objective_kind = session.world.objective.kind;
        let prompts = &mut self.pending_prompts;
        let prompt_promotions_seen = self.prompt_promotions_seen;
        let announcement_dispatch = &mut self.announcement_dispatch;
        let auction_seconds = &mut self.auction_seconds;
        let auction_renderer = &self.auction_renderer;
        let auction_actor_events = std::cell::RefCell::new(self.auction_actor_events.take());
        let bid_gate = std::cell::Cell::new(self.policy.ai_event_gate);
        let auction = &mut self.auction;
        let options_resume = &mut self.options_resume;
        let network_options = self.policy.scheduler.network_enabled;
        let time_runtime = &self.time_runtime;
        let outcome_callback_seen = &mut self.outcome_callback_seen;
        let outcome_context = &mut self.outcome_context;
        let notices = &mut self.notices;
        let tutorial_state = session.tutorial_state;
        let current_slot = session
            .roster
            .manager
            .players
            .iter()
            .find(|p| p.reference == session.roster.status.current_player)
            .map(|p| p.bytes[0x1bc]);
        let roster_players = &session.roster.manager.players;
        self.market_share_players
            .resize_with(roster_players.len(), || Vec::with_capacity(0x1b8));
        for (dst, player) in self.market_share_players.iter_mut().zip(roster_players) {
            let len = player.bytes.len().min(0x1b8);
            // Market-share, auction-prepare and event-card callbacks only read
            // immutable identity bytes [0x150..0x1b8]; avoid copying changing
            // accounting bytes [0..0x150] every tick.
            let check_from = 0x150.min(len);
            if dst.len() != len || dst[check_from..len] != player.bytes[check_from..len] {
                dst.clear();
                dst.extend_from_slice(&player.bytes[..len]);
            }
        }
        let player_prefixes = &self.market_share_players;
        let cash_arrow = std::cell::RefCell::new(self.cash_arrow);
        let result = session.advance_session_with_animations(assets, &mut self.policy,
            || {
                cash_arrow.borrow_mut().advance();
                if let Some(sender) = auction_actor_events.borrow().as_ref() {
                    sender.send(auction_requests::ActorEvent::Advance)
                        .map_err(|_| "Auction actor renderer disconnected".to_owned())?;
                }
                Ok(())
            }, |event, clock| {
            use openmt2001::session::tick::Event;
            if let Event::Tick(tick_event) = &event {
                construction_sounds.observe_tick(*tick_event);
            }
            if let Some(building) = business_trade_panel_building(&event) {
                traded_buildings.push(building);
            }
            match event {
                Event::Autosave(request)=>{
                    use openmt2001::save_menu::{AutosaveFailure as Failure,AutosaveStatus as Status};
                    use autosave_flow::{CaptureError,Captured,Halt};
                    let attempt=autosave_flow::attempt(autosave_root.as_deref(),||{
                        let (records,interface_mode,snapshot)=if let Some(worker)=camera_bridge.as_mut() {
                            // Native route retains its actual protocol and
                            // fatal owner-error/retirement behavior unchanged.
                            let observation=match worker.request(camera_bridge::Operation::RawCapture) {
                                Ok(observation)=>observation,
                                Err(camera_bridge::RequestError::Retired)=>return Err(CaptureError::Halt(Halt::Retired)),
                                // One refused capture is this save's failure.
                                Err(camera_bridge::RequestError::Rejected(error))=>
                                    return Err(CaptureError::Failed(Failure::UnsupportedState(error))),
                                Err(camera_bridge::RequestError::Failed(error))=>return Err(CaptureError::Halt(Halt::Fatal(error))),
                            };
                            let raw=observation.raw_capture.ok_or_else(||CaptureError::Failed(Failure::UnsupportedState("Raw camera capture absent".into())))?;
                            (raw.cameras.into_records(),raw.interface_mode.map_err(|e|CaptureError::Failed(Failure::UnsupportedState(e)))?,None)
                        } else if let (None,Some((records,mode)))=(ui_camera_source,fixed_save_cameras) {
                            (openmt2001::camera::bank::Capture::from_records(records).into_records(),mode,None)
                        } else {
                            let source=ui_camera_source.as_ref().ok_or(CaptureError::Failed(Failure::UnsupportedCamera))?;
                            let snapshot=source.read(ui_camera_epoch).map_err(|e|CaptureError::Failed(Failure::UnsupportedState(e)))?;
                            let (records,mode)=(snapshot.capture().into_records(),snapshot.interface_mode());
                            (records,mode,Some((source,snapshot)))
                        };
                        Ok(Captured{records,interface_mode,snapshot})
                    },|records,mode|{
                        let host=Some(openmt2001::session_save::AuctionHostState {
                            controls:auction.as_ref().map(|a|a.controls.clone()).unwrap_or_default(),
                            visible:auction.as_ref().is_some_and(|a|a.visible),
                            interface_ticks,announcement_seconds:*auction_seconds,
                            announcement_dispatch: {
                                let mut dispatch = *announcement_dispatch;
                                if prompts.len() > prompt_promotions_seen { dispatch.show_message(); }
                                dispatch
                            },
                        });
                        request.encode_once(records,clock.timing[5],host,mode)
                    });
                    // A real protocol/owner failure remains fatal, independently
                    // of ordinary save/storage/unsupported-state failures.
                    let status=match attempt {
                        Ok(status)=>status,
                        Err(Halt::Retired)=>{
                            autosave_retired=true;
                            return Err("Camera generation retired during Autosave".into());
                        },
                        Err(Halt::Fatal(error))=>return Err(error),
                    };
                    match &status {
                        Status::Saved(path)=>eprintln!("Autosave saved: {}",path.display()),
                        Status::Failed{error,..}=>eprintln!("Autosave failed: {error:?}"),
                    }
                    *autosave_status=Some(status);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::Elimination(call)) => {
                    use openmt2001::player_elimination::Call;
                    match call {
                        Call::PlayerUi { object } => {
                            *player_panels
                                .get_mut(object)
                                .ok_or("elimination panel outside normal interface")? = false;
                        }
                        // Core ownership, accounting and timestamps precede these
                        // original appearance refreshes. Scene snapshots read them.
                        Call::BuildingOwner { .. } | Call::BuildingRefresh { .. } => {
                            omitted.insert(0x4450a0);
                        }
                        // Session already disabled the optional command timer.
                        Call::FinishLocal => {}
                        other => return Err(format!("Live elimination requires {other:?}")),
                    }
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::LeaseNotification(call)) => {
                    human_dialog_ui(
                        prompts,
                        call.address,
                        [call.arguments[0], call.arguments[1], call.arguments[2], 0],
                        usize::from(call.argument_count),
                        None,
                    )?;
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::OutcomeNotice { .. }) => Ok(0),
                Event::Command(openmt2001::live_commands::Event::Outcome(call)) => {
                    outcome_ui(call, prompts, outcome_callback_seen, outcome_context)?;
                    Ok(0)
                }
                Event::HumanDialog { call, name } => {
                    use openmt2001::human_messages::Call;
                    match call {
                        Call::Ui {
                            address,
                            arguments,
                            count,
                        } => human_dialog_ui(prompts, address, arguments, count, name)?,
                        Call::Handler { callback, context } => {
                            let dialog = prompts
                                .iter_mut()
                                .rev()
                                .find_map(|r| r.dialog.as_mut())
                                .ok_or("Human modal handler has no allocated prompt")?;
                            dialog.callback = callback;
                            dialog.handler_written = true;
                            if let Some(context) = context {
                                dialog.context = context;
                                dialog.context_written = true;
                            }
                        }
                        Call::Diagnostic => eprintln!("Original human inbox diagnostic"),
                    }
                    Ok(0)
                }
                Event::Player(openmt2001::player_tick::Event::Ui {
                    address,
                    arguments,
                    count,
                    ..
                }) => {
                    human_dialog_ui(
                        prompts,
                        address,
                        [arguments[0], arguments[1], arguments[2], 0],
                        count,
                        None,
                    )?;
                    Ok(0)
                }
                Event::MarketShare(openmt2001::player_share::Call::Objective { message, detail }) => {
                    // Native 48a150 creates the standard interface modal,
                    // selects portrait 302, writes title/body language IDs,
                    // and exposes one button 1435. It installs no callback.
                    human_dialog_ui(prompts, 0x43be20, [0; 4], 0, None)?;
                    for (address, arguments, count) in [
                        (0x429af0, [302, 0, 0, 0], 1),
                        (0x429820, [0, message, 0, 0], 3),
                        (0x429820, [1, detail, 0, 0], 3),
                        (0x429a60, [1, 0, 0, 0], 1),
                        (0x4298b0, [0, 0x59b, 0, 0], 2),
                    ] {
                        human_dialog_ui(prompts, address, arguments, count, None)?;
                    }
                    Ok(0)
                }
                Event::MarketShare(call @ (openmt2001::player_share::Call::Refresh
                    | openmt2001::player_share::Call::Kind1ProfileSelect { .. }
                    | openmt2001::player_share::Call::ProfileSelect { .. }
                    | openmt2001::player_share::Call::PlayerShare { .. })) => {
                    market_share.apply(call, objective_kind, player_prefixes)?;
                    Ok(0)
                }
                Event::Calendar(openmt2001::level_runtime::CalendarEvent::Clock(
                    openmt2001::clock::Event::Hour19,
                )) => {
                    //4805c0: three byte stores, no calls or simulation writes.
                    *day_night_flags = [1, 1, 1];
                    omitted.insert(0x4805c0);
                    Ok(0)
                }
                Event::Calendar(openmt2001::level_runtime::CalendarEvent::Clock(
                    openmt2001::clock::Event::Hour7,
                )) => {
                    //4805e0:822b0e remains1 while the other two bytes clear.
                    //Night material/light rendering remains a disclosed feature.
                    *day_night_flags = [0, 1, 0];
                    omitted.insert(0x4805e0);
                    Ok(0)
                }
                Event::Calendar(openmt2001::level_runtime::CalendarEvent::Hourly(
                    openmt2001::hourly::Event::StopSound(handle),
                )) => era_requests::request(
                    &era_audio, era_requests::Operation::BeforeSixRelease(handle)),
                Event::Command(openmt2001::live_commands::Event::AuctionScenePrepare) => {
                    let characters = player_prefixes
                        .iter()
                        .map(|p| {
                            p.get(0x150..0x154)
                                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                                .ok_or_else(|| {
                                    "Auction player character record is truncated".to_owned()
                                })
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let (actor_sender, actor_receiver) = std::sync::mpsc::channel();
                    let previous = auction_requests::request(
                        auction_renderer,
                        auction_requests::Operation::Prepare { characters,
                            actor_events: actor_receiver },
                    )?;
                    dismiss_network_auction_options(network_options, options_resume);
                    *auction_actor_events.borrow_mut() = Some(actor_sender);
                    bid_gate.set(false);
                    *auction = Some(Auction::default());
                    Ok(previous)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::CameraWord(index),
                )) => auction_camera.word(index, camera_bridge),
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::Camera,
                )) => auction_requests::request(
                    auction_renderer,
                    auction_requests::Operation::Activate,
                ),
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::Ambient,
                )) => gameplay_requests::request(
                    &gameplay_sound, gameplay_requests::Operation::AuctionAmbientCreate),
                Event::Command(openmt2001::live_commands::Event::AuctionTimeShow { cash }) => {
                    time_runtime.lock().map_err(|_| "Time runtime poisoned")?.show(cash, 1)?;
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::Action(call),
                ))
                | Event::Command(openmt2001::live_commands::Event::AuctionAction(call))
                | Event::Ai(openmt2001::ai_runtime::Call::AuctionAction(call)) => {
                    auction_action(call, auction, omitted, tutorial_state,
                        &auction_actor_events.borrow(), &bid_gate)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::RefreshPanel,
                )) => {
                    // Refresh from the completed session below: this callback
                    // runs while the simulation owns the controller borrow.
                    auction.as_mut().ok_or("Auction labels have no prepared scene")?.participants.clear();
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionActivation(
                    openmt2001::ai_messages::offers::auction::activation::Call::NormalSpeed,
                )) => Ok(0), // Session already changed scheduler.iterations to1.
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::CloseAnnouncement,
                )) => {
                    *auction_seconds = None;
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::CategoryView(_),
                )) => {
                    //405260 refreshes the property panel; it does not move the
                    //camera. Closure already cleared category+6c before this.
                    omitted.insert(0x405260);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::CategoryStatus(_),
                )) => {
                    // Host::status publishes the cleared reservation to the
                    // selected-property caption and controls on the UI thread.
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::AudioReset4af140,
                )) => {
                    omitted.insert(0x4af140);
                    transport_requests::submit(
                        &transport_audio,
                        transport_requests::Operation::Reset,
                    )?;
                    gameplay_requests::enqueue(
                        &gameplay_sound,
                        gameplay_requests::Operation::Reset,
                    )?;
                    auction_audio::enqueue(&auction_audio, auction_audio::Operation::Reset)?;
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::ReleaseAmbient(handle),
                ))
                | Event::Command(openmt2001::live_commands::Event::AuctionAdmission(
                    openmt2001::ai_messages::offers::auction::admission::Call::ReleaseAmbient(handle),
                )) => gameplay_requests::request(
                    &gameplay_sound, gameplay_requests::Operation::AuctionAmbientRelease(handle)),
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::Tutorial(_),
                )) if tutorial_state != 1 => Ok(0),
                Event::Command(openmt2001::live_commands::Event::PropertyOwnership(
                    openmt2001::category_ownership::Seam::BuildingAppearance { .. },
                )) => {
                    omitted.insert(0x485520);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::PropertyTransferNotice {
                    category,
                    owner,
                    ..
                }) => {
                    let mut packet = [u32::MAX; 10];
                    packet[1] = u32::from(owner);
                    packet[2] = 0;
                    packet[7] = i32::from(category) as u32;
                    notices.push(
                        packet,
                        current_slot.ok_or("Notification local player unresolved")?,
                    );
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::ConstructionNotice {
                    building,
                    owner,
                    structure_kind,
                    business,
                    business_kind,
                    category,
                }) => {
                    notices.push(
                        [
                            u32::MAX,
                            owner,
                            1,
                            building,
                            structure_kind,
                            business,
                            business_kind,
                            category,
                            u32::MAX,
                            u32::MAX,
                        ],
                        current_slot.ok_or("Notification local player unresolved")?,
                    );
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::PropertyView(_))
                | Event::Command(openmt2001::live_commands::Event::PlayerMessageRoute {
                    route: openmt2001::player_messages::Route::PropertyRefresh { .. }, ..
                })
                | Event::Ai(openmt2001::ai_runtime::Call::MessageRoute {
                    route: openmt2001::player_messages::Route::PropertyRefresh { .. },
                    ..
                }) => {
                    // Core performs the original405260 category lock mutation
                    // before this property-panel refresh boundary.
                    omitted.insert(0x405260);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::PlayerMessageRoute {
                    route: openmt2001::player_messages::Route::Broadcast, packet,
                })
                | Event::Ai(openmt2001::ai_runtime::Call::MessageRoute {
                    route: openmt2001::player_messages::Route::Broadcast, packet,
                }) if property_refresh_broadcast(&packet) => {
                    // 451720 first calls 405260 for kind 0x26, then sends
                    // the same packet to 48c1a0. Its 48c1c0 kind-0x26
                    // branch only clears the one-shot dispatcher flag.
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::DemolitionNotice {
                    owner, building, structure_kind, category,
                }) => {
                    notices.push([
                        u32::MAX, owner as i32 as u32, 3, u32::from(building),
                        structure_kind, u32::MAX, u32::MAX, category as i32 as u32,
                        u32::MAX, u32::MAX,
                    ], current_slot.ok_or("Demolition notification local player unresolved")?);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionClosure(
                    openmt2001::ai_messages::offers::auction::closure::Call::RestorePresentation,
                )) => {
                    let result = auction_requests::request(
                        auction_renderer,
                        auction_requests::Operation::Restore,
                    )?;
                    dismiss_network_auction_options(network_options, options_resume);
                    time_runtime.lock().map_err(|_| "Time runtime poisoned")?.hide(1)?;
                    *auction = None;
                    *auction_actor_events.borrow_mut() = None;
                    bid_gate.set(false);
                    Ok(result)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionAdmission(
                    openmt2001::ai_messages::offers::auction::admission::Call::ShowAnnouncement,
                )) => {
                    //43be20 visibility is already retained by the command adapter.
                    //41d700 opens compact with empty seconds until its first update.
                    *auction_seconds = None;
                    announcement_dispatch.show_announcement();
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::AuctionAdmission(
                    openmt2001::ai_messages::offers::auction::admission::Call::CategoryStatus(_),
                )) => {
                    // 41ed10 -> 405540/4053a0/407cd0: Host::status publishes
                    // category+6c for the selected caption and editing controls.
                    Ok(0)
                }
                // These slices belong to Hooks.commands. The authoritative
                // command cursor below publishes each scripted prompt once.
                Event::Script { .. } | Event::ScriptCommands(_) => Ok(0),
                Event::Command(openmt2001::live_commands::Event::EventCardNotice(notice)) => {
                    if notice.enabled {
                        prompts.push(prompt_queue::card_request(
                            assets.image,
                            player_prefixes
                                .get(notice.player)
                                .ok_or("card notice player outside roster")?,
                            notice,
                        )?);
                    }
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::EventCardDiagnostic {
                    kind,
                    used,
                }) => {
                    // Original diagnostic output only; the card decision already ran.
                    eprintln!("Event card decision: kind {kind}, used {used}");
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::EventCardTargeted(
                    openmt2001::event_cards::targeted::Call::Sound { actor_is_current },
                )) => gameplay_requests::request(
                    &gameplay_sound,
                    gameplay_requests::Operation::Targeted { actor_is_current }),
                Event::Tick(scheduler::Event::Helper(0x450080)) => {
                    // Source refresh boundary consumed by ConstructionSources.
                    Ok(0)
                }
                // Reviewed original render-only state: animated texture tiles
                // and two particle systems.
                // They are visible outstanding features, not
                // substitutes for simulation callbacks.
                Event::Tick(scheduler::Event::Helper(
                    address @ (0x4eb5b0 | 0x4b5db0),
                )) => {
                    omitted.insert(address);
                    Ok(0)
                }
                Event::Tick(scheduler::Event::BeforeSixSound) => {
                    era_requests::request(
                        &era_audio, era_requests::Operation::BeforeSixCreate)
                }
                Event::TransportSound(call) => {
                    if !matches!(call.id, 0 | 7 | 8 | 11) {
                        omitted.insert(0x44f790);
                    }
                    transport_requests::submit(
                        &transport_audio,
                        transport_requests::Operation::Route(call),
                    )?;
                    Ok(0)
                }
                Event::EraMusic { era, repeat } => era_requests::request(
                    &era_audio, era_requests::Operation::Select { era, repeat }),
                Event::TransportEnvironment { call, position } => {
                    let distance = camera.into_iter().zip(position)
                        .map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
                    transport_requests::submit(&transport_audio,
                        transport_requests::Operation::Environment { call, distance, position })?;
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::Construction(
                    openmt2001::construction::Event::Appearance(_),
                ))
                | Event::Command(openmt2001::live_commands::Event::BusinessSale(
                    openmt2001::business_sale::Call::BuildingAppearance(_),
                ))
                | Event::Command(openmt2001::live_commands::Event::BusinessTakeover(
                    openmt2001::business_takeover::Call::BuildingAppearance(_),
                ))
                | Event::Command(openmt2001::live_commands::Event::EventCardTargeted(
                    openmt2001::event_cards::targeted::Call::BuildingAppearance { .. },
                )) => {
                    omitted.insert(0x485520);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::BusinessSale(
                    openmt2001::business_sale::Call::BuildingPanel(_),
                ))
                | Event::Command(openmt2001::live_commands::Event::BusinessTakeover(
                    openmt2001::business_takeover::Call::BuildingPanel(_),
                )) => {
                    // 407660's building+3e clear is already applied by the
                    // transaction; the status delivers its selected-panel reset.
                    Ok(0)
                }
                Event::AccountPosted(posting)
                | Event::Command(openmt2001::live_commands::Event::AccountPosted(posting)) =>
                    account_ui_post(posting, current_slot, |amount| {
                        ledger_ui_post(&mut cash_arrow.borrow_mut(), &gameplay_sound, true, amount, 0.)
                    }),
                Event::Command(openmt2001::live_commands::Event::Construction(
                    openmt2001::construction::Event::RefreshInterface,
                ))
                | Event::Command(openmt2001::live_commands::Event::EventCardTargeted(
                    openmt2001::event_cards::targeted::Call::RefreshInterface,
                ))
                | Event::Command(openmt2001::live_commands::Event::RefreshInterface)
                | Event::Command(openmt2001::live_commands::Event::Demolition(
                    openmt2001::demolition::Call::RefreshInterface,
                )) => Ok(0),
                Event::Command(openmt2001::live_commands::Event::Demolition(
                    openmt2001::demolition::Call::RefreshBuilding { building },
                )) => {
                    // 0x451458 refreshes the selected panel after detaching the
                    // business, then 0x4075e0 clears its pending byte. Deliver the
                    // same update for human, city and AI command producers.
                    demolished_buildings.push(building);
                    Ok(0)
                }
                Event::Command(openmt2001::live_commands::Event::Business(
                    openmt2001::business_binding::Call::RefreshBuilding { .. },
                ))
                | Event::Command(openmt2001::live_commands::Event::Detach(
                    openmt2001::business_detach::Call::RefreshBuilding { .. },
                )) => {
                    omitted.insert(0x4450a0);
                    Ok(0)
                }
                Event::Pending(
                    openmt2001::live_commands::PendingCall::World(
                        openmt2001::pending_world::Event::Progress { group, .. },
                    ),
                    Some(record),
                ) => {
                    let position = std::array::from_fn(|axis| {
                        let at = 0x58 + axis * 4;
                        f32::from_le_bytes(record[at..at + 4].try_into().unwrap())
                    });
                    construction_sounds.insert(group, position, camera)?;
                    Ok(0)
                }
                Event::Ai(call) => ai_callback(call, ai_warnings),
                // Every other callback must be bound deliberately. In particular,
                // controller/transaction outcomes may not be faked with success.
                other => Err(format!("Live session requires {other:?}")),
            }
        });
        // Logic-scheduled tutorial callbacks can append Camera/Interface
        // commands before the next Status query. Consume them before moving
        // the shared command cursor past this tick's script effects.
        // These local cells include effects completed before a later raw-save
        // retirement. Commit them on both the ordinary and retired paths.
        self.cash_arrow = cash_arrow.into_inner();
        self.auction_actor_events = auction_actor_events.into_inner();
        self.policy.ai_event_gate = bid_gate.get();
        if autosave_retired {
            self.stop_retired_camera();
            return;
        }
        self.collect_script_prompts(session);
        if self.settle_direct_end(session, assets) {
            return;
        }
        let result = result.and_then(|()| {
            if let Some(auction) = &mut self.auction {
                auction.refresh_participants(session)?;
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                if let Err(error) = transport_requests::submit(
                    &transport_audio,
                    transport_requests::Operation::City(Box::new(transport_requests::CityInputs {
                        reciprocal_sum: session.road_traffic.proximity.reciprocal_sum,
                        nearest: session.road_traffic.proximity.nearest,
                        categories: session.world.city.categories,
                        source_camera: camera,
                        construction: construction_sounds.into_groups(),
                        hour: session.world.clock.hour(),
                        tick: session.world.clock.timing[0],
                        previous_tick: block_previous_tick,
                        initial_random_state: block_random_state,
                    })),
                ) {
                    self.fail(error);
                }
            }
            Err(error) => self.fail(error),
        }
    }
    pub fn human_dialog_reply(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        reply: openmt2001::human_dialog::Reply,
    ) -> Result<(), String> {
        if let Some(connection) = &mut session.connected
            && connection.commands.late_notice.dismiss(reply)
        {
            self.finish_prompt_callback(session);
            // Return into the suspended command consumer without advancing
            // Total or waiting for an enabled logic timer.
            let iterations = self.policy.scheduler.iterations;
            self.policy.scheduler.iterations = 0;
            self.tick(session, assets);
            self.policy.scheduler.iterations = iterations;
            return self.failure.clone().map_or(Ok(()), Err);
        }
        if let Some(connection) = &mut session.connected
            && connection.synchronization.samples.dialogs.dismiss(reply)
        {
            self.collect_synchronization_dialog(session);
            self.finish_prompt_callback(session);
            return Ok(());
        }
        if reply.callback == openmt2001::human_dialog::quit::CITY_CALLBACK {
            let (connected, timer, timers) = (
                &mut session.connected,
                session.network_command_timer,
                &mut session.hooks.timers,
            );
            let players = &session.roster.manager.players;
            let network = connected.is_some();
            return self.reply_options_quit(
                &mut session.catalog,
                session.campaign_profile.as_deref(),
                session.session_option_word,
                network,
                reply.button,
                |policy| {
                    openmt2001::session::tick::end_connected(
                        connected,
                        players,
                        timer,
                        timers,
                        &mut policy.scheduler,
                        &mut policy.hourly,
                    )
                },
            );
        }
        if reply.callback == 0x48b490 {
            // Button and timeout may race for the same modal. The first reply
            // already initialized the original result script and dismissed it.
            if self.result_context == Some(reply.context) {
                return Ok(());
            }
            if !self.outcome_callback_seen || self.outcome_context != Some(reply.context) {
                return Err("Outcome reply lacks matching original modal".into());
            }
            if self.result_request.is_some() || self.result_completed {
                return Err("Outcome sequence was already requested".into());
            }
            let mut sequence = None;
            let mut characters = None;
            let mut music_address = None;
            session.respond_outcome(reply.context, assets, |response| {
                use openmt2001::outcome_notice::Response;
                match response {
                    Response::Characters { winner, loser } => characters = Some((winner, loser)),
                    Response::Sequence(value) => sequence = Some(value),
                    Response::Unlock(_) => (), // Session applied the original unlock.
                    Response::Music { address } => music_address = Some(address),
                }
                Ok(())
            })?;
            self.result_request = Some(ResultRequest {
                sequence: sequence.ok_or("Outcome response omitted result sequence")?,
                characters: characters.ok_or("Outcome response omitted actor characters")?,
                music_address: music_address.ok_or("Outcome response omitted music")?,
            });
            self.running = false;
            // Original result entry 4b1881 clears retained city sound handles
            // through 4af140 before winner/loser music starts.
            let _ = transport_requests::submit(
                &self.transport_audio,
                transport_requests::Operation::Reset,
            );
            let _ = gameplay_requests::enqueue(
                &self.gameplay_sound,
                gameplay_requests::Operation::Reset,
            );
            let _ = auction_audio::enqueue(&self.auction_audio, auction_audio::Operation::Reset);
            self.result_context = Some(reply.context);
            self.outcome_callback_seen = false;
            self.outcome_context = None;
        } else if reply.callback != 0 {
            session.respond_human_dialog(
                reply.callback,
                reply.button,
                reply.context,
                [
                    self.policy.scheduler.network_enabled,
                    self.policy.scheduler.network_override,
                ],
                |event| match event {
                    openmt2001::live_commands::Event::PlayerMessageRoute {
                        route: openmt2001::player_messages::Route::PropertyRefresh { .. },
                        ..
                    } => {
                        self.pending_presentation.insert(0x405260);
                        Ok(())
                    }
                    openmt2001::live_commands::Event::PlayerMessageRoute {
                        route: openmt2001::player_messages::Route::Broadcast,
                        packet,
                    } if property_refresh_broadcast(&packet) => Ok(()),
                    other => Err(format!("Human dialog reply requires {other:?}")),
                },
            )?;
        }
        if !self.policy.scheduler.network_enabled {
            self.policy.scheduler.iterations = 1;
        }
        //429d50 closes only after the button callback; it dispatches nonzero
        //slot+0c through the script VM before unlinking the old prompt.
        let script = session
            .hooks
            .script_prompt()
            .is_some_and(|r| r.dismissal_id == reply.context);
        if reply.context != 0 {
            session.dispatch_session_event(
                "InterfacePromptDismiss",
                reply.context as i32,
                assets,
                false,
            )?;
        }
        if script && reply.context == 0 {
            session.hooks.close_script_prompt(false);
        }
        self.finish_prompt_callback(session);
        Ok(())
    }
    /// 0x4e2740: a client whose authority connection ended has already lost its
    /// transport; stop the city and present the main menu, skipping results.
    /// Successful migrations keep the city connected (0x451ba0). This path
    /// handles an explicit leave or unrecoverable loss. Returns true once stopped.
    ///
    /// The client first plays out the ticks it was granted, so commits the
    /// host sent before leaving still apply: a host that loses a game leaves
    /// at its own removal (0x48ca40 -> 0x4e1db0), the tick the client applies
    /// the same result. A result already on screen runs to its end.
    fn end_lost_connected_city(&mut self, session: &Session<'_>) -> bool {
        if !session.connected_host_lost() {
            return false;
        }
        if !self.result_completed
            && (!session.connected_host_lost_at_ceiling()
                || self.outcome_callback_seen
                || self.result_request.is_some()
                || self.result_context.is_some())
        {
            return false;
        }
        if !self.result_completed {
            if let Some(reason) = session
                .connected
                .as_ref()
                .and_then(|link| link.worker.session_lost())
            {
                eprintln!("[multiplayer] Shared session lost ({reason:?}); returning to the menu.");
            } else {
                eprintln!("[multiplayer] Host connection ended; returning to the menu.");
            }
            self.stats = None;
            self.result_request = None;
            self.result_completed = true;
            self.abandoned_menu = Some(ResultMenu::Main);
            self.game_active = false;
            self.running = false;
        }
        true
    }
    /// Original 49e940 releases the modal for either answer. Only Yes calls
    /// 4ba1d0 with completed=0, won=0; it skips results and final statistics.
    /// Its shared End path settles the network before disabling the command
    /// task, with session-wide termination only for the sole live human host.
    pub fn reply_options_quit(
        &mut self,
        catalog: &mut openmt2001::level_catalog::Catalog,
        profile: Option<&std::path::Path>,
        session_option_word: u32,
        network: bool,
        button: u32,
        end_network: impl FnOnce(&mut openmt2001::session::tick::Policy) -> Result<(), String>,
    ) -> Result<(), String> {
        if button != 0 || self.result_completed {
            return Ok(());
        }
        if self.options_resume.is_none() || !self.game_active {
            return Err("Abandonment requires the active city's Options menu".into());
        }
        let level = catalog
            .selected_level()
            .ok_or("Abandonment has no selected level")?;
        let menu = ResultMenu::after_abandonment(level, session_option_word, network);
        end_network(&mut self.policy)?;
        catalog.finish(false, 0)?;
        if let Some(path) = profile {
            openmt2001::campaign_store::save_progress(catalog, path)?;
        }
        self.stats = None;
        self.result_request = None;
        self.result_completed = true;
        self.abandoned_menu = Some(menu);
        self.game_active = false;
        self.running = false;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn result_sequence(&self) -> Option<openmt2001::outcome_notice::Sequence> {
        self.result_request.map(|request| request.sequence)
    }
    /// Consume the result hub's host effects before its event reply is visible.
    pub fn dispatch_result_event(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        name: &str,
    ) -> Result<(), String> {
        session.dispatch_result_event(name, assets)?;
        self.collect_result_end(session)
    }
    fn collect_result_end(&mut self, session: &mut Session<'_>) -> Result<(), String> {
        // Consume the UI prefix before network End; clear city-active only
        // after network finalization and the retained command-task disable.
        self.collect_script_prompts(session);
        if session
            .result_presentation()
            .is_some_and(|result| result.end_requested.is_some())
        {
            session.end_connected(&mut self.policy)?;
            self.game_active = false;
            self.running = false;
        }
        Ok(())
    }
    fn result_review(&self, catalog: &openmt2001::level_catalog::Catalog) -> Option<ResultReview> {
        self.result_completed.then(|| {
            if self.stats.is_some() {
                ResultReview::Statistics
            } else if let Some(menu) = self.abandoned_menu {
                ResultReview::Menu(menu)
            } else {
                ResultReview::Menu(ResultMenu::for_level(
                    catalog
                        .selected_level()
                        .expect("completed result selection"),
                ))
            }
        })
    }
    /// Called only after the original result sequence has finished presenting.
    pub fn complete_result_sequence(
        &mut self,
        session: &mut Session<'_>,
    ) -> Result<openmt2001::outcome_notice::Sequence, String> {
        if session
            .result_presentation()
            .is_some_and(|result| result.cut_scene_unhandled)
        {
            let network = session.connected.is_some();
            session.end_connected(&mut self.policy)?;
            return self.finish_unhandled_cut_scene(
                &mut session.catalog,
                session.campaign_profile.as_deref(),
                session.session_option_word,
                network,
            );
        }
        let end_requested = session
            .result_presentation()
            .and_then(|result| result.end_requested);
        self.collect_result_end(session)?;
        let stats = openmt2001::stats_panel::State::show(
            session.world.objective.kind,
            false,
            session.roster.manager.players.len(),
        )?;
        // Validate the retained graph before committing progression.
        openmt2001::stats_panel::Snapshot::from_session(session, &stats)?;
        self.commit_result_review(
            &mut session.catalog,
            session.campaign_profile.as_deref(),
            stats,
            end_requested,
        )
    }
    /// Retain the applied bit across I/O failure so persistence retries cannot
    /// increment attempts or unlock the next scenario twice. Closing the graph
    /// only changes presentation; it never passes through this commit again.
    fn commit_result_review(
        &mut self,
        catalog: &mut openmt2001::level_catalog::Catalog,
        profile: Option<&std::path::Path>,
        stats: openmt2001::stats_panel::State,
        end_requested: Option<u32>,
    ) -> Result<openmt2001::outcome_notice::Sequence, String> {
        if self.failure.is_some() {
            return Err("Stopped result sequence cannot complete campaign".into());
        }
        if self.result_completed {
            return Err("Result sequence already completed".into());
        }
        let sequence = self
            .result_request
            .ok_or("No result sequence is active")?
            .sequence;
        openmt2001::campaign_store::commit_result(
            catalog,
            profile,
            &mut self.result_applied,
            sequence,
            end_requested,
        )?;
        self.result_completed = true;
        self.result_request = None;
        self.game_active = false;
        self.running = false;
        self.stats = Some(stats);
        Ok(sequence)
    }
    /// ui_create_message/ui_create_prompt (0x4db4b0..0x4db5c2) choose the
    /// room's modal [0x565bac] while auction_camera_changed (0x822d30) is 2,
    /// else the city modal [0x57e780]: a script message that arrives during a
    /// room is shown over the room, not parked with the city's queue.
    fn admit_script_message(&mut self, request: prompt_queue::Request) {
        self.sync_prompt_owner();
        if self.room_prompts_active {
            self.policy.scheduler.modal_activated();
            self.submit_room_prompt(request);
        } else {
            self.admit_script_prompt(request);
        }
    }
    fn submit_room_prompt(&mut self, request: prompt_queue::Request) {
        let mut room = self.room_prompts.lock();
        room.submit(request);
        room.take_promotion();
    }
    fn admit_script_prompt(&mut self, request: prompt_queue::Request) {
        self.policy.scheduler.modal_activated();
        self.pending_prompts.push(request);
    }
    fn saved_announcement_dispatch(
        &self,
    ) -> openmt2001::ai_messages::offers::auction::announcement::Dispatch {
        let mut dispatch = self.announcement_dispatch;
        if self.pending_prompts.len() > self.prompt_promotions_seen
            || self.prompt_state.lock().promotion_pending()
        {
            dispatch.show_message();
        }
        dispatch
    }
    /// The modal queue the player can see and answer. Interface mode 1 (the
    /// auction room, change_ui_mode 0x4b5370) disables and resets the Primary
    /// group that owns the city's queue and enables the Tertiary group, whose
    /// own modal (`g_auction_modal`) has its own four-slot queue. So while a
    /// room is open the city's queue is neither drawn, answered nor aged, and
    /// keeps its entries for the return to the city.
    pub fn active_prompts(&self) -> &prompt_queue::SharedState {
        if self.room_prompts_active {
            &self.room_prompts
        } else {
            &self.prompt_state
        }
    }
    /// The city's own queue, parked while a room is open.
    pub fn city_prompts(&self) -> &prompt_queue::SharedState {
        &self.prompt_state
    }
    /// Admit everything queued so far, then hand the UI the queue it may show.
    pub fn publish_prompts(&mut self) -> prompt_queue::SharedState {
        self.collect_prompt_promotions();
        self.sync_prompt_owner();
        self.active_prompts().clone()
    }
    /// One interface-tick timeout step of the visible queue only: a hidden
    /// city queue does not age in a room (43c8e0 skips a disabled group).
    fn tick_active_prompt(&mut self) -> Option<prompt_queue::TimeoutEvent> {
        self.sync_prompt_owner();
        self.active_prompts().lock().timeout_event()
    }
    /// Switch the visible queue when a room opens or closes. Everything queued
    /// before the switch is admitted to the city queue first; the room's queue
    /// is dropped with the room (AuctionState::finish hides the group).
    fn sync_prompt_owner(&mut self) {
        let open = self.auction.is_some();
        if open == self.room_prompts_active {
            return;
        }
        self.collect_prompt_promotions();
        self.room_prompts_active = open;
        self.prompt_state.lock().cancel_press();
        if !open {
            // The room's own prompts end with it: the finishing step hides the
            // tertiary owner's panels (hide_active, auction_commands.cpp), and
            // 0x4b5370 never carries them into another mode.
            self.room_prompts.lock().clear();
        }
    }
    fn collect_prompt_promotions(&mut self) {
        let mut state = self.prompt_state.lock();
        let start = self.prompt_promotions_seen;
        let closes: Vec<_> = self.pending_prompt_closes[self.prompt_closes_seen..]
            .iter()
            .map(|at| at - start)
            .collect();
        state.apply_requests(self.pending_prompts[start..].to_vec(), &closes);
        if state.take_promotion() {
            self.announcement_dispatch.show_message();
        }
        self.prompt_promotions_seen = self.pending_prompts.len();
        self.prompt_closes_seen = self.pending_prompt_closes.len();
    }

    /// Finish the callback before freeing its slot, admitting callback-created
    /// messages while the old allocation is still active (429d50).
    pub fn finish_prompt_callback(&mut self, session: &Session<'_>) {
        self.collect_script_prompts(session);
        self.finish_active_prompt();
    }
    fn finish_active_prompt(&mut self) {
        self.collect_prompt_promotions();
        self.active_prompts().lock().finish_dismiss(vec![]);
        self.collect_prompt_promotions();
    }

    fn visit_prompt(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        let event = self.tick_active_prompt();
        match event {
            Some(prompt_queue::TimeoutEvent::Dismiss(id)) => {
                session.dispatch_session_event(
                    "InterfacePromptDismiss",
                    id as i32,
                    assets,
                    true,
                )?;
                self.finish_prompt_callback(session);
            }
            Some(prompt_queue::TimeoutEvent::Dialog(reply)) => {
                self.human_dialog_reply(session, assets, reply)?;
            }
            None => {}
        }
        self.collect_prompt_promotions();
        Ok(())
    }
    /// Deliver callbacks before reading each panel's live next link. The
    /// callback may admit messages or request promotions during this pass.
    fn walk_interface(
        &mut self,
        pause: &openmt2001::pause::State,
        mut visit: impl FnMut(
            &mut Self,
            openmt2001::ai_messages::offers::auction::announcement::Panel,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        use openmt2001::ai_messages::offers::auction::announcement::Panel;
        self.collect_prompt_promotions();
        if !self.interface_input_enabled(pause) {
            return Ok(());
        }
        for _ in 0..self.policy.scheduler.iterations {
            let mut next = Some(self.announcement_dispatch.first());
            while let Some(panel) = next {
                self.announcement_dispatch.enter(panel);
                if panel != Panel::Message
                    || openmt2001::time_panel::instance_passes(self.interface_mode(), 1)[0] != 0
                {
                    if panel == Panel::Message {
                        self.prompt_updates = self.prompt_updates.wrapping_add(1);
                    }
                    visit(self, panel)?;
                    self.collect_prompt_promotions();
                }
                next = self.announcement_dispatch.next(panel);
            }
        }
        Ok(())
    }

    #[cfg(test)]
    fn advance_prompt_updates(&mut self, pause: &openmt2001::pause::State) {
        self.walk_interface(pause, |_, _| Ok(())).unwrap();
    }
    /// The UI mode 0x4b5370 leaves the interface groups in. Statistics
    /// (0x49dcb0) and Options (0x49e860) both switch to mode 4, whose
    /// passes are zero: a prompt under either keeps its timeout and arming
    /// until the screen closes.
    fn interface_mode(&self) -> u32 {
        if !self.game_active || self.stats.is_some() || self.options_resume.is_some() {
            4
        } else {
            u32::from(self.auction.is_some())
        }
    }
    /// Whether the auction panel receives interface updates, which run its
    /// turn countdown (415ca0) and automatic pull-out. Mode 4 (Options,
    /// statistics) disables its group, and 43c8e0 skips a disabled group.
    /// The countdown itself has no pause gate.
    fn auction_panel_updates(&self) -> bool {
        self.interface_mode() != 4 && self.auction.as_ref().is_some_and(|a| a.visible)
    }
    fn visit_announcement(&mut self, session: &mut Session<'_>) -> Result<(), String> {
        session.advance_interface_tick(
            1,
            self.policy.calendar.suppress_rollover_query,
            |event| {
                use openmt2001::ai_messages::offers::auction::announcement::Call;
                match event {
                    Call::CreateSound => {
                        if self.auction_audio.is_some() {
                            auction_audio::request(
                                &self.auction_audio,
                                auction_audio::Operation::Create(auction_audio::Kind::Announcement),
                            )
                        } else {
                            self.pending_presentation.insert(0x4ad760);
                            Ok(0)
                        }
                    }
                    Call::ReleaseSound(handle) => auction_audio::request(
                        &self.auction_audio,
                        auction_audio::Operation::Release(handle),
                    ),
                    Call::Diagnostic(address) => {
                        eprintln!("Auction announcement diagnostic {address:08x}");
                        Ok(0)
                    }
                    Call::ClearSeconds => {
                        self.auction_seconds = None;
                        Ok(0)
                    }
                    Call::WriteSeconds(seconds) => {
                        self.auction_seconds = Some(seconds);
                        Ok(0)
                    }
                }
            },
        )?;
        Ok(())
    }
    fn interface_tick(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        self.begin_presentation(session)?;
        self.apply_restored_presentation(session.take_restored_presentation())?;
        self.event_list_opening = false;
        self.interface_ticks = self.interface_ticks.wrapping_add(1);
        if let Some(connection) = &session.connected {
            connection.worker.tick_chat();
        }
        self.walk_interface(&session.world.city.pause.clone(), |host, panel| {
            use openmt2001::ai_messages::offers::auction::announcement::Panel;
            match panel {
                Panel::Message => host.visit_prompt(session, assets),
                Panel::Announcement => host.visit_announcement(session),
            }
        })?;
        if self.policy.calendar.suppress_rollover_query
            || session.world.city.pause.bytes[3] as i8 > 0
        {
            return Ok(());
        }
        self.navigator_pointer_passes(session, assets)?;
        let mode = self.interface_mode();
        self.strategic_interface(mode == 0, self.policy.scheduler.iterations)?;
        //465490 switches GUI8b1050 to1 before any auction widget is shown.
        //Normal GUI0/2/3 share the other manager. Hidden Time widgets do not
        //receive428dc0, and their Chance caches survive subsequent city loads.
        for _ in 0..self.policy.scheduler.iterations {
            // 0x4207d0 ages the rival activity list, not the modal card-use notices.
            self.notices.tick();
            self.market_share.interface_tick();
            // 43c8e0 delivers event1 to Comparison in the primary UI manager.
            if mode != 1
                && let Some(comparison) = &mut self.comparison
            {
                comparison.interface_tick();
            }
        }
        let p = session
            .roster
            .manager
            .players
            .iter()
            .find(|p| p.reference == session.roster.status.current_player)
            .ok_or("Time current player missing")?;
        let entry = openmt2001::card_panel::Entry::player(
            p,
            session.world.city.auction.controller.reference != 0
                && session.world.city.auction.controller.record[0x7c] != 0,
        )?;
        let debt = *session
            .world
            .objective
            .cash_statuses
            .get(usize::from(p.bytes[0x1bc]))
            .ok_or("Time debt status outside roster")?
            != 0;
        let cash = current_cash(session)?;
        let mut runtime = self
            .time_runtime
            .lock()
            .map_err(|_| "Time runtime poisoned")?;
        for (instance, passes) in
            openmt2001::time_panel::instance_passes(mode, self.policy.scheduler.iterations)
                .into_iter()
                .enumerate()
        {
            if runtime.widgets[instance].visible {
                for _ in 0..passes {
                    runtime.chance_visuals[instance].tick(entry);
                    runtime.tick(cash, debt, instance)?;
                }
            }
        }
        drop(runtime);
        if !self.auction_panel_updates() {
            return Ok(());
        }
        let player = local_player(session)?;
        let mut controls = std::mem::take(&mut self.auction.as_mut().unwrap().controls);
        let result = (|| {
            for _ in 0..self.policy.scheduler.iterations {
                let bidder = bidder_view(session, player)?;
                if controls.timer_visible {
                    let no_sale = session.world.city.auction.controller.record[0x70] != 0;
                    controls.timer.tick(
                        bidder.current,
                        player,
                        bidder.winner,
                        no_sale,
                        |call| {
                            use openmt2001::auction_controls::TimerCall;
                            match call {
                                TimerCall::CreateSound => {
                                    if self.auction_audio.is_some() {
                                        auction_audio::request(
                                            &self.auction_audio,
                                            auction_audio::Operation::Create(
                                                auction_audio::Kind::TurnTimer,
                                            ),
                                        )
                                    } else {
                                        self.pending_presentation.insert(0x4ad760);
                                        Ok(0)
                                    }
                                }
                                TimerCall::ReleaseSound(handle) => auction_audio::request(
                                    &self.auction_audio,
                                    auction_audio::Operation::Release(handle),
                                ),
                                TimerCall::ClearText => {
                                    controls.timer_text = None;
                                    Ok(0)
                                }
                                TimerCall::WriteSeconds(seconds) => {
                                    controls.timer_text = Some(
                                        openmt2001::auction_controls::TimerText::Seconds(seconds),
                                    );
                                    Ok(0)
                                }
                                TimerCall::Label { no_sale } => {
                                    controls.timer_text =
                                        Some(openmt2001::auction_controls::TimerText::Label {
                                            no_sale,
                                        });
                                    Ok(0)
                                }
                            }
                        },
                    )?;
                }
                controls.tick(bidder, player, session.tutorial_state, |call| {
                    use openmt2001::auction_controls::TickCall;
                    match call {
                        TickCall::Withdraw(participant) => {
                            self.apply_auction_action(
                                session,
                                assets,
                                openmt2001::ai_messages::offers::auction::Command {
                                    action: 2,
                                    participant: u32::from(participant),
                                    amount: 0,
                                },
                            )?;
                            Ok(Some(bidder_view(session, player)?))
                        }
                        TickCall::Tutorial(control) if session.tutorial_state == 1 => {
                            self.dispatch_tutorial_callback(session, assets, control)?;
                            Ok(None)
                        }
                        _ => Ok(None),
                    }
                })?;
            }
            Ok(())
        })();
        self.auction.as_mut().unwrap().controls = controls;
        result
    }
    pub fn apply_auction_action(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        command: openmt2001::ai_messages::offers::auction::Command,
    ) -> Result<(), String> {
        let tutorial_state = session.tutorial_state;
        let bid_gate = std::cell::Cell::new(self.policy.ai_event_gate);
        let result = session.apply_auction_action(command, assets, |event| match event {
            openmt2001::live_commands::Event::AuctionTimeShow { cash } => {
                self.time_runtime
                    .lock()
                    .map_err(|_| "Time runtime poisoned")?
                    .show(cash, 1)?;
                Ok(0)
            }
            openmt2001::live_commands::Event::AuctionAction(call) => auction_action(
                call,
                &mut self.auction,
                &mut self.pending_presentation,
                tutorial_state,
                &self.auction_actor_events,
                &bid_gate,
            ),
            other => Err(format!("Auction action requires {other:?}")),
        });
        self.policy.ai_event_gate = bid_gate.get();
        result?;
        if let Some(auction) = &mut self.auction {
            auction.refresh_participants(session)?;
        }
        Ok(())
    }
    pub fn auction_button_enabled(&self, button: u32) -> bool {
        button <= 4
            && self.auction.as_ref().is_some_and(|auction| {
                auction.visible && auction.controls.buttons_enabled & (1 << button) != 0
            })
    }

    pub fn auction_button(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        button: u32,
    ) -> Result<(), String> {
        if self.failure.is_some() {
            return Err("Session stopped at an incomplete boundary".into());
        }
        // A queued release may outlive the panel it came from. Reject it before
        // reading player/auction state belonging to the former presentation.
        if self.auction.as_ref().is_none_or(|auction| !auction.visible) {
            return Ok(());
        }
        if button == 5 {
            if self.policy.scheduler.network_enabled {
                return Ok(());
            }
            // 414730 message12 index5 enters 414a31 and toggles565b9c+858.
            // Its original input child is a textureless 16px title-right strip.
            let next = !self.policy.ai_event_gate;
            if let Some(sender) = &self.auction_actor_events {
                sender
                    .send(auction_requests::ActorEvent::BidVoiceGate(next))
                    .map_err(|_| "Auction actor renderer disconnected".to_owned())?;
            }
            self.policy.ai_event_gate = next;
            self.auction.as_mut().unwrap().bid_voice_gate = next;
            return Ok(());
        }
        if !self.auction_button_enabled(button) {
            return Ok(());
        }
        let player = local_player(session)?;
        let view = bidder_view(session, player)?;
        let allowance = assets
            .image
            .game_data()?
            .get(openmt2001::game_data::economy::CONSTRUCTION_ALLOWANCE)
            .map_err(|e| e.to_string())?
            .amount;
        let auction = self.auction.as_mut().unwrap();
        let mut controls = std::mem::take(&mut auction.controls);
        let result = controls.button(button, view.current, player, view.price, |call| {
            use openmt2001::auction_controls::Call;
            match call {
                Call::Affordable(amount) => Ok(openmt2001::construction::affordable(
                    session.world.ledgers.players[usize::from(player)].cash,
                    allowance,
                    amount,
                    false,
                )),
                Call::Action(command) => self
                    .apply_auction_action(session, assets, command)
                    .map(|_| true),
                Call::Tutorial(control) if session.tutorial_state == 1 => {
                    self.dispatch_tutorial_callback(session, assets, control)?;
                    Ok(true)
                }
                _ => Ok(true),
            }
        });
        self.auction.as_mut().unwrap().controls = controls;
        if let Err(error) = &result {
            self.fail(error.clone());
        }
        result
    }
    /// Dispatch registered activity, interface and logic tasks in native
    /// registration order. Publish records around each callback so script
    /// pause/group changes affect this same dispatch, including the next task.
    pub fn frame(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        elapsed: i32,
    ) {
        self.frame_with_logic_boundary(session, assets, elapsed, |_, _| Ok(()));
    }

    /// Invoke input after a completed scheduler callback (0x481892), before
    /// any later central/interface timer callback in this frame. Local headless
    /// play uses one scheduler iteration per callback, as the original at 1x.
    pub fn frame_with_logic_boundary(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        elapsed: i32,
        mut boundary: impl FnMut(&mut Self, &mut Session<'_>) -> Result<(), String>,
    ) {
        self.frame_with_input_boundary(session, assets, elapsed, |host, session, phase| {
            if phase == InputPhase::Logic {
                boundary(host, session)
            } else {
                Ok(())
            }
        });
    }

    /// Interface input follows the control refresh (414730 message1), before
    /// the remaining central tail or a later scheduler callback in this frame.
    pub fn frame_with_input_boundary(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        elapsed: i32,
        mut boundary: impl FnMut(&mut Self, &mut Session<'_>, InputPhase) -> Result<(), String>,
    ) {
        if openmt2001::bridge_cost::enabled() {
            openmt2001::bridge_cost::host_frame(elapsed);
        }
        if self.stop_retired_camera() || self.failure.is_some() || self.result_completed {
            return;
        }
        if self.settle_direct_end(session, assets) {
            return;
        }
        self.collect_synchronization_dialog(session);
        // The native warning dispatcher blocks until OK. Retain the city and
        // its timers while the frontend owns the modal, then play on.
        if synchronization_dialog_active(session) {
            return;
        }
        // Client ingress and transport failures remain live while group2
        // waits; host decisions received from peers use the 5 Hz callback.
        if let Err(error) = self.pump_connected_commands(session, assets) {
            self.fail(error);
            return;
        }
        self.service_pending_snapshots(session, assets);
        self.collect_synchronization_dialog(session);
        if synchronization_dialog_active(session) {
            return;
        }
        if self.end_lost_connected_city(session)
            || session
                .connected
                .as_ref()
                .is_some_and(|c| c.commands.publication_blocked())
        {
            return;
        }
        // Receive-time commands run at the retained Total even when the
        // ceiling or a script pause disabled the normal logic timer.
        if session.world.pause.has_reason()
            && session
                .connected
                .as_ref()
                .is_some_and(|c| c.commands.late_ready())
        {
            self.tick(session, assets);
            if self.stop_retired_camera() || self.failure.is_some() || self.result_completed {
                return;
            }
            self.collect_synchronization_dialog(session);
            if synchronization_dialog_active(session) {
                return;
            }
        }
        if session.tutorial_state == 1 {
            self.collect_script_prompts(session);
            if let Some(completed) = self.tutorial_end_requested {
                self.running = false;
                if completed && !self.tutorial_completed {
                    // Native 4ba2bb selects the tutorial-specific mark-complete
                    // branch; Catalog::finish ignores the Win/Lose distinction.
                    if let Err(error) = openmt2001::campaign_store::commit_result(
                        &mut session.catalog,
                        session.campaign_profile.as_deref(),
                        &mut self.tutorial_applied,
                        openmt2001::outcome_notice::Sequence::Win,
                        Some(1),
                    ) {
                        self.fail(error);
                    } else {
                        self.tutorial_completed = true;
                    }
                }
                return;
            }
        }
        if session.tutorial_state == 1 && !self.tutorial_started {
            self.tutorial_started = true;
            // Level already ran at 4ba07d / 4bcd2f. The presenter only
            // consumes its retained commands; it must not restart the script.
            self.collect_script_prompts(session);
            if self.settle_direct_end(session, assets) {
                return;
            }
        }
        if self.stop_retired_camera() || self.failure.is_some() {
            return;
        }
        if self.comparison.is_none()
            && let Err(error) = self.refresh_comparison(session, assets)
        {
            self.fail(error);
            return;
        }
        let indices =
            match hover_colour_timer::indices(&session.hooks.timers, session.connected.is_some()) {
                Ok(indices) => indices,
                Err(error) => {
                    self.fail(error);
                    return;
                }
            };
        // The controller row drives hover colour and the strategic hover cache.
        // Keep original indices/order and stop on unsupported structural
        // edits rather than silently dropping/reidentifying task registrations.
        let identities: Vec<[u8; 4]> = session
            .hooks
            .timers
            .iter()
            .map(|task| task[16..20].try_into().unwrap())
            .collect();
        // The host's player pause freezes the logic accumulator as before;
        // interface task time continues. Script pauses instead change the
        // actual task enabled byte through the retained native group mask.
        let indices: Vec<_> = indices
            .into_iter()
            .filter(|index| {
                self.running
                    || u32::from_le_bytes(session.hooks.timers[*index][16..20].try_into().unwrap())
                        != 0x481680
            })
            .collect();
        let central = indices
            .iter()
            .position(|index| {
                u32::from_le_bytes(session.hooks.timers[*index][16..20].try_into().unwrap())
                    == 0x4ba580
            })
            .expect("unique central registration was validated");
        let mut tasks = indices
            .iter()
            .map(|index| session.hooks.timers[*index])
            .collect();
        let mut structural_error = false;
        // timers::dispatch has a String-only callback API. This local typed
        // result owns cancellation classification; no returned error text or
        // arbitrary failure is tested/suppressed based on the retirement flag.
        let mut cancelled = false;
        turbo_speed::enforce_multiplayer_cap(
            &mut self.policy.scheduler.iterations,
            self.policy.scheduler.network_enabled,
        );
        let dispatch_elapsed =
            turbo_speed::bound_frame_elapsed(elapsed, self.policy.scheduler.iterations);
        // A warning raised inside this pass doesn't skip the remaining due
        // callbacks: the original's blocking dialog returns into the same
        // pass, and only the next frame waits for OK.
        let result =
            openmt2001::timers::dispatch(&mut tasks, dispatch_elapsed, |_, address, tasks| {
                for (i, index) in indices.iter().enumerate() {
                    session.hooks.timers[*index] = tasks[i];
                }
                let callback_result = if self.stop_retired_camera() {
                    Err(camera_bridge::RequestError::Retired)
                } else {
                    match address {
                        // 4ba4d0 updates the retained descriptor colour and the
                        // strategic hover category; one registration serves both.
                        0x4ba4d0 => self
                            .controller_tick(session.world.clock.timing[5])
                            .map_err(camera_bridge::RequestError::Failed),
                        // 4baa10 delivers event11 every two seconds, independent
                        // of logic speed, rendering, and asynchronous status polls.
                        0x4baa10 => self
                            .refresh_activity(session, assets)
                            .map_err(camera_bridge::RequestError::Failed),
                        // All successful UI early returns converge here. One tail
                        // per actual central callback, never scheduler.iterations.
                        0x4ba580 => self
                            .interface_tick(session, assets)
                            .and_then(|()| boundary(self, session, InputPhase::Interface))
                            .map_err(camera_bridge::RequestError::Failed)
                            .and_then(|()| self.camera_central_tail(session)),
                        0x450410 => self
                            .pump_connected_synchronization(session, assets)
                            .map(|closed| {
                                if closed {
                                    self.synchronize_time = true;
                                }
                                self.collect_synchronization_dialog(session);
                            })
                            .map_err(camera_bridge::RequestError::Failed),
                        0x481680 => {
                            let before = session.world.clock.timing[0];
                            self.tick(session, assets);
                            if self.failure.is_none()
                                && session.world.clock.timing[0] != before
                                && let Err(error) = boundary(self, session, InputPhase::Logic)
                            {
                                self.fail(error);
                            }
                            if let Some(error) = &self.failure {
                                Err(camera_bridge::RequestError::Failed(error.clone()))
                            } else if self.stop_retired_camera() {
                                Err(camera_bridge::RequestError::Retired)
                            } else {
                                Ok(())
                            }
                        }
                        _ => Err(camera_bridge::RequestError::Failed(
                            "Live interface/logic timer callback changed".into(),
                        )),
                    }
                };
                if session.hooks.timers.len() != identities.len()
                    || session
                        .hooks
                        .timers
                        .iter()
                        .zip(&identities)
                        .any(|(task, address)| task[16..20] != address[..])
                {
                    structural_error = true;
                    return Err(
                        "Live timer scope cannot remove/reorder/replace/append registrations"
                            .into(),
                    );
                }
                for (i, index) in indices.iter().enumerate() {
                    tasks[i] = session.hooks.timers[*index];
                }
                match callback_result {
                    Err(
                        camera_bridge::RequestError::Failed(error)
                        | camera_bridge::RequestError::Rejected(error),
                    ) => return Err(error),
                    Err(camera_bridge::RequestError::Retired) => {
                        self.stop_retired_camera();
                        cancelled = true;
                        return Err("Explicit camera retirement interrupted timer dispatch".into());
                    }
                    Ok(()) => {}
                }
                if self.result_completed {
                    cancelled = true;
                    return Err("Game.End completed timer dispatch".into());
                }
                if let Some(error) = &self.failure {
                    return Err(error.clone());
                }
                if self.stop_retired_camera() {
                    cancelled = true;
                    return Err("Explicit camera retirement interrupted timer dispatch".into());
                }
                Ok(())
            });
        if !structural_error {
            for (i, index) in indices.iter().enumerate() {
                session.hooks.timers[*index] = tasks[i];
            }
        }
        match result {
            Err(_) if cancelled => {
                self.stop_retired_camera();
            }
            Err(error) => self.fail(error),
            Ok(ratios) => {
                if self.stop_retired_camera() {
                    return;
                }
                // Existing per-logic audio remains unchanged. This is the end
                // of the currently owned dispatch, not a claim that every
                // original4afbf0 virtual service has been joined here.
                let result = self
                    .request_camera(camera_bridge::Operation::CurrentPose)
                    .and_then(|_| {
                        self.request_camera(camera_bridge::Operation::Sample {
                            ratio_bits: ratios[central].to_bits(),
                        })
                    });
                if let Err(error) = result {
                    self.camera_error(error);
                }
            }
        }
    }
    fn collect_synchronization_dialog(&mut self, session: &mut Session<'_>) {
        if let Some(connection) = &mut session.connected {
            if connection.commands.late_ready() {
                return;
            }
            if let Some(request) = connection.commands.late_notice.next_request() {
                self.pending_prompts.push(request);
            }
            if connection.commands.late_notice.is_waiting() {
                return;
            }
        }
        if let Some(connection) = &mut session.connected
            && let Some(request) = connection.synchronization.samples.dialogs.next_request()
        {
            self.pending_prompts.push(request);
        }
    }
}

/// Applied sale/takeover callbacks through the shared 0x451448 call.
/// Selection belongs to the interface, which consumes these pool identities.
pub fn business_trade_panel_building(
    event: &openmt2001::session::tick::Event<'_>,
) -> Option<usize> {
    use openmt2001::{business_sale, business_takeover, live_commands, session::tick::Event};
    match event {
        Event::Command(live_commands::Event::BusinessSale(business_sale::Call::BuildingPanel(
            building,
        )))
        | Event::Command(live_commands::Event::BusinessTakeover(
            business_takeover::Call::BuildingPanel(building),
        )) => Some(*building),
        _ => None,
    }
}

/// Test adapter for the same two envelopes consumed by the live match arm.
#[cfg(test)]
fn account_event_ui_post(
    event: &openmt2001::session::tick::Event<'_>,
    current_slot: Option<u8>,
    post: impl FnMut(f32) -> Result<u32, String>,
) -> Option<Result<u32, String>> {
    use openmt2001::live_commands;
    use openmt2001::session::tick::Event;
    let posting = match event {
        Event::AccountPosted(posting)
        | Event::Command(live_commands::Event::AccountPosted(posting)) => *posting,
        _ => return None,
    };
    Some(account_ui_post(posting, current_slot, post))
}

/// Route an already-applied posting without touching balances or netting amounts.
fn account_ui_post(
    posting: openmt2001::economy::AccountPosting,
    current_slot: Option<u8>,
    mut post: impl FnMut(f32) -> Result<u32, String>,
) -> Result<u32, String> {
    if current_slot.map(usize::from) == Some(posting.player) {
        post(posting.amount)
    } else {
        Ok(0)
    }
}

/// Original48a5a0 presentation after the account has already been posted.
fn ledger_ui_post(
    cash_arrow: &mut openmt2001::cash_arrow::State,
    sound: &Option<std::sync::mpsc::Sender<gameplay_requests::Request>>,
    current: bool,
    amount: f32,
    threshold: f32,
) -> Result<u32, String> {
    ledger_ui_post_with(current, amount, threshold, |call| {
        ledger_ui_call(cash_arrow, sound, call)
    })
}

fn ledger_ui_post_with(
    current: bool,
    amount: f32,
    threshold: f32,
    mut call: impl FnMut(openmt2001::category_ownership::Seam) -> Result<u32, String>,
) -> Result<u32, String> {
    use openmt2001::category_ownership::Seam;
    if !current {
        return Ok(0);
    }
    let sale = if amount > threshold {
        true
    } else if amount < threshold || amount.is_nan() {
        false
    } else {
        return Ok(0);
    };
    let pulse = Seam::NativeUiCall {
        address: if sale { 0x4c6290 } else { 0x4c62d0 },
        args: [0; 6],
        argument_count: 0,
    };
    let cue = Seam::NativeUiCall {
        address: 0x4ad760,
        args: [if sale { 0x541cc8 } else { 0x541cb4 }, 0, 0, 0, 1, 0x3c],
        argument_count: 6,
    };
    if sale {
        call(cue)?;
        call(pulse)
    } else {
        call(pulse)?;
        call(cue)
    }
}

pub fn ledger_ui_call(
    cash_arrow: &mut openmt2001::cash_arrow::State,
    sound: &Option<std::sync::mpsc::Sender<gameplay_requests::Request>>,
    call: openmt2001::category_ownership::Seam,
) -> Result<u32, String> {
    use openmt2001::category_ownership::Seam;
    match call {
        Seam::NativeUiCall {
            address: 0x4ad760,
            args,
            argument_count: 6,
        } => {
            let sale = match args {
                [0x541cc8, 0, 0, 0, 1, 0x3c] => true,
                [0x541cb4, 0, 0, 0, 1, 0x3c] => false,
                _ => return Err("property transfer sound call changed".into()),
            };
            gameplay_requests::enqueue(sound, gameplay_requests::Operation::Ledger { sale })?;
            Ok(0)
        }
        Seam::NativeUiCall {
            address: address @ (0x4c6290 | 0x4c62d0),
            args: [0, 0, 0, 0, 0, 0],
            argument_count: 0,
        } => {
            cash_arrow.start(address == 0x4c6290);
            Ok(0)
        }
        _ => Err("unsupported property transfer presentation call".into()),
    }
}

fn local_player(session: &Session<'_>) -> Result<u8, String> {
    session
        .roster
        .manager
        .players
        .iter()
        .find(|p| p.reference == session.roster.status.current_player)
        .map(|p| p.bytes[0x1bc])
        .ok_or("Auction current player missing".into())
}
fn bidder_view(
    session: &Session<'_>,
    player: u8,
) -> Result<openmt2001::auction_controls::Bidder, String> {
    if player >= 6 {
        return Err("Auction local player exceeds six participants".into());
    }
    let record = &session.world.city.auction.controller.record;
    let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    Ok(openmt2001::auction_controls::Bidder {
        current: word(0x58),
        winner: word(0x60),
        price: word(0x6c),
        passed: record[usize::from(player) * 12 + 0x10],
        withdrawn: record[usize::from(player) * 12 + 0x12],
    })
}
fn current_cash(session: &Session<'_>) -> Result<f32, String> {
    let slot = session
        .roster
        .manager
        .players
        .iter()
        .position(|player| player.reference == session.roster.status.current_player)
        .ok_or("Time current player missing")?;
    session
        .world
        .ledgers
        .players
        .get(slot)
        .map(|player| player.cash)
        .ok_or_else(|| "Time current account missing".into())
}

pub use openmt2001::auction_panel::action as auction_action;

///Same source FISTP-low-word conversion using the public portable arithmetic.
///Nonfinite/indefinite conversions produce low word0; no private economy API.
fn picking_ftol(value: f64) -> i32 {
    openmt2001::x87::Sum::from_f64(value).map_or(0, |number| number.ftol_low_word())
}
fn apply_source_picking_command(
    process: &process_runtime::Handle,
    command: &level_script::Command,
    arguments: &[Value],
) -> Result<(), String> {
    use process_runtime::PickingWrite;
    let target = || match arguments.first() {
        Some(Value::Number(value)) => Some(picking_ftol(*value)),
        _ => None,
    };
    let write = match command {
        level_script::Command::TutorialDisableAllPicking => PickingWrite::DisableAll,
        level_script::Command::TutorialEnableAllPicking => PickingWrite::EnableAll,
        level_script::Command::TutorialDisableCameraControl => PickingWrite::CameraDisable,
        level_script::Command::TutorialEnableCameraControl => PickingWrite::CameraEnable,
        level_script::Command::TutorialEnableBlockPicking => PickingWrite::Block(target()),
        level_script::Command::TutorialEnableBuildingPicking => PickingWrite::Building(target()),
        _ => return Ok(()),
    };
    process.picking_write(write).map_err(|e| e.to_string())
}
fn tutorial_pick_target(arguments: &[Value]) -> Result<Option<u32>, String> {
    Ok(match arguments.first() {
        Some(Value::Number(value)) => match picking_ftol(*value) {
            -1 => None,
            value => Some(value as u32),
        },
        _ => None,
    })
}

pub use openmt2001::prompt_queue::script_request;

fn human_dialog_ui(
    prompts: &mut Vec<prompt_queue::Request>,
    address: u32,
    arguments: [u32; 4],
    count: usize,
    name: Option<[u8; 96]>,
) -> Result<(), String> {
    if address == 0x43be20 && count == 0 {
        prompts.push(prompt_queue::Request {
            script: None,
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
            dialog: Some(openmt2001::human_dialog::Dialog::default()),
        });
        return Ok(());
    }
    prompts
        .iter_mut()
        .rev()
        .find_map(|r| r.dialog.as_mut())
        .ok_or("Human modal write has no allocated prompt")?
        .ui(address, arguments, count, name)
}

#[cfg(test)]
#[path = "live_host/property_status_tests.rs"]
mod property_status_tests;

#[path = "live_host/outcome.rs"]
mod outcome;
use outcome::outcome_ui;

#[cfg(test)]
#[path = "live_host/outcome_tests.rs"]
mod outcome_tests;

#[cfg(test)]
#[path = "live_host/report_activity_tests.rs"]
mod report_activity_tests;

fn city_task_indices(
    timers: &[openmt2001::timers::Task],
    connected: bool,
) -> Result<Vec<usize>, String> {
    let indices: Vec<_> = timers
        .iter()
        .enumerate()
        .filter_map(|(index, task)| {
            matches!(
                u32::from_le_bytes(task[16..20].try_into().unwrap()),
                0x4baa10 | 0x4ba580 | 0x481680 | 0x450410
            )
            .then_some(index)
        })
        .collect();
    // 450470 disables the process registration; it remains in later local
    // cities. Keep its index and disabled state rather than counting it as a
    // fourth required local task or removing it from the retained table.
    let network_count = indices
        .iter()
        .filter(|&&i| timers[i][16..20] == 0x450410_u32.to_le_bytes())
        .count();
    if network_count > 1
        || (connected && network_count != 1)
        || indices.len() != 3 + network_count
        || [0x4baa10, 0x4ba580, 0x481680].into_iter().any(|address| {
            indices
                .iter()
                .filter(|i| u32::from_le_bytes(timers[**i][16..20].try_into().unwrap()) == address)
                .count()
                != 1
        })
    {
        return Err("Missing unique original activity/interface/logic timer registration".into());
    }
    Ok(indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_network_timer_does_not_block_a_later_local_city() {
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        let mut network = [0; 20];
        openmt2001::timers::configure(&mut network, 5., 0x450410);
        network[0] = 0; // Native 450470 keeps the registration after Quit.
        tasks.push(network);
        assert_eq!(city_task_indices(&tasks, false).unwrap(), vec![0, 2, 3, 4]);
        assert_eq!(city_task_indices(&tasks, true).unwrap(), vec![0, 2, 3, 4]);
        tasks.push(tasks[0]);
        assert!(city_task_indices(&tasks, false).is_err());
        tasks.pop();
        tasks.push(network);
        assert!(city_task_indices(&tasks, true).is_err());
    }

    #[test]
    fn auction_save_collects_unobserved_message_promotions_without_advancing() {
        let mut host = Host::new([0.; 3]);
        host.announcement_dispatch.show_announcement();
        assert_eq!(host.announcement_dispatch.advance(1), 1);
        host.refuse_insufficient_cash().unwrap();
        assert_eq!(host.prompt_promotions_seen, 0);
        let mut saved = host.auction_save_state().unwrap().announcement_dispatch;
        // Saving must preserve the pending promotion, without consuming it.
        assert_eq!(saved.advance(1), 2);
        host.collect_prompt_promotions();
        let mut saved = host.auction_save_state().unwrap().announcement_dispatch;
        assert_eq!(saved.advance(1), 2);
        assert_eq!(host.announcement_dispatch.advance(1), 2);
        let mut saved = host.auction_save_state().unwrap().announcement_dispatch;
        assert_eq!(saved.advance(1), 1);
    }
    #[test]
    fn insufficient_cash_refusal_queues_the_refusal_modal() {
        // 48a6d0: Blake's portrait 0x12e, title 0x6b6, body 0x6c2, one
        // confirm button (0x59b), and 43be20 ends a local scheduler batch.
        let mut host = Host::new([0.; 3]);
        host.policy.scheduler.iterations = 4;
        host.refuse_insufficient_cash().unwrap();
        assert_eq!(host.policy.scheduler.iterations, 1);
        assert_eq!(host.pending_prompts.len(), 1);
        let dialog = host.pending_prompts[0].dialog.as_ref().unwrap();
        assert_eq!(
            (dialog.portrait, dialog.title, dialog.body),
            (0x12e, 0x6b6, 0x6c2)
        );
        assert_eq!((dialog.button_count, dialog.buttons[0]), (1, 0x59b));
    }
    #[test]
    fn options_quit_menu_replies_preserve_pause_or_abandon_once() {
        use crate::{game_options, human_dialog};
        use openmt2001::level_catalog::{Catalog, Labels, Registration};
        // Abandonment returns as 4ba313..4ba385 does: campaign and Bonus to
        // scenarios, tutorial to tutorials, a network game to its session list,
        // Custom (option word 3), Skirmish (1), Sandbox (2) and other modes to
        // the main menu. It never increments attempts or unlocks.
        for (id, option_word, network, target) in [
            (200001, 0, false, ResultMenu::Scenarios),
            (200001, 1, false, ResultMenu::Main),
            (400001, 0, false, ResultMenu::Scenarios),
            (400002, 2, false, ResultMenu::Main),
            // A Sandbox whose option word is 0 follows the level flags.
            (400002, 0, false, ResultMenu::Scenarios),
            (100001, 0, false, ResultMenu::Tutorials),
            (900001, 0, false, ResultMenu::Main),
            (500001, 3, false, ResultMenu::Main),
            (300001, 1, false, ResultMenu::Main),
            (300001, 0, true, ResultMenu::Sessions),
        ] {
            for player_paused in [false, true] {
                for button in [0, 1] {
                    let mut catalog = Catalog::default();
                    catalog
                        .register(
                            Registration {
                                id,
                                directory: b"fixture".to_vec(),
                                labels: Labels::Localized {
                                    title: 1,
                                    description: 2,
                                },
                                checksum: 0,
                            },
                            true,
                            true,
                        )
                        .unwrap();
                    let before_levels = catalog.levels.clone();
                    let mut host = Host::new([0.; 3]);
                    host.game_active = true;
                    host.set_running(true);
                    let mut pause = openmt2001::pause::State::default();
                    let mut timers = openmt2001::timers::startup_tasks([0; 20]);
                    if player_paused {
                        host.toggle_player_pause(&mut pause, &mut timers, |_, _| Ok(()))
                            .unwrap();
                    }
                    let before_options = (pause.clone(), timers.clone());
                    host.options(&mut pause, &mut timers, true).unwrap();
                    host.policy.scheduler.iterations = 4;
                    let before_quit = (pause.clone(), timers.clone());
                    let assets = game_options::Assets::test_menu();
                    let mut menu = game_options::View::default();
                    menu.open(true);
                    assert_eq!(menu.mouse(&assets, Some([65., 5.]), true), None);
                    assert_eq!(
                        menu.mouse(&assets, Some([65., 5.]), false),
                        Some(game_options::Button::Quit)
                    );
                    assert!(host.game_active && !host.running && menu.open);
                    let request = menu.quit_prompt.request().unwrap();
                    assert_eq!((request.title, request.body), (1763, 1764));
                    assert_eq!(request.dialog.unwrap().buttons, [1636, 1637]);
                    assert!(!request.dialog.unwrap().timeout);
                    // Past the original normal prompt's 1000-tick timeout.
                    for _ in 0..1050 {
                        assert_eq!(menu.quit_prompt.tick(), None);
                    }
                    assert!(menu.quit_prompt.take_dialog_replies().is_empty());
                    let buttons = [[0., 0., 60., 24.], [80., 0., 140., 24.]];
                    menu.quit_prompt.cursor([buttons[button][0] + 1., 1.]);
                    menu.quit_prompt.dialog_mouse(true, &buttons);
                    menu.quit_prompt.dialog_mouse(false, &buttons);
                    let replies = menu.quit_prompt.take_dialog_replies();
                    assert_eq!(
                        replies,
                        vec![human_dialog::Reply {
                            callback: openmt2001::human_dialog::quit::CITY_CALLBACK,
                            context: 0,
                            button: button as u32,
                        }]
                    );
                    // Yes settles a connected game's network (0x4ba1d0), once.
                    let mut settled = 0;
                    host.reply_options_quit(
                        &mut catalog,
                        None,
                        option_word,
                        network,
                        replies[0].button,
                        |_| {
                            settled += 1;
                            Ok(())
                        },
                    )
                    .unwrap();
                    assert_eq!(settled, usize::from(button == 0));
                    menu.quit_prompt.finish_dismiss(vec![]);
                    assert!(menu.quit_prompt.request().is_none());
                    assert_eq!(catalog.levels, before_levels);
                    assert_eq!((pause.clone(), timers.clone()), before_quit);
                    assert_eq!(host.policy.scheduler.iterations, 4);
                    if button == 1 {
                        assert!(host.game_active && menu.open);
                        assert_eq!(host.result_review(&catalog), None);
                        // Continue remains usable and restores the earlier hold.
                        assert_eq!(menu.mouse(&assets, Some([5., 5.]), true), None);
                        assert_eq!(
                            menu.mouse(&assets, Some([5., 5.]), false),
                            Some(game_options::Button::Continue)
                        );
                        menu.close();
                        host.options(&mut pause, &mut timers, false).unwrap();
                        assert!(host.running);
                        assert_eq!(host.player_paused(), player_paused);
                        assert_eq!((pause, timers), before_options);
                    } else {
                        assert!(!host.game_active && !host.running);
                        assert_eq!(
                            host.result_review(&catalog),
                            Some(ResultReview::Menu(target))
                        );
                        // A repeated callback cannot persist, award, or end again.
                        host.reply_options_quit(
                            &mut catalog,
                            Some(std::path::Path::new("")),
                            option_word,
                            network,
                            0,
                            |_| Err("the network was already settled".into()),
                        )
                        .unwrap();
                        assert_eq!(catalog.levels, before_levels);
                        assert!(host.result_request.is_none());
                        host.set_running(true);
                        assert!(!host.running);
                    }
                }
            }
        }
        let desktop = openmt2001::human_dialog::quit::desktop();
        assert_eq!(
            (desktop.title, desktop.body, desktop.callback),
            (1765, 1766, 0x495670)
        );
    }
    #[test]
    fn scenario_reminder_open_and_dismiss_preserve_player_pause() {
        let mut level = openmt2001::level_catalog::Level {
            bytes: [0; openmt2001::level_catalog::RECORD_SIZE],
        };
        level.bytes[0x87c] = 1;
        level.bytes[1] = 1;
        level.bytes[0x44..0x48].copy_from_slice(&100u32.to_le_bytes());
        level.bytes[0x854..0x858].copy_from_slice(&101u32.to_le_bytes());
        for paused in [false, true] {
            let mut host = Host::new([0.; 3]);
            host.set_running(true);
            let mut pause = openmt2001::pause::State::default();
            let mut timers = openmt2001::timers::startup_tasks([0; 20]);
            if paused {
                host.toggle_player_pause(&mut pause, &mut timers, |_, _| Ok(()))
                    .unwrap();
            }
            let before = (
                pause.clone(),
                timers.clone(),
                host.running,
                host.player_paused(),
            );
            host.policy.scheduler.iterations = 4;
            host.scenario_reminder(&level, 6);
            let mut ui = prompt_queue::State::default();
            ui.submit(host.pending_prompts.pop().unwrap());
            assert_eq!(host.policy.scheduler.iterations, 1);
            ui.dialog_button(0);
            assert_eq!(
                ui.take_dialog_replies(),
                vec![openmt2001::human_dialog::Reply {
                    callback: 0,
                    context: 0,
                    button: 0
                }]
            );
            ui.finish_dismiss(vec![]);
            assert!(ui.request().is_none());
            assert_eq!((pause, timers, host.running, host.player_paused()), before);
        }
    }

    #[test]
    fn auction_toggle_reopen_resets_indicator_and_voice_gate() {
        use openmt2001::ai_messages::offers::auction::Call;
        let mut auction = Some(Auction {
            bid_voice_gate: true,
            ..Default::default()
        });
        let gate = std::cell::Cell::new(true);
        let (sender, receiver) = std::sync::mpsc::channel();
        auction_action(
            Call::ShowPanel(0x565b9c),
            &mut auction,
            &mut Default::default(),
            0,
            &Some(sender),
            &gate,
        )
        .unwrap();
        let auction = auction.unwrap();
        assert!(auction.visible);
        assert!(!auction.bid_voice_gate);
        assert!(!gate.get());
        assert!(matches!(
            receiver.try_recv().unwrap(),
            auction_requests::ActorEvent::BidVoiceGate(false)
        ));
    }
    #[test]
    fn account_post_feedback_filters_and_preserves_each_posting_order() {
        use openmt2001::economy::{
            self, BusinessDayParameters, PlayerAccount, ResidentAccounts, Utilities,
        };
        use openmt2001::{category_ownership::Seam, economy::AccountPosting};
        let mut records = vec![[0; 0x220]; 600];
        let mut parameters: Vec<_> = (0..600).map(|_| None).collect();
        for (slot, tenant, landlord, rent) in [
            (0, 1, 2, 75u16),
            (3, 2, 1, 125),
            (5, 1, 2, 0),
            (8, 1, 1, 900),
            (12, 1, 2, 50),
        ] {
            records[slot][..4].copy_from_slice(&2u32.to_le_bytes());
            records[slot][10] = tenant;
            records[slot][0x18..0x1a].copy_from_slice(&rent.to_le_bytes());
            records[slot][0x21c] = 1;
            parameters[slot] = Some(BusinessDayParameters {
                capacity: 0,
                catalog_mask: 0,
                prices: Vec::new(),
                utility_scalar: 0,
                utility_rates: [0.; 4],
                landlord,
            });
        }
        let mut players: Vec<_> = (0..2)
            .map(|_| {
                let mut player = PlayerAccount::from_runtime(&[0; 0x1b8]).unwrap();
                player.cash = 1000.;
                player
            })
            .collect();
        let postings = economy::update_daily_businesses(
            &mut records,
            &parameters,
            &mut ResidentAccounts {
                active_count: 0,
                nodes: Vec::new(),
                accounts: Vec::new(),
            },
            &mut players,
            &mut Utilities::new([0; 4]),
        )
        .unwrap();
        let mut calls = Vec::new();
        for posting in postings.iter().copied() {
            account_ui_post(posting, Some(0), |amount| {
                ledger_ui_post_with(true, amount, 0., |call| {
                    calls.push(call);
                    Ok(0)
                })
            })
            .unwrap();
        }
        let pulse = |credit| Seam::NativeUiCall {
            address: if credit { 0x4c6290 } else { 0x4c62d0 },
            args: [0; 6],
            argument_count: 0,
        };
        let sound = |credit| Seam::NativeUiCall {
            address: 0x4ad760,
            args: [if credit { 0x541cc8 } else { 0x541cb4 }, 0, 0, 0, 1, 0x3c],
            argument_count: 6,
        };
        assert_eq!(
            calls,
            vec![
                pulse(false),
                sound(false),
                sound(true),
                pulse(true),
                pulse(false),
                sound(false),
            ]
        );
        account_ui_post(
            AccountPosting {
                player: 0,
                amount: 100.,
            },
            None,
            |_| panic!("no local account"),
        )
        .unwrap();
        assert_eq!(
            players.iter().map(|p| p.cash).collect::<Vec<_>>(),
            [1000., 1000.]
        );
        ledger_ui_post_with(false, 100., 0., |_| panic!("other player")).unwrap();
    }

    #[test]
    fn property_broadcast_dispatcher_is_inert_after_refresh() {
        // 451720 has already called 405260 for this kind. The following
        // 48c1a0 dispatcher selects 48c3c6: clear flag and return.
        let kind = 0x26u32;
        let mut packet = [0u8; 0x30];
        packet[4..8].copy_from_slice(&kind.to_le_bytes());
        assert!(property_refresh_broadcast(&packet));
        packet[4..8].copy_from_slice(&0x31u32.to_le_bytes());
        assert!(!property_refresh_broadcast(&packet));
    }
    #[test]
    fn faulted_tick_cannot_be_replayed_by_resume() {
        let mut host = Host::new([0.; 3]);
        host.set_running(true);
        host.fail("failure after retained mutation".into());
        host.set_running(true);
        assert!(!host.running);
        assert_eq!(
            host.failure.as_deref(),
            Some("failure after retained mutation")
        );
    }
    #[test]
    fn options_restore_worker_pause_state_and_cannot_resume_a_fault() {
        let mut host = Host::new([0.; 3]);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x5a; 20]);
        for was_running in [false, true] {
            host.set_running(was_running);
            host.options(&mut pause, &mut timers, true).unwrap();
            host.options(&mut pause, &mut timers, true).unwrap();
            host.set_running(true);
            assert!(
                !host.running,
                "Options must retain its pause during other queued input"
            );
            host.options(&mut pause, &mut timers, false).unwrap();
            assert_eq!(host.running, was_running);
            host.options(&mut pause, &mut timers, false).unwrap();
            assert_eq!(host.running, was_running);
        }
        host.options(&mut pause, &mut timers, true).unwrap();
        host.fail("failure after retained mutation".into());
        host.options(&mut pause, &mut timers, false).unwrap();
        assert!(!host.running);
        host.fail("later stale action".into());
        assert_eq!(
            host.failure.as_deref(),
            Some("failure after retained mutation")
        );
    }
    #[test]
    fn options_over_a_prompt_freezes_its_updates_and_restores_the_pause() {
        for (network, script_pause) in [(false, false), (false, true), (true, false)] {
            let mut host = Host::new([0.; 3]);
            host.policy.scheduler.network_enabled = network;
            host.game_active = true;
            host.set_running(true);
            let mut pause = openmt2001::pause::State::default();
            let mut timers = openmt2001::timers::startup_tasks([0; 20]);
            if script_pause {
                // A scenario tip's own Game.Pause hold.
                pause
                    .pause(0, |change, _| {
                        change.apply(&mut timers);
                        Ok(())
                    })
                    .unwrap();
            }
            let before = (pause.clone(), timers.clone(), host.running);
            assert_eq!(host.interface_mode(), 0);
            host.options(&mut pause, &mut timers, true).unwrap();
            // Mode 4: the prompt's Return arming and timeout get no passes.
            assert_eq!(host.interface_mode(), 4);
            assert_eq!(
                openmt2001::time_panel::instance_passes(host.interface_mode(), 4),
                [0, 0]
            );
            host.options(&mut pause, &mut timers, false).unwrap();
            assert_eq!(host.interface_mode(), 0);
            assert_eq!((pause, timers, host.running), before);
        }
    }
    #[test]
    fn options_reason_zero_preserves_other_reason_and_interface_task() {
        let mut host = Host::new([0.; 3]);
        host.set_running(true);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
        for t in &mut timers {
            t[12..16].copy_from_slice(&37.5f32.to_le_bytes());
        }
        let before = timers.clone();
        host.options(&mut pause, &mut timers, true).unwrap();
        host.options(&mut pause, &mut timers, true).unwrap();
        assert_eq!(&pause.bytes[..4], &[1, 0, 0, 0]);
        assert_eq!(pause.bytes[8], 1);
        assert!(host.options_save_allowed(&pause, &timers));
        for (i, t) in timers.iter().enumerate() {
            let mut wanted = before[i];
            if i == 3 {
                wanted[0] = 0;
            }
            assert_eq!(*t, wanted);
        }
        assert_eq!(timers[2][0], 1, "interface mask1 stays live");
        pause
            .pause(1, |change, _| {
                change.apply(&mut timers);
                Ok(())
            })
            .unwrap();
        host.options(&mut pause, &mut timers, false).unwrap();
        host.options(&mut pause, &mut timers, false).unwrap();
        assert_eq!(&pause.bytes[..4], &[0, 1, 0, 0]);
        assert_eq!(pause.bytes[8], 1);
        assert!(
            !host.options_save_allowed(&pause, &timers),
            "another reason cannot impersonate this Options owner"
        );
        assert_eq!(timers[3][0], 0);
        assert_eq!(timers[2][0], 1);
        assert!(host.running);
        pause
            .unpause(1, |change, _| {
                change.apply(&mut timers);
                Ok(())
            })
            .unwrap();
        assert_eq!(timers, before);
        assert_eq!(pause.bytes, [0; 9]);
    }
    #[test]
    fn options_close_retains_another_reason_zero_and_rechecks_real_timer_state() {
        let mut host = Host::new([0.; 3]);
        host.set_running(true);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
        pause
            .pause(0, |change, _| {
                change.apply(&mut timers);
                Ok(())
            })
            .unwrap();
        host.options(&mut pause, &mut timers, true).unwrap();
        assert_eq!(pause.bytes[0], 2);
        assert!(host.options_save_allowed(&pause, &timers));
        timers[3][0] = 1;
        assert!(!host.options_save_allowed(&pause, &timers));
        timers[3][0] = 0;
        host.options(&mut pause, &mut timers, false).unwrap();
        assert_eq!(pause.bytes[0], 1);
        assert_eq!(timers[3][0], 0);
        assert!(!host.options_save_allowed(&pause, &timers));
    }
    #[test]
    fn options_save_projection_releases_only_the_owned_copy() {
        for other in [None, Some(0), Some(1)] {
            let mut host = Host::new([0.; 3]);
            host.set_running(true);
            let mut pause = openmt2001::pause::State::default();
            let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
            for (i, t) in timers.iter_mut().enumerate() {
                t[12..16].copy_from_slice(&(13.25 + i as f32).to_le_bytes());
            }
            if let Some(reason) = other {
                pause
                    .pause(reason, |change, _| {
                        change.apply(&mut timers);
                        Ok(())
                    })
                    .unwrap();
            }
            let expected = (pause.clone(), timers.clone());
            host.options(&mut pause, &mut timers, true).unwrap();
            let live = (pause.clone(), timers.clone());
            let projected = host
                .options_save_projection(&pause, &timers)
                .unwrap()
                .unwrap();
            assert_eq!(projected, expected);
            assert_eq!((pause.clone(), timers.clone()), live);
            assert!(host.options_save_allowed(&pause, &timers));
            assert!(!host.running);
            host.options(&mut pause, &mut timers, false).unwrap();
            assert_eq!((pause, timers), expected);
        }
    }
    #[test]
    fn options_save_projection_refuses_unaccountable_owned_counter() {
        let mut host = Host::new([0.; 3]);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x3c; 20]);
        assert!(
            host.options_save_projection(&pause, &timers)
                .unwrap()
                .is_none()
        );
        host.options(&mut pause, &mut timers, true).unwrap();
        pause.bytes[0] = 128;
        let live = (pause.clone(), timers.clone());
        assert!(host.options_save_projection(&pause, &timers).is_err());
        assert_eq!((pause, timers), live);
    }
    #[test]
    fn network_options_does_not_mint_local_pause_reason() {
        let mut host = Host::new([0.; 3]);
        host.policy.scheduler.network_enabled = true;
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
        let before = timers.clone();
        host.options(&mut pause, &mut timers, true).unwrap();
        host.options(&mut pause, &mut timers, false).unwrap();
        assert_eq!(pause.bytes, [0; 9]);
        assert_eq!(timers, before);
    }
    #[test]
    fn network_options_keeps_the_connected_simulation_running() {
        // No reason, the tick-ceiling reason 1, the barrier reason 2, or both.
        for held in [&[][..], &[1], &[2], &[1, 2]] {
            let mut host = Host::new([0.; 3]);
            host.policy.scheduler.network_enabled = true;
            host.set_running(true);
            let mut pause = openmt2001::pause::State::default();
            let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
            let mut apply = |change: openmt2001::pause::Timers, _: &mut _| {
                change.apply(&mut timers);
                Ok(())
            };
            for &reason in held {
                pause.pause(reason, &mut apply).unwrap();
            }
            let network = (pause.clone(), timers.clone());
            host.options(&mut pause, &mut timers, true).unwrap();
            // Logic dispatch keys off `running`: it stays on under Options,
            // and repeated opens neither stop it nor add a reason.
            assert!(host.running, "{held:?}");
            host.options(&mut pause, &mut timers, true).unwrap();
            assert!(host.running);
            assert_eq!((pause.clone(), timers.clone()), network);
            // The network producers still own their reasons while Options is up.
            let mut apply = |change: openmt2001::pause::Timers, _: &mut _| {
                change.apply(&mut timers);
                Ok(())
            };
            for &reason in held {
                pause.unpause(reason, &mut apply).unwrap();
            }
            assert!(!pause.has_reason());
            for &reason in held {
                pause.pause(reason, &mut apply).unwrap();
            }
            assert!(host.running);
            // Stats and focus are also not local pause owners here.
            host.toggle_player_pause(&mut pause, &mut timers, |_, _| Ok(()))
                .unwrap();
            host.focus(&mut pause, &mut timers, false, |_| {
                Ok(openmt2001::native_input::focus::Prefix::Complete(None))
            })
            .unwrap();
            assert_eq!((pause.clone(), timers.clone()), network);
            host.options(&mut pause, &mut timers, false).unwrap();
            assert!(host.running);
            assert_eq!((pause, timers), network);
        }
    }
    #[test]
    fn network_options_never_admits_a_manual_save() {
        let mut host = Host::new([0.; 3]);
        host.policy.scheduler.network_enabled = true;
        host.set_running(true);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x6b; 20]);
        assert!(!host.options_save_allowed(&pause, &timers));
        host.options(&mut pause, &mut timers, true).unwrap();
        // A menu that still shows Save cannot get a write admitted, even with
        // the player's run latch off as an offline Options hold would leave it.
        assert!(!host.options_save_allowed(&pause, &timers));
        assert!(host.options_save_projection(&pause, &timers).is_err());
        host.set_running(false);
        assert!(!host.options_save_allowed(&pause, &timers));
        assert!(host.options_save_projection(&pause, &timers).is_err());
        // The same Host offline admits the held save.
        host.options(&mut pause, &mut timers, false).unwrap();
        host.policy.scheduler.network_enabled = false;
        host.set_running(true);
        host.options(&mut pause, &mut timers, true).unwrap();
        assert!(host.options_save_allowed(&pause, &timers));
        assert!(
            host.options_save_projection(&pause, &timers)
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn scenario_prompt_preserves_callback_identity() {
        assert_eq!(
            script_request(
                &[
                    Value::Number(1898.),
                    Value::Number(1899.),
                    Value::Number(1.)
                ],
                false,
                true
            )
            .unwrap(),
            prompt_queue::Request {
                script: Some(prompt_queue::ScriptText {
                    title: None,
                    body: None,
                    format_value: 0,
                    timeout: true
                }),
                dialog: Some(openmt2001::human_dialog::Dialog {
                    title: 1898,
                    body: 1899,
                    buttons: [1707, 0],
                    button_count: 1,
                    context: 1,
                    context_written: true,
                    ..Default::default()
                }),
                card: None,
                title: 1898,
                body: 1899,
                dismissal_id: 1
            }
        );
        assert_eq!(
            script_request(&[Value::Number(1898.), Value::Number(1899.)], false, true)
                .unwrap()
                .dismissal_id,
            0
        );
        assert!(
            script_request(
                &[Value::Bytes(b"custom".to_vec()), Value::Number(1899.)],
                false,
                true
            )
            .is_ok()
        );
    }
}

#[cfg(test)]
mod literal_lua_bridge_tests {
    use super::*;
    #[test]
    fn real_lua_to_owned_hooks_to_request() {
        // Same protected adapter signatures as Bindings::register. No PE fixture.
        let mut vm = openmt2001::lua4::Runtime::new().unwrap();
        vm.register_coerced("CreatePrompt", 5, "ppnn").unwrap();
        vm.register_coerced("CreateMessage", 724, "ppnn").unwrap();
        let mut calls = Vec::new();
        vm.execute("synthetic prompts", b"CreatePrompt('Synthetic Notice','A test zone is available.'); CreatePrompt('12','body','-3.9','7'); CreateMessage('title',13.9); CreatePrompt(16.9,'mixed'); CreatePrompt(14,15,nil,{}); CreatePrompt('drop','buffers')", &mut |id,args| {
            calls.push((id,args.to_vec())); Ok(None)
        }).unwrap();
        // Hooks::command is the production owned argument-copy boundary.
        let mut hooks = openmt2001::session::Hooks::new();
        for (id, args) in calls {
            openmt2001::level_script::Hooks::command(
                &mut hooks,
                if id == 5 {
                    level_script::Command::Prompt
                } else {
                    level_script::Command::TutorialMessage
                },
                &args,
            )
            .unwrap();
        }
        drop(vm);
        let requests = hooks
            .commands
            .iter()
            .map(|(command, args)| {
                script_request(
                    args,
                    false,
                    matches!(command, level_script::Command::Prompt),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            requests[0].script.as_ref().unwrap().title.as_deref(),
            Some(b"Synthetic Notice".as_slice())
        );
        assert_eq!(requests[1].title, 12);
        assert_eq!(requests[1].dismissal_id, (-3i32) as u32);
        assert_eq!(requests[1].script.as_ref().unwrap().format_value, 7);
        assert_eq!(requests[2].body, 13);
        assert_eq!(requests[3].title, 16);
        assert_eq!(
            requests[3].script.as_ref().unwrap().body.as_deref(),
            Some(b"mixed".as_slice())
        );
        assert_eq!(requests[4].dismissal_id, 0);
        assert_eq!(requests[4].script.as_ref().unwrap().format_value, 0);
    }
}

#[cfg(test)]
mod camera_error_effect_tests {
    use super::*;
    #[test]
    fn completed_timer_effects_survive_nonfinite_current_eye_rejection() {
        let mut host = Host::new([1., 2., 3.]);
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        for task in &mut tasks {
            task[12..16].copy_from_slice(&7.5f32.to_le_bytes());
        }
        let observation = camera_bridge::Observation {
            raw_capture: None,
            current: camera_bridge::Pose {
                eye: [f32::NAN.to_bits(), 0, 0],
                target: [0; 3],
                up: [0, 1f32.to_bits(), 0],
            },
            strategic_writeback: None,
            finalization_fault: None,
            sampled: None,
            task_effects: vec![
                camera_bridge::TaskEffect::SetEnabled {
                    mask: 2,
                    enabled: false,
                },
                camera_bridge::TaskEffect::ClearElapsed,
            ],
        };
        assert!(
            host.complete_camera_central(&mut tasks, observation)
                .is_err()
        );
        for task in &tasks {
            let mask = u32::from_le_bytes(task[4..8].try_into().unwrap());
            assert_eq!(task[0], u8::from(mask & 2 == 0));
            assert_eq!(&task[12..16], &[0; 4]);
        }
        assert_eq!(host.policy.camera, [1., 2., 3.]);
    }
}

#[cfg(test)]
mod camera_status_feedback_tests {
    use super::*;
    #[test]
    fn sampled_status_argument_cannot_replace_bridged_current_eye() {
        let mut host = Host::new([1., 2., 3.]);
        host.observe_presentation_camera([4., 5., 6.]);
        assert_eq!(host.policy.camera, [4., 5., 6.]);
        let (worker, _inbox) = camera_bridge::channel(7);
        host.camera_bridge = Some(worker);
        host.observe_presentation_camera([40., 50., 60.]);
        assert_eq!(host.policy.camera, [4., 5., 6.]);
    }
}

#[cfg(test)]
mod camera_retirement_tests {
    use super::*;
    #[test]
    fn retirement_cannot_resume_and_does_not_clear_a_real_failure() {
        let mut host = Host::new([1., 2., 3.]);
        let mut pause = openmt2001::pause::State::default();
        let mut timers = openmt2001::timers::startup_tasks([0x5a; 20]);
        let (worker, inbox) = camera_bridge::channel(401);
        host.camera_bridge = Some(worker);
        host.set_running(true);
        host.options(&mut pause, &mut timers, true).unwrap();
        inbox.retire();
        assert!(host.stop_retired_camera());
        assert!(host.options(&mut pause, &mut timers, false).is_err());
        host.set_running(true);
        assert!(!host.running);
        assert!(host.failure.is_none());
        assert_eq!(host.policy.camera, [1., 2., 3.]);
        host.camera_error(camera_bridge::RequestError::Failed(
            "independent real failure".into(),
        ));
        host.camera_error(camera_bridge::RequestError::Retired);
        assert_eq!(host.failure.as_deref(), Some("independent real failure"));
    }

    #[test]
    fn completed_live_task_effects_commit_even_after_retirement() {
        let mut host = Host::new([1., 2., 3.]);
        let (worker, inbox) = camera_bridge::channel(402);
        host.camera_bridge = Some(worker);
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        for task in &mut tasks {
            task[12..16].copy_from_slice(&7.5f32.to_le_bytes());
        }
        inbox.retire();
        host.complete_camera_central(
            &mut tasks,
            camera_bridge::Observation {
                raw_capture: None,
                strategic_writeback: None,
                finalization_fault: None,
                current: camera_bridge::Pose {
                    eye: [4f32, 5., 6.].map(f32::to_bits),
                    target: [0; 3],
                    up: [0, 1f32.to_bits(), 0],
                },
                sampled: None,
                task_effects: vec![
                    camera_bridge::TaskEffect::ClearElapsed,
                    camera_bridge::TaskEffect::SetEnabled {
                        mask: 2,
                        enabled: false,
                    },
                ],
            },
        )
        .unwrap();
        assert_eq!(host.policy.camera, [4., 5., 6.]);
        for task in &tasks {
            assert_eq!(&task[12..16], &[0; 4]);
            if u32::from_le_bytes(task[4..8].try_into().unwrap()) & 2 != 0 {
                assert_eq!(task[0], 0);
            }
        }
        assert!(host.stop_retired_camera());
        assert!(host.failure.is_none());
    }
}

#[cfg(test)]
mod camera_finalization_fault_tests {
    use super::*;
    #[test]
    fn real_host_applies_completed_ack_effects_then_fails_before_projection_and_next_work() {
        let mut host = Host::new([1., 2., 3.]);
        let (worker, mut inbox) = camera_bridge::channel(801);
        host.camera_bridge = Some(worker);
        let ui = std::thread::spawn(move || {
            let pose = camera_bridge::Pose {
                eye: [4f32, 5., 6.].map(f32::to_bits),
                target: [0; 3],
                up: [0, 1f32.to_bits(), 0],
            };
            inbox
                .wait_service(std::time::Duration::from_secs(2), |operation| {
                    assert!(matches!(
                        operation,
                        camera_bridge::Operation::Install { .. }
                    ));
                    Ok(camera_bridge::Observation {
                        raw_capture: None,
                        current: pose,
                        sampled: None,
                        task_effects: vec![],
                        strategic_writeback: None,
                        finalization_fault: None,
                    })
                })
                .unwrap();
            let result = inbox.wait_service(std::time::Duration::from_secs(2), |operation| {
                assert!(matches!(
                    operation,
                    camera_bridge::Operation::CentralTail { .. }
                ));
                Ok(camera_bridge::Observation {
                    raw_capture: None,
                    current: pose,
                    sampled: None,
                    strategic_writeback: None,
                    task_effects: vec![
                        camera_bridge::TaskEffect::ClearElapsed,
                        camera_bridge::TaskEffect::SetEnabled {
                            mask: 2,
                            enabled: false,
                        },
                    ],
                    finalization_fault: Some("C late completed-boundary fault".into()),
                })
            });
            assert_eq!(result, Err("C late completed-boundary fault".into()));
            // A real failure remains Failed even if retirement races its ack.
            inbox.retire();
        });
        host.exchange_camera(camera_bridge::Operation::Install {
            property: None,
            capture: Box::new(openmt2001::camera::bank::Capture::from_records(
                [[0; 196]; 2],
            )),
            admission: camera_bridge::Admission::default(),
        })
        .unwrap()
        .unwrap();
        let completed = host
            .exchange_camera(camera_bridge::Operation::CentralTail {
                admission: camera_bridge::Admission::default(),
            })
            .unwrap()
            .unwrap();
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        for task in &mut tasks {
            task[12..16].copy_from_slice(&7.5f32.to_le_bytes());
        }
        let error = host
            .complete_camera_central(&mut tasks, completed)
            .unwrap_err();
        assert_eq!(error, "C late completed-boundary fault");
        assert_eq!(host.policy.camera, [1., 2., 3.]);
        for task in &tasks {
            assert_eq!(&task[12..16], &[0; 4]);
            if u32::from_le_bytes(task[4..8].try_into().unwrap()) & 2 != 0 {
                assert_eq!(task[0], 0);
            }
        }
        host.camera_error(camera_bridge::RequestError::Failed(error.clone()));
        assert_eq!(host.failure.as_deref(), Some(error.as_str()));
        assert!(!host.running);
        assert_eq!(
            host.exchange_camera(camera_bridge::Operation::CurrentPose),
            Err(camera_bridge::RequestError::Failed(error))
        );
        ui.join().unwrap();
    }
}

#[cfg(test)]
#[path = "card_account_feedback_test.rs"]
mod card_account_feedback_test;

#[cfg(test)]
#[path = "live_host/final_statistics_tests.rs"]
mod final_statistics_tests;

#[cfg(test)]
#[path = "live_host/ai_warning_tests.rs"]
mod ai_warning_tests;

#[cfg(test)]
#[path = "account_posting_tests.rs"]
mod account_posting_tests;

#[cfg(test)]
#[path = "live_host/modal_tests.rs"]
mod modal_tests;

#[cfg(test)]
#[path = "live_host/options_quit_tests.rs"]
mod options_quit_tests;

#[cfg(test)]
#[path = "live_host/prompt_dismiss_tests.rs"]
mod prompt_dismiss_tests;

#[cfg(test)]
#[path = "../../account_posting_test_support.rs"]
pub(super) mod account_posting_test_support;

#[path = "live_host/interface_controls.rs"]
mod interface_controls;
#[path = "live_host/navigator_input.rs"]
pub mod navigator_input;
#[cfg(test)]
#[path = "live_host/picked3d_tests.rs"]
mod picked3d_tests;

#[cfg(test)]
#[path = "live_host/restored_card_tests.rs"]
mod restored_card_tests;

#[cfg(test)]
#[path = "live_host/removal_footprint_tests.rs"]
mod removal_footprint_tests;

#[cfg(any(test, feature = "test-support"))]
impl Status {
    pub fn routing_test_fixture() -> Self {
        Self {
            hover_colour: Default::default(),
            end_presentation: Default::default(),
            direct_end_pending: Default::default(),
            autosave: Default::default(),
            connection_lost: None,
            session_lost_notice: None,
            is_spectating: false,
            connected_host_lost: false,
            reconnect_credentials: None,
            time_display: Default::default(),
            cash_arrow: Default::default(),
            window_texture: Default::default(),
            pulse_lights: openmt2001::pulse_lights::PulseLights::from_bytes(&[0; 96]).unwrap(),
            chimney_smoke: openmt2001::chimney_smoke::Smoke::new(1, &[]),
            demolition_points: Default::default(),
            demolished_buildings: Default::default(),
            traded_buildings: Default::default(),
            stats: Default::default(),
            comparison: Default::default(),
            chat: Default::default(),
            market_share: Default::default(),
            result_request: Default::default(),
            result_notice: Default::default(),
            result_review: Default::default(),
            player_panels: Default::default(),
            financial: Default::default(),
            business_owner: Default::default(),
            current_player_active: Default::default(),
            city_people_rows: Default::default(),
            tutorial_controls: Default::default(),
            source_picking: Default::default(),
            tutorial_arrows: Default::default(),
            tutorial_message: Default::default(),
            prompt_closes: Default::default(),
            tutorial_enabled_controls: Default::default(),
            tutorial_interaction: Default::default(),
            tutorial_camera_events: Default::default(),
            tutorial_build_type: Default::default(),
            tutorial_build_use: Default::default(),
            tutorial_completed: Default::default(),
            tutorial_session: Default::default(),
            event_list_visible: Default::default(),
            event_list_settled: Default::default(),
            card: Default::default(),
            card_entry: Default::default(),
            card_visual: Default::default(),
            day_night_flags: Default::default(),
            notices: Default::default(),
            auction: Default::default(),
            running: Default::default(),
            speed: Default::default(),
            network_enabled: Default::default(),
            synchronization: Default::default(),
            script_paused: Default::default(),
            interface_input_enabled: true,
            input_suppressed: false,
            pause_banner: Default::default(),
            ticks: Default::default(),
            interface_ticks: Default::default(),
            prompt_updates: Default::default(),
            prompt_state: Default::default(),
            year: Default::default(),
            hour: Default::default(),
            hour_fraction: Default::default(),
            failure: Default::default(),
            ai_warning_count: Default::default(),
            last_ai_warning: Default::default(),
            pending_presentation: Default::default(),
            prompts: Default::default(),
            auction_seconds: Default::default(),
            auction_notice: Default::default(),
            auction_locked_categories: Default::default(),
        }
    }
}

/// 0x465490 / 0x464cca retire the connected menu hold when the room takes or
/// restores UI ownership. No local pause reason is owned by a connected Options
/// screen (0x49e860).
fn dismiss_network_auction_options(network: bool, options_resume: &mut Option<bool>) {
    if network {
        *options_resume = None;
    }
}

#[cfg(test)]
#[path = "live_host/navigator_tutorial_tests.rs"]
mod navigator_tutorial_tests;
#[cfg(test)]
#[path = "live_host/room_prompt_tests.rs"]
mod room_prompt_tests;

#[cfg(test)]
mod turbo_speed_host_tests {
    use super::*;

    #[test]
    fn host_step_speed_control_respects_pause_turbo_opt_in_and_network_cap() {
        let mut host = Host::new([0.; 3]);
        let mut pause = openmt2001::pause::State::default();

        // Standard opt-in OFF: caps at 4x.
        for expected in [2, 4, 4] {
            host.step_speed_control(&pause, turbo_speed::Action::Faster, false);
            assert_eq!(host.policy.scheduler.iterations, expected);
        }
        host.step_speed_control(&pause, turbo_speed::Action::CycleTurbo, false);
        assert_eq!(host.policy.scheduler.iterations, 4);

        // Opt-in ON: steps up to 8x and 16x.
        host.step_speed_control(&pause, turbo_speed::Action::Faster, true);
        assert_eq!(host.policy.scheduler.iterations, 8);
        host.step_speed_control(&pause, turbo_speed::Action::Faster, true);
        assert_eq!(host.policy.scheduler.iterations, 16);

        // Player pause blocks speed changes except ClampStandard.
        pause.bytes[3] = 1;
        host.step_speed_control(&pause, turbo_speed::Action::Slower, true);
        assert_eq!(host.policy.scheduler.iterations, 16);
        host.step_speed_control(&pause, turbo_speed::Action::ClampStandard, false);
        assert_eq!(host.policy.scheduler.iterations, 4);
        pause.bytes[3] = 0;

        // Connected multiplayer caps any speed above 4x immediately.
        host.step_speed_control(&pause, turbo_speed::Action::CycleTurbo, true);
        assert_eq!(host.policy.scheduler.iterations, 8);
        host.policy.scheduler.network_enabled = true;
        host.step_speed_control(&pause, turbo_speed::Action::Faster, true);
        assert_eq!(host.policy.scheduler.iterations, 4);
    }
}
