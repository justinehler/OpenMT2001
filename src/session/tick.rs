//! Retained single-player dispatch. Unbound host/system work is returned
//! synchronously, so callers must handle it or stop with an explicit error.
use super::{CommandAssets, Session};
use crate::{
    business_binding, economy, hourly,
    level_runtime::{CalendarEvent, HourlyContext},
    level_startup, live_commands, scheduler,
};

/// Level events can synchronously enter auction commands that also use the
/// roster, so borrow it only for the duration of each AI callback.
struct AiEvents<'a, 'b> {
    roster: &'a std::cell::RefCell<&'b mut level_startup::Roster>,
    city: &'a std::cell::RefCell<&'b mut level_startup::City>,
    hour: i32,
    image: &'a crate::pe::PeImage<'a>,
}
impl crate::script_events::Host for AiEvents<'_, '_> {
    fn admit_pending(&mut self, events: &mut crate::script_events::Events) {
        self.roster.borrow_mut().scripts.admit_pending(events);
    }
    fn invoke(
        &mut self,
        event: crate::script_events::Event,
        events: &mut crate::script_events::Events,
    ) -> Result<Option<f64>, String> {
        let mut roster = self.roster.borrow_mut();
        let mut city = self.city.borrow_mut();
        roster.publish_accounts(&city)?;
        let result = {
            let level_startup::Roster {
                scripts,
                profiles,
                manager,
                ai_ownership,
                ..
            } = &mut **roster;
            let city = &mut **city;
            let mut planner = crate::ai_script::planning::World {
                image: self.image,
                parameters: city.building_parameters,
                categories: &city.categories,
                buildings: &city.buildings,
                catalog: &city.catalog.info,
                products: &city.catalog.products,
                commodities: &city.commodities.rows,
                residents: &city.ledgers.residents,
                components: &mut city.construction_components,
                hour: self.hour,
                mode: city.objective.kind as u32,
                allowance: self
                    .image
                    .game_data()?
                    .get(crate::game_data::economy::CONSTRUCTION_ALLOWANCE)
                    .map_err(|e| e.to_string())?
                    .amount,
                discount: self
                    .image
                    .game_data()?
                    .get(crate::game_data::economy::CONSTRUCTION_ALLOWANCE)
                    .map_err(|e| e.to_string())?
                    .discount,
                affordability_override: false,
            };
            let mut context = crate::ai_script::selection::World {
                planner: Some(&mut planner),
                catalog: &city.catalog.info,
                products: &city.catalog.products,
                ownership: &*ai_ownership,
                buildings: &city.buildings,
                businesses: &mut city.ledgers.businesses,
            };
            scripts
                .event_host_in(
                    profiles,
                    &mut manager.players,
                    self.hour,
                    Some(&mut context),
                )
                .invoke(event, events)
        };
        roster.collect_accounts(&mut city)?;
        let result = result?;
        let level_startup::Roster {
            scripts, manager, ..
        } = &mut **roster;
        for player in &mut manager.players {
            scripts.apply_twiddle_thumbs(player)?;
        }
        Ok(result)
    }
    fn release(&mut self, reference: u32) -> Result<(), String> {
        self.roster
            .borrow_mut()
            .scripts
            .runtime()
            .release_reference(reference)
    }
}

fn command_modal_speed(event: &live_commands::Event, scheduler: &mut scheduler::Controls) {
    if matches!(
        event,
        live_commands::Event::Outcome(crate::outcome_notice::Call::Show)
            | live_commands::Event::EventCardNotice(crate::event_cards::effects::Notice {
                enabled: true,
                ..
            })
    ) {
        // AI card-use notices enter the same modal as scenario prompts
        // (0x41c88f -> 0x43be20 -> 0x429b50 -> 0x481910).
        scheduler.modal_activated();
    }
}

/// 0x450490 for an evaluator's status or removal. A single-player game
/// queues it for Total+25 here; a connected game collects it for
/// `commit_outcomes`, once the evaluator has returned its borrows.
fn outcome(
    connected: bool,
    queue: &mut live_commands::Queue,
    outcomes: &mut Vec<live_commands::Command>,
    command: live_commands::Command,
    tick: u32,
) -> Result<(), String> {
    if connected {
        outcomes.push(command);
        return Ok(());
    }
    queue.submit(command, tick, true, |_| {
        Err("outcome delay wrapped into immediate dispatch".into())
    })
}
/// The authority commits an evaluator's statuses and removals in the order it
/// sent them, at Total+25 (0x451720), applies them locally and broadcasts
/// them, so every peer applies them at the same tick. Only the authority
/// evaluates (0x4896e0, 0x4895b0 and 0x4899e0 test the network flags), so a
/// client has none; the adapter refuses one from a client.
fn commit_outcomes(
    connection: Option<&mut crate::network::SessionLink>,
    outcomes: Vec<live_commands::Command>,
    queue: &mut live_commands::Queue,
    buildings: &[[u8; 0x394]],
    businesses: &[[u8; 0x220]],
    categories: &mut [[u8; 0x17c]; 52],
    tick: u32,
) -> Result<(), String> {
    let Some(connection) = connection else {
        return Ok(());
    };
    for command in outcomes {
        let targets = crate::network::commands::Targets::new(buildings, businesses, categories);
        connection.commands.submit(
            &connection.worker,
            command,
            queue,
            categories,
            targets,
            tick,
        )?;
    }
    Ok(())
}

mod connected_end;
use connected_end::elimination_end;
pub use connected_end::end_connected;

/// Finish the ordered role handoff before the Session reactivates its AI.
pub(crate) fn promote_connection(
    connection: &mut crate::network::SessionLink,
    pause: &mut crate::pause::State,
    timers: &mut [crate::timers::Task],
) -> Result<(), String> {
    while let Some(ingress) = connection.worker.poll_synchronization() {
        connection.synchronization.receive(
            connection.worker.gameplay_owner(),
            ingress,
            pause,
            timers,
        )?;
    }
    connection.commands.promote();
    connection.synchronization.promote();
    connection
        .worker
        .set_authority(connection.binding, connection.commands.authority_peer())?;
    pause.unpause(1, |change, _| {
        change.apply(timers);
        Ok(())
    })?;
    Ok(())
}

pub struct Policy {
    pub scheduler: scheduler::Controls,
    pub calendar: crate::clock::Controls,
    pub hourly: hourly::Controls,
    pub camera: [f32; 3],
    pub distance_disabled: bool,
    pub notifications: bool,
    pub effect_model: u32,
    /// Explicit policy for original uninitialized inactive market-share locals.
    pub market_share_prior: [f32; 6],
    pub player_message_prior: [u8; 48],
    /// Original auction bidder panel565b9c+858, toggled by414a31. This is
    /// independent of card/modal visibility and remainsfalse until its control is bound.
    pub ai_event_gate: bool,
}

/// Both dispatchers refer to the original retained cue at 0x822964. Preserve
/// stores made before a failed hourly boundary, just like other live controls.
pub fn advance_scheduled_hour(
    scheduler: &mut scheduler::Controls,
    context: &mut HourlyContext<'_>,
    advance: impl FnOnce(&mut scheduler::Controls, &mut HourlyContext<'_>) -> Result<(), String>,
) -> Result<(), String> {
    context.hourly.before_six_sound = scheduler.before_six_sound;
    let result = advance(scheduler, context);
    scheduler.before_six_sound = context.hourly.before_six_sound;
    result
}
#[derive(Debug)]
pub enum Event<'a> {
    ScriptCommands(&'a [(crate::level_script::Command, Vec<crate::lua4::Value>)]),
    Tick(scheduler::Event),
    Calendar(CalendarEvent),
    AccountPosted(economy::AccountPosting),
    Autosave(&'a mut dyn crate::session_save::AutosaveRequest),
    Command(live_commands::Event),
    Pending(live_commands::PendingCall, Option<&'a mut [u8; 0x394]>),
    Player(crate::player_tick::Event),
    TransportSound(crate::traffic::RouteSound),
    EraMusic {
        era: u32,
        repeat: bool,
    },
    TransportEnvironment {
        call: crate::traffic::scene::EnvironmentCall,
        position: [f32; 3],
    },
    MarketShare(crate::player_share::Call),
    HumanDialog {
        call: crate::human_messages::Call,
        name: Option<[u8; 96]>,
    },
    Ai(crate::ai_runtime::Call),
    Script {
        name: String,
        argument: i32,
        commands: &'a [(crate::level_script::Command, Vec<crate::lua4::Value>)],
    },
}

/// Message batches one network pass routes before it yields to the frame, so a
/// peer that never stops sending cannot hold the pass.
const MESSAGE_BATCHES: usize = 16;

impl Session<'_> {
    /// Poll clients and transport failures before the host's pause/timer gate,
    /// and route the player messages received. Their presentation effects go to
    /// `boundary`.
    pub fn pump_connected_commands(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        policy: &mut Policy,
        mut boundary: impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
    ) -> Result<(), String> {
        self.poll_connected_commands(image, policy, false, &mut boundary)
    }
    /// 0x4e2740: network maintenance empties the receive queue, routing each
    /// player message, whether or not logic is paused.
    fn poll_connected_commands(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        policy: &mut Policy,
        maintenance: bool,
        boundary: &mut impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
    ) -> Result<(), String> {
        let Some(connection) = &mut self.connected else {
            return Ok(());
        };
        // The ended transport has nothing left to admit; the frontend returns
        // this client's city to the menu (see `connected_host_lost`).
        if connection.worker.host_lost() {
            return Ok(());
        }
        let tick = self.world.clock.timing[0];
        for _ in 0..MESSAGE_BATCHES {
            let Some(connection) = &mut self.connected else {
                return Ok(());
            };
            let mut targets = crate::network::commands::Targets::new(
                &self.world.city.buildings,
                &self.world.city.ledgers.businesses,
                &self.world.city.categories,
            );
            // Where the authority admits remote requests and their amounts.
            targets.quotes = Some(crate::network::commands::Quotes::new(
                image,
                &self.world.city.building_parameters,
                &self.world.city.catalog,
                &self.world.city.commodities,
                &self.world.city.categories,
                self.world.city.definitions.reset_values(),
            )?);
            connection.commands.poll(
                &connection.worker,
                tick,
                &mut self.live_commands,
                &mut self.world.city.categories,
                targets,
                &mut self.world.city.pause,
                &mut self.hooks.timers,
                maintenance,
            )?;
            if connection.commands.take_promotion() {
                self.promote_connected(image)?;
                // Schedule the departures retained by Promoted in the new role,
                // before issuing a grant. A later Lost notification is
                // idempotent.
                return self.poll_connected_commands(image, policy, maintenance, boundary);
            }
            let more = connection.commands.player_message_batch_full();
            if self.scripts.runtime.session_ended() || connection.commands.publication_blocked() {
                break;
            }
            self.receive_connected_messages(image, policy.player_message_prior, boundary)?;
            if !more {
                break;
            }
        }
        let Some(connection) = &mut self.connected else {
            return Ok(());
        };
        connection.commands.release_dropped(
            &mut self.world.city.buildings,
            &self.world.city.ledgers.businesses,
        );
        connection.commands.remove_departed(
            &connection.worker,
            &self.roster.manager.players,
            &mut self.live_commands,
            &mut self.world.city.categories,
            tick,
        )?;
        policy.scheduler.network_enabled = true;
        policy.scheduler.network_override = connection.commands.is_host();
        connection.commands.configure_hourly(&mut policy.hourly);
        policy.scheduler.deadline = connection.commands.deadline();
        Ok(())
    }
    /// 0x451ba0: finish admitting the old authority's barrier frames as a
    /// client, then switch authority, release the ceiling and rebuild active AI.
    pub fn promote_connected(&mut self, image: &crate::pe::PeImage<'_>) -> Result<(), String> {
        let connection = self
            .connected
            .as_mut()
            .ok_or("Promotion without a connection")?;
        promote_connection(
            connection,
            &mut self.world.city.pause,
            &mut self.hooks.timers,
        )?;
        // Requests already sent to the old authority stay lost; their local
        // pending flags are retained, matching the original.
        self.reactivate_computer_players(image, false)
    }
    /// Result and Options quit share 0x4ba1d0's roster-dependent network
    /// settlement. Elimination uses only local end (0x48ca40 -> 0x4e1db0).
    pub fn end_connected(&mut self, policy: &mut Policy) -> Result<(), String> {
        end_connected(
            &mut self.connected,
            &self.roster.manager.players,
            self.network_command_timer,
            &mut self.hooks.timers,
            &mut policy.scheduler,
            &mut policy.hourly,
        )
    }
    /// A client whose host left can still simulate the ticks it was granted,
    /// applying the commits it already admitted. Only once it reaches that
    /// ceiling is it stranded. A host that lost its session, or any peer
    /// explicitly dropped/stalled/replaced, stops immediately rather than
    /// playing out stale ticks alone.
    pub fn connected_host_lost_at_ceiling(&self) -> bool {
        self.connected.as_ref().is_some_and(|connection| {
            connection.worker.host_lost()
                && (connection.commands.is_host()
                    || connection.worker.session_lost().is_some()
                    || self.world.clock.timing[0] >= connection.commands.deadline())
        })
    }
    /// A connected client's authority connection ended (0x4e2740 self/host
    /// cancellation): its city must stop and return to the menu.
    pub fn connected_host_lost(&self) -> bool {
        self.connected
            .as_ref()
            .is_some_and(|connection| connection.worker.host_lost())
    }
    /// Retained group-0 callback 0x450410. Read human activity from the live
    /// manager on each pass; AI and eliminated rows never hold the barrier.
    pub fn pump_connected_synchronization(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        policy: &mut Policy,
        mut boundary: impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
    ) -> Result<bool, String> {
        self.poll_connected_commands(image, policy, true, &mut boundary)?;
        let Some(connection) = self.connected.as_mut().filter(|c| !c.worker.host_lost()) else {
            return Ok(false);
        };
        let active = crate::network::synchronization::active_humans(&self.roster.manager.players);
        connection.synchronization.pump(
            &connection.worker,
            active,
            &mut self.world.city.pause,
            &mut self.hooks.timers,
        )
    }
    /// One original4ba580 interface tick, independent of25Hz logic dispatch.
    /// The caller must drive its registered50Hz task; paused logic alone does
    /// not suppress interface dispatch. Only retained8b22d8 gates the countdown.
    pub fn advance_interface_tick(
        &mut self,
        iterations: u32,
        suppressed: bool,
        mut call: impl FnMut(
            crate::ai_messages::offers::auction::announcement::Call,
        ) -> Result<u32, String>,
    ) -> Result<(), String> {
        let exists = self.world.city.auction.controller.reference != 0;
        let paused = self.world.city.pause.bytes[8] != 0;
        if suppressed || self.world.city.pause.bytes[3] as i8 > 0 {
            return Ok(());
        }
        for _ in 0..iterations {
            if self.world.city.auction.presentation.visible {
                crate::ai_messages::offers::auction::announcement::advance(
                    &mut self.world.city.auction.presentation,
                    exists,
                    paused,
                    |event, _| call(event),
                )?;
            }
        }
        Ok(())
    }
    /// Original44f0b0 render pass over aircraft, trains and effects, separate
    /// from logic ticks. Aircraft frames are `global tick - start` (44e000),
    /// and the global tick 822d40 runs in every scheduler mode (481680), so
    /// aircraft keep flying through auctions. Nothing here moves with the
    /// render rate: trains and ships step only in the logic pass44ec50, and
    /// no transport pose is interpolated between ticks (44de30, 44e5e0).
    /// The harbour crane pass44e8c0 follows later in the same4b3870 frame.
    pub fn advance_transport_frame(
        &mut self,
        mut submit: impl FnMut(&mut [u8; 284]) -> Result<(), String>,
    ) -> Result<(), String> {
        self.transport.advance_frame(
            self.world.clock.timing[0],
            &self.transport_models,
            self.policy.auxiliary_prior_bytes,
            &mut submit,
        )?;
        self.transport.crane_frame(
            &self.transport_models,
            self.policy.auxiliary_prior_bytes,
            submit,
        )
    }
    /// Original44d340 road pose pass for one rendered frame. Poses are drawn at
    /// `stored distance + factor * speed`, with the factor taken from the logic
    /// timer's current progress, so cars move smoothly between logic ticks.
    /// Only the auxiliary poses change; vehicle records are never advanced.
    pub fn project_road_traffic(&mut self) -> Result<(), String> {
        let factor = crate::timers::logic_progress(&self.hooks.timers).unwrap_or(0.);
        self.road_traffic
            .project(&mut self.world.road_network, factor)
    }
    /// Apply an original script event (including prompt dismissal) to the same
    /// paused or running session, restoring retained geometry even on failure.
    pub fn dispatch_session_event(
        &mut self,
        name: &str,
        argument: i32,
        assets: &CommandAssets<'_, '_>,
        _notifications: bool,
    ) -> Result<(), String> {
        if self.scripts.runtime.session_ended() {
            return Ok(());
        }
        let closes_script = name == "InterfacePromptDismiss"
            && self
                .hooks
                .script_prompt()
                .is_some_and(|r| r.dismissal_id == argument as u32);
        let procedural = std::cell::RefCell::new(crate::map_script::procedural::Context {
            random: &mut self.procedural_random_state,
            selected: &mut self.building_selection,
        });
        let script_random = std::cell::RefCell::new(&mut self.script_random_state);
        let mut context = self.world.script_context(
            assets.image,
            &self.resident_models,
            level_startup::HostContext {
                precision: crate::x87::Precision::Pc64,
                accounting_enabled: true,
                difficulty: self.difficulty as i32,
                notifications: self.world.city.ai_demand.ready != 0,
                auxiliary_template: self.policy.auxiliary_prior_bytes,
                category_base: 0x617628,
                building_base: 0x591318,
            },
        )?;
        context.script_random = Some(&script_random);
        context.procedural = Some(&procedural);
        let mut geometry = crate::building_geometry::BuildingGeometry::new(
            assets.board,
            assets.file,
            std::mem::take(&mut self.models),
        );
        let result = {
            let players: Vec<_> = self
                .roster
                .manager
                .players
                .iter()
                .map(|p| {
                    Some(business_binding::Player {
                        identity: p.reference,
                        kind: u32::from_le_bytes(p.bytes[0x154..0x158].try_into().unwrap()),
                    })
                })
                .collect();
            self.scripts.dispatch_catch_event(
                (name, argument),
                &mut self
                    .world
                    .script_state(&players)
                    .with_current_player(self.roster.status.current_player),
                &context,
                &mut geometry,
                &mut self.hooks,
            )
        };
        self.models = std::mem::take(geometry.registrar_mut());
        if self.scripts.runtime.session_ended() {
            return Ok(());
        }
        let refreshed = self
            .population
            .refresh_city(&self.world.city, assets.board)
            .and_then(|()| {
                self.population.refresh_bindings_if_changed(
                    &self.world.city,
                    &self.resident_models,
                    &self.people,
                )
            });
        if closes_script {
            self.hooks.close_script_prompt(false);
        }
        if self.scripts.runtime.session_ended() {
            Ok(())
        } else {
            result.and(refreshed)
        }
    }
    /// Run the original normal logic ordering over the retained session. Host
    /// effects are synchronous; a failing boundary preserves preceding stores.
    /// A script pause stops future calls, including delayed command draining.
    pub fn advance_session(
        &mut self,
        assets: &CommandAssets<'_, '_>,
        policy: &mut Policy,
        boundary: impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
    ) -> Result<(), String> {
        self.advance_session_with_animations(assets, policy, || Ok(()), boundary)
    }
    pub fn advance_session_with_animations(
        &mut self,
        assets: &CommandAssets<'_, '_>,
        policy: &mut Policy,
        animations: impl FnMut() -> Result<(), String>,
        mut boundary: impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
    ) -> Result<(), String> {
        self.pump_connected_commands(assets.image, policy, &mut boundary)?;
        if self.scripts.runtime.session_ended()
            || self
                .connected
                .as_ref()
                .is_some_and(|c| c.commands.publication_blocked())
        {
            return Ok(());
        }
        // In a connected game a player message for another peer leaves through
        // the transport (0x450490/0x4e2590) once this batch's simulation ends.
        let outbox = std::cell::RefCell::new(Vec::new());
        let carried = self.connected.is_some();
        let mut boundary = |event: Event<'_>, clock: &crate::clock::Clock| {
            dispatch_boundary_event(carried, &outbox, event, clock, &mut boundary)
        };
        //481718..481736 keeps the level script countdown active in auction
        //mode when the retained selected level object's+85c byte is nonzero.
        policy.scheduler.alternate_script_active = self.tutorial_state != 0;
        if self
            .connected
            .as_ref()
            .is_some_and(|c| c.commands.late_notice.is_waiting())
        {
            return Ok(());
        }
        let mut received = self
            .connected
            .as_mut()
            .and_then(|c| c.commands.take_late_ready());
        let resume_receive = received.is_some();
        if self.world.pause.has_reason() && !resume_receive {
            return Ok(());
        }
        let image = assets.image;
        let board = assets.board;
        let messages = std::cell::RefCell::new(crate::player_messages::Context {
            arena: crate::player_messages::Arena {
                next: self.allocation_next,
            },
            current_player: self.roster.status.current_player,
            network: [
                policy.scheduler.network_enabled,
                policy.scheduler.network_override,
            ],
            prior: policy.player_message_prior,
        });
        let procedural = std::cell::RefCell::new(crate::map_script::procedural::Context {
            random: &mut self.procedural_random_state,
            selected: &mut self.building_selection,
        });
        let script_random = std::cell::RefCell::new(&mut self.script_random_state);
        let mut script_context = self.world.script_context(
            image,
            &self.resident_models,
            level_startup::HostContext {
                precision: crate::x87::Precision::Pc64,
                accounting_enabled: true,
                difficulty: self.difficulty as i32,
                notifications: self.world.city.ai_demand.ready != 0,
                auxiliary_template: self.policy.auxiliary_prior_bytes,
                category_base: 0x617628,
                building_base: 0x591318,
            },
        )?;
        script_context.script_random = Some(&script_random);
        script_context.procedural = Some(&procedural);
        let mut geometry = crate::building_geometry::BuildingGeometry::new(
            board,
            assets.file,
            std::mem::take(&mut self.models),
        );
        let mut utilities =
            std::mem::replace(&mut self.hooks.utilities, economy::Utilities::new([0; 4]));
        let requested_iterations = policy.scheduler.iterations;
        let admitted_iterations = if self.connected.is_some() {
            requested_iterations.min(
                policy
                    .scheduler
                    .deadline
                    .saturating_sub(self.world.clock.timing[0]),
            )
        } else {
            requested_iterations
        };
        policy.scheduler.iterations = admitted_iterations;
        let result = (|| {
            // 47f660 tests the network flag 93bbb9 at the rollover itself, so
            // a connected game never writes an autosave, for host or client,
            // whatever calendar controls the caller left behind.
            let mut calendar = policy.calendar;
            calendar.autosave_disabled |= policy.scheduler.network_enabled
                || self.connected.is_some()
                || self.world.city.result_notice;
            let mut context = HourlyContext {
                board,
                calendar,
                hourly: policy.hourly,
                utilities: &mut utilities,
            };
            let routes = crate::traffic::road::routes::RoadRoutes::from_bytes(
                &self.road_routes,
                self.world.road_network.road_segment_count as u32,
            )?;
            let mut dispatch = crate::level_runtime::Dispatch {
                population: &mut self.population,
                roads: &mut self.road_traffic,
                routes: &routes,
                models: &mut self.vehicle_models,
                camera: policy.camera,
                distance_disabled: policy.distance_disabled,
            };
            #[rustfmt::skip]
            let mut dispatch_command = |event, clock: &mut crate::clock::Clock, city: &mut level_startup::City,
                scheduler: &mut scheduler::Controls,
                dispatch: &mut crate::level_runtime::Dispatch<'_, crate::traffic::road::models::Models<'_>>| {
                    if self.scripts.runtime.session_ended() {
                        return Err("Game.End retired the current simulation batch".into());
                    }
                    let event = match event {
                        crate::level_runtime::Event::AccountPosted(posting) => {
                            boundary(Event::AccountPosted(posting), clock)?;
                            return Ok(0);
                        }
                        crate::level_runtime::Event::Scheduled(event) => event,
                    };
                    // Original4ed6f0 is mov al,1;ret.4ed6e0 selects PC64;
                    // our shared numeric routines model that precision explicitly.
                    if matches!(event, scheduler::Event::Helper(0x4ed6f0 | 0x4ed6e0)) {
                        return Ok(u32::from(matches!(event, scheduler::Event::Helper(0x4ed6f0))));
                    }
                    // Scheduler emits this after incrementing Total, before
                    // command draining, resident movement or any world mutation.
                    if matches!(event, scheduler::Event::Helper(0x481340)) {
                        if let Some(connection) = &mut self.connected {
                            connection.synchronization.capture(&connection.worker, clock.timing[0], city, dispatch.roads, &self.roster.manager.players)?;
                        }
                        return Ok(0);
                    }
                    if let Some(connection) = &mut self.connected
                        && connection.commands.reach_ceiling(&connection.worker, event, clock.timing[0], scheduler, &mut city.pause, &mut self.hooks.timers)?
                    {
                        return Ok(0);
                    }
                    match event {
                        scheduler::Event::Helper(0x4eb5b0) => {
                            self.demolition_effects.advance(image)?;
                            self.demolition_points=self.demolition_effects.points(image)?;
                        }
                        scheduler::Event::AdvanceHour => {
                            advance_scheduled_hour(scheduler, &mut context, |scheduler, context|
                            dispatch.population.advance_hour(
                                clock,
                                city,
                                context,
                                |event, clock, city, population, context| {
                                    match event {
                                        CalendarEvent::AccountPosted(posting) => {
                                            boundary(Event::AccountPosted(posting), clock)?;
                                        }
                                        //48dbf0 returns the retained level object's+85c byte.
                                        CalendarEvent::Hourly(hourly::Event::Query) | CalendarEvent::Clock(crate::clock::Event::RolloverQuery) => {
                                            return Ok(self.tutorial_state != 0);
                                        }
                                        CalendarEvent::Clock(crate::clock::Event::Era(requested)) => {
                                            crate::era::advance(requested as i32,clock,|call,clock|{
                                                match call {
                                                    crate::era::Call::Parameters(year)=>{
                                                        let index=year.wrapping_sub(1930)/10;
                                                        // All eight original era files contain only TexturePrestigeRanking
                                                        // and begin with RESET; these are their native-verified parsed banks.
                                                        // 4bc860 returns without changing the lists for absent later files.
                                                        self.building_styles=self.era_styles[crate::building_styles::bank(index as u32)].clone();
                                                    },
                                                    crate::era::Call::Music{era,repeat}=>{boundary(Event::EraMusic{era,repeat},clock)?;},
                                                    crate::era::Call::Script{introduction,delay,argument}=>{
                                                        let events=image.game_data()?.get(crate::game_data::scripts::ERA_INTRODUCTIONS).map_err(|e|e.to_string())?;
                                                        let name=events.names[introduction].as_str();
                                                        script_context.update_clock(clock);
                                                        let players:Vec<_>=self.roster.manager.players.iter().map(|p|Some(business_binding::Player{identity:p.reference,kind:u32::from_le_bytes(p.bytes[0x154..0x158].try_into().unwrap())})).collect();
                                                        std::mem::swap(context.utilities,&mut self.hooks.utilities);
                                                        let first=self.hooks.commands.len();
                                                        let result=self.scripts.trigger_event((name,delay,argument),&mut city.script_state(clock, &players).with_current_player(self.roster.status.current_player),&script_context,&mut geometry,&mut self.hooks);
                                                        std::mem::swap(context.utilities,&mut self.hooks.utilities); script_context.update_clock(clock); result?;
                                                        population.refresh_bindings_if_changed(city,&self.resident_models,&self.people)?;
                                                        boundary(Event::Script{name:name.to_owned(),argument,commands:&self.hooks.commands[first..]},clock)?;
                                                    },
                                                }Ok(())
                                            })?;
                                        }
                                        CalendarEvent::Clock(crate::clock::Event::Autosave) => {
                                            if city.result_notice { return Ok(false); }
                                            let projection=crate::session_save::SaveProjection {
                                                script_camera: self.hooks.headless_script_camera(),
                                                live_commands: &self.live_commands,
                                                city,
                                                clock,
                                                utilities: context.utilities,
                                                frequency: &self.hooks.frequency,
                                                timers: &self.hooks.timers,
                                                script_runtime: &mut self.scripts.runtime,
                                                script_events: &self.scripts.events,
                                                roster: &mut self.roster,
                                                population,
                                                road_traffic: dispatch.roads,
                                                transport: &self.transport,
                                                catalog: &self.catalog,
                                                campaign_profile: &self.campaign_profile,
                                                skirmish_map: &self.skirmish_map,
                                                saved_player_metadata: &self.saved_player_metadata,
                                                history: &self.history,
                                                random_registry: &self.random_registry,
                                                event_cards: &self.event_cards,
                                                pulse_lights: &self.pulse_lights,
                                                demolition_effects: &self.demolition_effects,
                                                policy: &self.policy,
                                                session_option_word: self.session_option_word,
                                                difficulty: self.difficulty,
                                                tutorial_state: self.tutorial_state,
                                                result_present: self.result_presentation.is_some(),
                                                script_random_state: **script_random.borrow(),
                                                procedural_random_state: *procedural.borrow().random,
                                                credit_random_state: self.credit_random_state,
                                                particle_random_state: self.particle_random_state,
                                                allocation_next: messages.borrow().arena.next,
                                                static_rng_tail_next: self.static_rng_tail_next,
                                                build_random_state: self.build_random_state,
                                                building_selection: *procedural.borrow().selected,
                                            };
                                            let mut request=crate::session_save::SaveRequest {projection:Some(projection),image};
                                            boundary(Event::Autosave(&mut request),clock)?;
                                        }
                                        CalendarEvent::Clock(crate::clock::Event::Rollover) => {
                                            crate::ai_daily::midnight(city.ai_demand.ready,&mut self.roster.manager.players,&mut self.roster.ai_ownership)?;
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Script {
                                            name,
                                            argument,
                                        }) => {
                                            let data = image.game_data()?;
                                            let Ok(callbacks) = data.get(crate::game_data::ai::SCRIPT_CALLBACKS) else { return Ok(false); };
                                            let name = callbacks.name(name);
                                            script_context.update_clock(clock);
                                            let players: Vec<_> = self
                                                .roster
                                                .manager
                                                .players
                                                .iter()
                                                .map(|p| {
                                                    Some(business_binding::Player {
                                                        identity: p.reference,
                                                        kind: u32::from_le_bytes(
                                                            p.bytes[0x154..0x158]
                                                                .try_into()
                                                                .unwrap(),
                                                        ),
                                                    })
                                                })
                                                .collect();
                                            std::mem::swap(
                                                context.utilities,
                                                &mut self.hooks.utilities,
                                            );
                                            let command_start = self.hooks.commands.len();
                                            let result = self.scripts.dispatch_catch_event(
                                                (name, argument as i32),
                                                &mut city.script_state(clock, &players).with_current_player(self.roster.status.current_player),
                                                &script_context,
                                                &mut geometry,
                                                &mut self.hooks,
                                            );
                                            std::mem::swap(
                                                context.utilities,
                                                &mut self.hooks.utilities,
                                            );
                                            script_context.update_clock(clock);
                                            result?;
                                            population.refresh_bindings_if_changed(city,&self.resident_models,&self.people)?;
                                            // The Day and Era (BlockUnlock) callbacks run after this hour's
                                            // category pass: publish what they built or changed now (#1642).
                                            population.refresh_city(city,board)?;
                                            boundary(
                                                Event::Script {
                                                    name: name.to_owned(),
                                                    argument: argument as i32,
                                                    commands: &self.hooks.commands[command_start..],
                                                },
                                                clock,
                                            )?;
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Categories) => {
                                            let result=live_commands::expire_leases(city,&mut self.roster,&mut messages.borrow_mut(),
                                                &live_commands::Context{image,clock,accounting_enabled:true,notifications:city.ai_demand.ready!=0,
                                                    tutorial_state:self.tutorial_state,network_enabled:scheduler.network_enabled,network_override:scheduler.network_override,
                                                    utility_factor:1.},|event|{
                                                        if matches!(event,live_commands::Event::LeaseNotification(crate::category::Call{address:0x43be20,..}))&&!scheduler.network_enabled{scheduler.iterations=1;}
                                                        boundary(Event::Command(event),clock).map(|_|())
                                                    });
                                            let refresh=population.refresh_city(city,board);
                                            result.and(refresh)?;
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Helper(0x4895b0)) => {
                                            messages.borrow_mut().current_player=self.roster.status.current_player;
                                            let mut outcomes=Vec::new();
                                            self.roster.update_cash_status(
                                                city,
                                                clock.hour(),
                                                &mut crate::player_manager::CashControls {
                                                    network_enabled: scheduler.network_enabled,
                                                    network_override: scheduler.network_override,
                                                },
                                                |event, manager, _, _| {
                                                    live_commands::send_cash_status(event,manager,&mut messages.borrow_mut(),
                                                        |call|boundary(Event::Command(call),clock).map(|_|()),
                                                        |command|outcome(self.connected.is_some(),&mut self.live_commands,&mut outcomes,command,clock.timing[0]))
                                                },
                                            )?;
                                            commit_outcomes(self.connected.as_mut(),std::mem::take(&mut outcomes),&mut self.live_commands,&city.buildings,&city.ledgers.businesses,&mut city.categories,clock.timing[0])?;
                                        }
                                        CalendarEvent::Hourly(
                                            hourly::Event::CurrentPlayerUpdate | hourly::Event::PlayerUpdate(_),
                                        ) => {
                                            let slot=match event { CalendarEvent::Hourly(hourly::Event::PlayerUpdate(slot))=>Some(slot), _=>None };
                                            if let Some(command) =
                                                self.roster.advance_hourly_account(city, slot)?
                                            {
                                                let mut card_request=None;
                                                messages.borrow_mut().produce(command,&mut self.roster.manager,|route,packet| {
                                                    if route==crate::player_messages::Route::Broadcast && matches!(u32::from_le_bytes(packet[4..8].try_into().unwrap()),0x31|0x32|0x34) {
                                                        card_request=Some(*packet);Ok(())
                                                    } else {boundary(Event::Command(live_commands::Event::PlayerMessageRoute{route,packet:*packet}),clock).map(|_|())}
                                                })?;
                                                if let Some(packet)=card_request {
                                                    self.event_cards.broadcast(&packet,clock.calendar[4],image,|card,_| {
                                                        messages.borrow_mut().reply(&packet,0x33,[card,0x5f5e0ff,0x5f5e0ff,0x5f5e0ff],&mut self.roster.manager,
                                                            |route,packet|boundary(Event::Command(live_commands::Event::PlayerMessageRoute{route,packet:*packet}),clock).map(|_|())).map(|_|())
                                                    })?;
                                                }

                                            }
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Helper(0x4899e0)) => {
                                            crate::player_share::observer::before(
                                                &self.roster.manager, city, self.roster.status.current_player,
                                                clock.calendar[4], policy.market_share_prior,
                                                [scheduler.network_enabled, scheduler.network_override]);
                                            let boundary = std::cell::RefCell::new(&mut boundary);
                                            let queue = std::cell::RefCell::new(&mut self.live_commands);
                                            let outcomes = std::cell::RefCell::new(Vec::new());
                                            let connected = self.connected.is_some();
                                            messages.borrow_mut().current_player = self.roster.status.current_player;
                                            self.roster.advance_market_share(
                                                city, clock.calendar[4],
                                                [scheduler.network_enabled, scheduler.network_override],
                                                policy.market_share_prior,
                                                |call, manager| {
                                                    use crate::player_share::Call;
                                                    match call {
                                                        Call::CommandProducer {slot} | Call::RemovePlayer {slot} => {
                                                            let event = if matches!(call,Call::CommandProducer{..}) {
                                                                crate::objective_tick::Event::Outcome{winner:slot as i32,reason:1}
                                                            } else {crate::objective_tick::Event::RemovePlayer(slot as usize)};
                                                            live_commands::send_outcome(event, manager, &mut messages.borrow_mut(),
                                                                |call| boundary.borrow_mut()(Event::Command(call), clock).map(|_|()),
                                                                |command| outcome(connected, &mut queue.borrow_mut(), &mut outcomes.borrow_mut(), command, clock.timing[0]))?;
                                                            Ok(Default::default())
                                                        }
                                                        Call::Command {args} => {
                                                            live_commands::player_message(args.map(|v|v as i32),manager,&mut messages.borrow_mut(),
                                                                |call| boundary.borrow_mut()(Event::Command(call), clock).map(|_|()))?;
                                                            Ok(Default::default())
                                                        }
                                                        Call::LateController {..} => Err("late outcome must be resolved by retained roster".into()),
                                                        _ => {
                                                            boundary.borrow_mut()(Event::MarketShare(call), clock)?;
                                                            Ok(Default::default())
                                                        }
                                                    }
                                                },
                                                |event, _, manager, _| {
                                                    live_commands::send_outcome(event, manager, &mut messages.borrow_mut(),
                                                        |call| boundary.borrow_mut()(Event::Command(call), clock).map(|_|()),
                                                        |command| outcome(connected, &mut queue.borrow_mut(), &mut outcomes.borrow_mut(), command, clock.timing[0]))?;
                                                    Ok(crate::x87::Sum::from_i32(0))
                                                },
                                            )?;
                                            commit_outcomes(self.connected.as_mut(),outcomes.into_inner(),&mut self.live_commands,&city.buildings,&city.ledgers.businesses,&mut city.categories,clock.timing[0])?;
                                            crate::player_share::observer::after(
                                                &self.roster.manager, city);
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Helper(0x470b80)) => {
                                            use crate::event_cards;
                                            let word=|b:&[u8],at:usize|u32::from_le_bytes(b[at..at+4].try_into().unwrap());
                                            let players:Vec<_>=self.roster.manager.players.iter().map(|p|p.reference).collect();
                                            let admitted=word(&self.roster.manager.bytes,12)!=0;
                                            // Pointer-free handles for the original category scene nodes.
                                            // The board owns category identity; handles persist across hours.
                                            let nodes:Vec<_>=board.blocks.iter().map(|b|event_cards::lifecycle::Node {
                                                reference:0xe0000000+b.id as u32*284,kind:4,category:b.id as u32,
                                            }).collect();
                                            let mut outgoing_cards = Vec::new();
                                            self.roster.advance_hourly_ai(city,image,clock.hour(),|_,update,player,city| {
                                                let binding=event_cards::ai::Bindings {
                                                    world:event_cards::selection::World {
                                                        buildings:&city.buildings,businesses:&city.ledgers.businesses,categories:&city.categories,
                                                        catalog:&city.catalog.info,products:&city.catalog.products,commodities:&city.commodities.rows,
                                                        utilities:context.utilities.enabled.map(u8::from),hour:clock.hour() as i32,tick:clock.timing[1],
                                                        unselected_building:event_cards::selection::unselected_building(&city.configuration.timetables),
                                                    },
                                                    targets:event_cards::lifecycle::Targets {
                                                        buildings:&city.buildings,businesses:&city.ledgers.businesses,categories:&city.categories,
                                                        players:&players,nodes:&nodes,
                                                    },
                                                    period:clock.calendar[2],image,
                                                };
                                                    event_cards::ai::run_update(player,update,&binding,|call,player| {
                                                        match call {
                                                            event_cards::ai::RuntimeCall::Submit(command)=>{
                                                                if self.connected.is_some() {
                                                                    // Evaluation/reset still runs on every peer, including RNG draws.
                                                                    outgoing_cards.push(command);
                                                                    return Ok(());
                                                                }
                                                                if scheduler.network_enabled&&!scheduler.network_override {return Err("event command requires network transport".into());}
                                                                self.live_commands.submit(live_commands::Command::EventCard(command),clock.timing[0],true,
                                                                    |_|Err("wrapped event command requires immediate execution".into()))
                                                            },
                                                            event_cards::ai::RuntimeCall::Broadcast(args)=>{
                                                                // Original48cab0 admission and sender context;
                                                                // broadcast34 mutates the deck synchronously.
                                                                if !admitted {return Ok(());}
                                                                let packet=crate::player_messages::descriptor(args,word(&player.bytes,12) as i32,policy.player_message_prior);
                                                                if scheduler.network_enabled&&!scheduler.network_override {
                                                                    boundary(Event::Command(live_commands::Event::PlayerMessageRoute {
                                                                        route:crate::player_messages::Route::NetworkSend,packet,
                                                                    }),clock).map(|_|())
                                                                }else{self.event_cards.release(args[3] as u32)}
                                                            },
                                                            event_cards::ai::RuntimeCall::Diagnostic{kind,used}=>boundary(Event::Command(live_commands::Event::EventCardDiagnostic{kind,used}),clock).map(|_|()),
                                                        }
                                                    })
                                            })?;
                                            if let Some(connection) = &mut self.connected {
                                                for command in outgoing_cards {
                                                    let targets = crate::network::commands::Targets::new(&city.buildings, &city.ledgers.businesses, &city.categories);
                                                    connection.commands.submit_ai_card(&connection.worker, command, &mut self.live_commands, &mut city.categories, targets, clock.timing[0])?;
                                                }
                                            }
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Helper(0x4bb500)) => {
                                            let accounts = self.roster.account_prefixes(city)?;
                                            population.sample_history(
                                                &mut self.history,
                                                city,
                                                &accounts,
                                                image,
                                            )?;
                                        }
                                        CalendarEvent::Hourly(hourly::Event::Helper(0x44f2a0)) => {
                                            self.transport.advance_hour(
                                                &mut crate::traffic::HourlyInputs {
                                                    era: clock.calendar[2],
                                                    hour: clock.hour(),
                                                    population: city.ledgers.residents.active_count
                                                        as i32,
                                                    // 44f2a0 stamps starts from the global tick 822d40.
                                                    tick: clock.timing[0],
                                                },
                                                &self.transport_models,
                                                &self.train_routes,
                                                policy.camera,
                                                |sound, _| {
                                                    boundary(Event::TransportSound(sound), clock)
                                                        .map(|_| ())
                                                },
                                            )?;
                                        }
                                        other => {
                                            return boundary(Event::Calendar(other), clock)
                                                .map(|v| v != 0);
                                        }
                                    }
                                    Ok(false)
                                },
                            ))?;
                        }
                        scheduler::Event::Helper(0x4805b0) => self.window_texture.tick(clock.hour()),
                        scheduler::Event::Helper(0x4b5d50) => self.pulse_lights.tick(),
                        scheduler::Event::Helper(0x4b5db0) => self.chimney_smoke.tick(clock.timing[0]),
                        scheduler::Event::Helper(0x44ec50) => {
                            self.transport.advance_logic(
                                image,
                                &self.transport_models,
                                // 44ec50 reads the global tick 822d40 for the ship
                                // restart stamp and the proximity-sound phases.
                                clock.timing[0],
                                policy.camera,
                                |event| {
                                    boundary(
                                        match event {
                                            crate::traffic::scene::LogicEvent::Environment {
                                                call, position,
                                            } => Event::TransportEnvironment { call, position },
                                            crate::traffic::scene::LogicEvent::Sound(call) => {
                                                Event::TransportSound(call)
                                            }
                                        },
                                        clock,
                                    )
                                    .map(|_| ())
                                },
                            )?;
                        }
                        scheduler::Event::Helper(0x4d5b40) => {
                            let mut level_script_invoked = false;
                            let mut players_cache: Option<Vec<Option<business_binding::Player>>> =
                                None;
                            std::mem::swap(context.utilities, &mut self.hooks.utilities);
                            let command_start = self.hooks.commands.len();
                            let bindings = &mut self.scripts.bindings;
                            let roster = std::cell::RefCell::new(&mut self.roster);
                            let script_city = std::cell::RefCell::new(&mut *city);
                            let mut ai = AiEvents { roster: &roster, city: &script_city, hour: clock.hour() as i32, image };
                            let result = self.scripts.runtime.tick_events_with_ai(&mut self.scripts.events, &mut |vm,invocation,events|{
                                    if !level_script_invoked {
                                        level_script_invoked = true;
                                        script_context.update_clock(clock);
                                    }
                                    let players = players_cache.get_or_insert_with(|| {
                                        roster
                                            .borrow()
                                            .manager
                                            .players
                                            .iter()
                                            .map(|p| {
                                                Some(business_binding::Player {
                                                    identity: p.reference,
                                                    kind: u32::from_le_bytes(
                                                        p.bytes[0x154..0x158].try_into().unwrap(),
                                                    ),
                                                })
                                            })
                                            .collect()
                                    });
                                    let mut city = script_city.borrow_mut();
                                    let city = &mut **city;
                                    if self.hooks.forced_auction_handlers.is_empty() {
                                        return vm.call_reference(invocation.reference,invocation.argument,&mut |id,args|
                                            bindings.handle(id,args,&mut city.script_state(clock, players).with_current_player(roster.borrow().status.current_player),events,
                                                &script_context,&mut geometry,&mut self.hooks));
                                    }
                                    let identity=vm.event_reference_identity(invocation.reference)?;
                                    let allowed=identity.is_some_and(|(name,body)|
                                        self.hooks.forced_auction_handlers.get(&name)==Some(&body));
                                    let first=self.hooks.commands.len();
                                    self.hooks.forced_auction_allowed=allowed;
                                    let result=vm.call_reference(invocation.reference,invocation.argument,&mut |id,args|
                                        bindings.handle(id,args,&mut city.script_state(clock, players).with_current_player(roster.borrow().status.current_player),events,
                                            &script_context,&mut geometry,&mut self.hooks));
                                    self.hooks.forced_auction_allowed=false;
                                    let result=result?;
                                    let mut commands=self.hooks.commands[first..].iter().filter_map(|(command,_)|
                                        if let crate::level_script::Command::ForcedAuction{producer,participant,amount}=command{
                                            Some((*producer,*participant,*amount))
                                        }else{None});
                                    if let Some((producer,participant,amount))=commands.next(){
                                        if !allowed || commands.next().is_some(){return Err("forced auction is not one audited terminal call".into());}
                                        if city.auction.controller.reference==0{return Err("forced auction has no active controller".into());}
                                        if scheduler.network_enabled && !scheduler.network_override{return Err("forced auction network routing unsupported".into());}
                                        let action=crate::ai_messages::offers::auction::forced_action_descriptor(
                                            producer,participant,amount,(&city.auction.controller.record[..128]).try_into().unwrap(),[0;32])?;
                                        let mut descriptor=[0;52];descriptor[..32].copy_from_slice(&action);
                                        let mut utilities=std::mem::replace(&mut self.hooks.utilities,
                                            crate::economy::Utilities::new([0;4]));
                                        let applied={
                                        let hooks=std::cell::RefCell::new(&mut self.hooks);
                                        let mut bridge=super::tutorial_announcement::PartsBridge{
                                            runtime:vm,bindings,events,hooks:&hooks,context:&mut script_context};
                                        let mut messages=messages.borrow_mut();
                                        let mut roster=roster.borrow_mut();
                                        let mut runtime=live_commands::Runtime{city,roster:&mut roster,
                                            population:dispatch.population,utilities:&mut utilities,board,
                                            event_cards:&mut self.event_cards,message_context:&mut messages};
                                        runtime.auction_phase_with_tutorial(&descriptor,clock,
                                            [scheduler.network_enabled,scheduler.network_override],
                                            Some((self.tutorial_state,&mut geometry,&mut bridge)),
                                            |call,clock|boundary(Event::Command(call),clock))
                                        };
                                        self.hooks.utilities=utilities;
                                        applied?;
                                    }
                                    Ok(result)
                                }, &mut ai);
                            std::mem::swap(context.utilities, &mut self.hooks.utilities);
                            if level_script_invoked {
                                script_context.update_clock(clock);
                            }
                            result?;
                            if self.scripts.runtime.session_ended() {
                                return Err("Game.End retired the current simulation batch".into());
                            }
                            if level_script_invoked {
                                dispatch.population.refresh_bindings_if_changed(city,&self.resident_models,&self.people)?;
                                if self.hooks.commands.len() != command_start {
                                    boundary(Event::ScriptCommands(&self.hooks.commands[command_start..]), clock)?;
                                }
                                dispatch.population.refresh_city(city, board)?;
                            }
                        }
                        scheduler::Event::Helper(0x465230)=>{
                            if self.connected.as_ref().is_some_and(|c|c.commands.auction_control_pending()){return Ok(0);}
                            let hooks=std::cell::RefCell::new(&mut self.hooks);
                            let mut announcement=super::tutorial_announcement::Bridge{
                                scripts:&mut self.scripts,hooks:&hooks,context:&mut script_context};
                            let mut runtime=live_commands::Runtime{city,roster:&mut self.roster,population:dispatch.population,
                                utilities:context.utilities,board,event_cards:&mut self.event_cards,message_context:&mut messages.borrow_mut()};
                            let mut outgoing=Vec::new();
                            runtime.advance_auction_with_tutorial(clock,[scheduler.network_enabled,scheduler.network_override],
                                Some((self.tutorial_state,&mut geometry,&mut announcement)),|event,clock|{
                                if let live_commands::Event::AuctionQueue{descriptor,additional_delay}=event{
                                    if self.connected.is_some(){outgoing.push((descriptor,additional_delay));Ok(0)}else{
                                        self.live_commands.submit_with_delay(live_commands::Command::Auction{descriptor},clock.timing[0],descriptor[16]!=0,additional_delay,
                                            |_|Err("auction update command wrapped into immediate dispatch".into())).map(|_|0)
                                    }
                                }else if let live_commands::Event::PlayerMessageRoute{route:crate::player_messages::Route::NetworkRecipient{..},packet}=event
                                    && self.connected.is_some() && matches!(u32::from_le_bytes(packet[4..8].try_into().unwrap()),0x27..=0x2a){
                                    let mut descriptor=[0;52];descriptor[..48].copy_from_slice(&packet);outgoing.push((descriptor,0));Ok(0)
                                }else{boundary(Event::Command(event),clock)}
                            })?;
                            if let Some(connection)=&mut self.connected {
                                for (descriptor,additional) in outgoing {
                                    connection.commands.submit_auction(&connection.worker,descriptor,additional,&mut self.live_commands,&mut runtime.city.categories,clock.timing[0])?;
                                }
                            }
                        }
                        scheduler::Event::Helper(0x480ec0) => {
                            // A receive-only pass leaves timed work untouched. A
                            // scheduled pass drains once, after any ready prefix.
                            let mut drain = received.is_none();
                            loop {
                            let command = received.take().or_else(|| self.connected.as_mut().and_then(|c| c.commands.take_late_ready()));
                            if command.is_none() && !drain { break; }
                            let mut clocks = clock.timing[..2].try_into().unwrap();
                            let mut runtime = live_commands::Runtime {
                                city,
                                roster: &mut self.roster,
                                population: dispatch.population,
                                utilities: context.utilities,
                                board,
                                event_cards: &mut self.event_cards,
                                message_context: &mut messages.borrow_mut(),
                            };
                            let mut outgoing_auctions=Vec::new();
                            let mut prepared_room=false;
                            let mut apply = |command: &live_commands::Command, enqueue: &mut dyn FnMut(live_commands::Command, crate::local_commands::Schedule) -> Result<(), String>| {
                                if self.connected.is_some() && !matches!(command,live_commands::Command::Auction{..}|live_commands::Command::CategoryReady{..}|live_commands::Command::PropertyTransfer {..}|live_commands::Command::Build(_)|live_commands::Command::Demolish(_)|live_commands::Command::Open(_)|live_commands::Command::Convert(_)|live_commands::Command::SellBusiness(_)|live_commands::Command::Takeover(_)|live_commands::Command::Terms(_)|live_commands::Command::EventCard(_)
                                    // Kind 9 status and kind 10 removal of a departed player (0x450670).
                                    |live_commands::Command::OutcomeNotice{..}|live_commands::Command::Eliminate{..}) {
                                    return Err(crate::network::Error::Unsupported.to_string());
                                }
                                if let live_commands::Command::Auction{descriptor}=command
                                    && matches!(u32::from_le_bytes(descriptor[4..8].try_into().unwrap()),0x1e..=0x20){
                                        let hooks=std::cell::RefCell::new(&mut self.hooks);
                                        let mut announcement=super::tutorial_announcement::Bridge{
                                            scripts:&mut self.scripts,hooks:&hooks,context:&mut script_context};
                                        return runtime.auction_phase_with_tutorial(descriptor,clock,[scheduler.network_enabled,scheduler.network_override],
                                            Some((self.tutorial_state,&mut geometry,&mut announcement)),|event,clock|{
                                            if let live_commands::Event::AuctionQueue{descriptor,additional_delay}=event {
                                                if self.connected.is_some(){outgoing_auctions.push((descriptor,additional_delay));Ok(0)}else{
                                                    enqueue(live_commands::Command::Auction{descriptor},crate::local_commands::Schedule::Local{delayed:descriptor[16]!=0,additional:additional_delay}).map(|_|0)
                                                }
                                            }else{
                                                if let live_commands::Event::PlayerMessageRoute{route:crate::player_messages::Route::NetworkRecipient{..},packet}=event
                                                    && self.connected.is_some() && matches!(u32::from_le_bytes(packet[4..8].try_into().unwrap()),0x27..=0x2a){
                                                    let mut descriptor=[0;52];descriptor[..48].copy_from_slice(&packet);outgoing_auctions.push((descriptor,0));return Ok(0);
                                                }
                                                if matches!(event,live_commands::Event::AuctionNetworkBarrier){prepared_room=true;return Ok(0);}
                                                if matches!(event,live_commands::Event::AuctionActivation(crate::ai_messages::offers::auction::activation::Call::NormalSpeed)){scheduler.iterations=1;}
                                                boundary(Event::Command(event),clock)
                                            }
                                        });
                                }
                            let mut command_context = live_commands::CommandContext {
                                image,
                                clock: &mut *clock,
                                accounting_enabled: true,
                                notifications: runtime.city.ai_demand.ready != 0,
                                tutorial_state: self.tutorial_state,
                                network_enabled: scheduler.network_enabled,
                                network_override: scheduler.network_override,
                                utility_factor: runtime.city.settings.selected_income().multiplier,
                            };
                                let hooks=std::cell::RefCell::new(&mut self.hooks);
                                let mut announcement=super::tutorial_announcement::Bridge{
                                    scripts:&mut self.scripts,hooks:&hooks,context:&mut script_context};
                                let result = runtime.apply_with_announcement(command, &mut command_context, &mut geometry, Some(&mut announcement), |event,clock| {
                                    if let live_commands::Event::AuctionQueue{descriptor,additional_delay}=event {
                                        if self.connected.is_some(){outgoing_auctions.push((descriptor,additional_delay));Ok(())}else{
                                            enqueue(live_commands::Command::Auction{descriptor},crate::local_commands::Schedule::Local{delayed:descriptor[16]!=0,additional:additional_delay})
                                        }
                                    }else if let live_commands::Event::CategoryReadyAt{category,normal_tick}=event{
                                        enqueue(live_commands::Command::CategoryReady{category},crate::local_commands::Schedule::Normal{due:normal_tick})
                                    }else if let live_commands::Event::Outcome(crate::outcome_notice::Call::Timers(timers))=event {
                                        timers.apply(&mut hooks.borrow_mut().timers);Ok(())
                                    }else if let live_commands::Event::Elimination(call @ (crate::player_elimination::Call::NetworkFinalize | crate::player_elimination::Call::FinishLocal))=event {
                                        elimination_end(call,&mut self.connected,self.network_command_timer,&mut hooks.borrow_mut().timers,scheduler,&mut context.hourly)?;
                                        if matches!(call,crate::player_elimination::Call::FinishLocal) {
                                            boundary(Event::Command(event),clock).map(|_|())
                                        }else{Ok(())}
                                    }else{
                                        command_modal_speed(&event, scheduler);
                                        boundary(Event::Command(event), clock).map(|_| ())
                                    }
                                });
                                announcement.context.update_clock(command_context.clock);
                                result
                            };
                            if let Some(command) = command {
                                self.live_commands.apply_immediate(&command, &clocks, &mut apply)?;
                            } else {
                                drain = false;
                                self.live_commands.drain_scheduling(&mut clocks, &mut apply)?;
                            }
                            if let Some(connection)=&mut self.connected {
                                if prepared_room {
                                    connection.synchronization.auction_prepared(&mut runtime.city.pause,&mut self.hooks.timers)?;
                                }
                                for (descriptor,additional) in outgoing_auctions {
                                    connection.commands.submit_auction(&connection.worker,descriptor,additional,&mut self.live_commands,&mut runtime.city.categories,clock.timing[0])?;
                                }
                            }
                            // 0x481680 tests the pause latch 0x8b22d8 right after
                            // this drain. A pause raised earlier in the batch (a
                            // timed tip calling Game.Pause, say) still costs this
                            // iteration its global tick and command drain, then
                            // ends the batch before any normal-time work.
                            scheduler.abort = runtime.city.pause.bytes[8] != 0;
                            }
                        }
                        scheduler::Event::Helper(0x4b0810) => {
                            let mut removed = false;
                            let tree_state = geometry.registrar().tree_state.clone();
                            let mut completions = Vec::new();
                            live_commands::PendingRuntime {
                                image,
                                city,
                                roster: &self.roster,
                                commands: &mut self.live_commands,
                                selected: procedural.borrow_mut().selected,
                            }
                            .advance_with_submission(
                                clock.timing[0],
                                &mut crate::pending_world::Controls {
                                    network_enabled: scheduler.network_enabled,
                                    network_override: self.connected.as_ref().map_or(scheduler.network_override, |c| c.commands.is_host()),
                                    effect_model_reference: policy.effect_model,
                                },
                                &mut geometry,
                                |event, mut record| {
                                    match event {
                                        live_commands::PendingCall::World(crate::pending_world::Event::CreateEffect { arguments }) => {
                                            return self.demolition_effects.create_with_data(arguments,image);
                                        }
                                        live_commands::PendingCall::ReleaseEffect { index, .. } => {
                                            self.demolition_effects.release(index)?;
                                            return Ok(0);
                                        }
                                        _ => (),
                                    }
                                    if matches!(
                                        event,
                                        live_commands::PendingCall::ReleaseBuilding { .. }
                                    ) {
                                        crate::building_models::release_record_with_trees(
                                            record.as_deref_mut().ok_or("missing building release record")?, tree_state.as_ref(),
                                        )?;
                                        removed = true;
                                    }
                                    // The owned Models registry was released above;
                                    // no original renderer resource pointer escapes.
                                    if matches!(event, live_commands::PendingCall::ReleaseBuilding { .. }) { Ok(0) }
                                    else { boundary(Event::Pending(event, record), clock) }
                                },
                                |command, commands| {
                                    if self.connected.is_some() {
                                        completions.push(command);
                                        Ok(())
                                    } else {
                                        commands.submit(command, clock.timing[0], true,
                                            |_| Err("wrapped construction completion requires reentrant command dispatch".into()))
                                    }
                                },
                            )?;
                            if let Some(connection) = &mut self.connected {
                                for command in completions {
                                    let live_commands::Command::Open(command) = command else {
                                        return Err("pending completion did not produce a business open command".into());
                                    };
                                    let targets = crate::network::commands::Targets::new(&city.buildings, &city.ledgers.businesses, &city.categories);
                                    connection.commands.submit_completion(&connection.worker, &command, &mut self.live_commands, &mut city.categories,
                                        targets, clock.timing[0])?;
                                }
                            }
                            if removed {
                                geometry
                                    .registrar_mut()
                                    .bindings
                                    .retain(|slot, _| city.buildings[*slot][0x3f] != 0);
                                dispatch.population.refresh_city(city, board)?;
                            }
                        }
                        scheduler::Event::Helper(0x477f20) => {
                            crate::ai_events::poll_players(&mut self.roster.manager.players,&mut self.roster.profiles,clock.timing[3] as i32)?;
                        }
                        scheduler::Event::Helper(0x48cea0) => {
                            self.roster.publish_accounts(city)?;
                            let mut controls=crate::player_tick::Controls {
                                network_enabled:scheduler.network_enabled,
                                network_override:scheduler.network_override,
                                current_player:self.roster.status.current_player,
                            };
                            if let Some(connection) = &self.connected { connection.commands.configure_players(&mut controls); }
                            let result=crate::player_tick::advance(
                                &mut self.roster.manager,&mut controls,image,
                                |event,manager,controls|match event {
                                    crate::player_tick::Event::Controller{player,controller:crate::executable::identity::Controller::Human}=>{
                                        let actors:Vec<_>=manager.players.iter().map(|p|crate::human_messages::Actor{reference:p.reference,character:u32::from_le_bytes(p.bytes[0x150..0x154].try_into().unwrap())}).collect();
                                        let names:Vec<(u32,[u8;96])>=manager.players.iter().map(|p|(p.reference+0x158,p.bytes[0x158..0x1b8].try_into().unwrap())).collect();
                                        let player=manager.players.iter_mut().find(|p|p.reference==player).ok_or("human player unresolved")?;
                                        crate::player_tick::advance_human(player,|player|{
                                            let world=crate::human_messages::World{image,actors:&actors,categories:&city.categories,buildings:&city.buildings,businesses:&city.ledgers.businesses,catalog:city.catalog.info.rows()};
                                            crate::human_messages::consume(player,&world,|call,_|{
                                                // Normal prompt open429b50 calls481910(0). The
                                                // original speed setter changes only offline games.
                                                if matches!(call,crate::human_messages::Call::Ui{address:0x43be20,..})&&!scheduler.network_enabled{scheduler.iterations=1;}
                                                let name=if let crate::human_messages::Call::Ui{address:0x440d40,arguments,..}=call{
                                                    Some(names.iter().find(|(reference,_)|*reference==arguments[1]).ok_or("human format name pointer unresolved")?.1)
                                                }else{None};
                                                boundary(Event::HumanDialog{call,name},clock).map(|_|())
                                            })
                                        })
                                    }
                                    crate::player_tick::Event::Controller{player,controller:crate::executable::identity::Controller::Ai}=>{
                                        let slot=manager.players.iter().position(|p|p.reference==player).ok_or("normalAI player unresolved")?;
                                        // Auction actions below change controller/UI state only;
                                        // money transactions enter the ordered command queue.
                                        let time_slot=manager.players.iter().position(|p|p.reference==controls.current_player)
                                            .ok_or("AI auction Time current player missing")?;
                                        let time_cash=city.ledgers.players.get(time_slot)
                                            .ok_or("AI auction Time current account missing")?.cash;
                                        let mut message_context=messages.borrow_mut();
                                        let mut world=crate::ai_runtime::World{
                                            building_parameters:city.building_parameters,
                                            neighbor_cache:&mut city.ai_neighbors,
                                            ownership_refresh_counter:&mut city.ownership_refresh_counter,
                                            utility_enabled:context.utilities.enabled,
                                            liquidation_targets:&mut self.roster.liquidation_targets,
                                            colors:self.player_style_indices.as_ref().map(|players| crate::ai_messages::offers::execution::Colors{
                                                banks:[&self.building_styles.qualities[0],&self.building_styles.qualities[1],&self.building_styles.qualities[2]],
                                                players,
                                            }),
                                            category_counts:&mut self.roster.category_counts,
                                            ai_demand_rows:&city.ai_demand.rows,
                                    active_player_count:u32::from_le_bytes(manager.bytes[12..16].try_into().unwrap()),
                                            construction_components:&mut city.construction_components,
                                            construction_allowance:image.game_data()?.get(crate::game_data::economy::CONSTRUCTION_ALLOWANCE).map_err(|e| e.to_string())?.amount,
                                            construction_discount:image.game_data()?.get(crate::game_data::economy::CONSTRUCTION_ALLOWANCE).map_err(|e| e.to_string())?.discount,
                                            affordability_override:false,
                                            acquisition_checks:false, //4b91b1 startup default.
                                            proposal_identity:&mut self.roster.proposal_identity,
                                            residents:&city.ledgers.residents,
                                            commodity_active:city.commodities.rows.map(|row|row[0x10]!=0),
                                            catalog:&city.catalog.info,
                                            products:&city.catalog.products,
                                            commodities:&city.commodities.rows,
                                            category_footprints:&mut city.category_footprints,
                                            strategy_time:Some(crate::ai_selection::Time{hour:clock.hour() as i32,year:clock.calendar[2] as i32}),
                                            ownership_tick:Some(clock.timing[1]),
                                            strategy_mode:city.objective.kind,
                                            business_counts:Some(&mut dispatch.population.business_counts),
                                            message_routing:Some(crate::player_messages::Routing {
                                                current_player:message_context.current_player,
                                                network:message_context.network,prior:message_context.prior,
                                            }),
                                            categories:&mut city.categories,buildings:&city.buildings,businesses:&mut city.ledgers.businesses,
                                            ownership:&mut self.roster.ai_ownership,
                                            removed_business:crate::business_pool::RemovedBusiness::from_live(&city.configuration.timetables,city.creation.initialization_rng.objective),
                                            allocation_next:&mut message_context.arena.next,
                                            global_reset:&mut city.ai_demand.ready,
                                            income:crate::ai_finance::IncomeTotals::from_economy(&dispatch.population.properties,context.utilities),
                                            auction:city.auction.message_view(),auction_blocked:Some(city.auction.controller.reference!=0 && city.auction.controller.record[0x7d]!=0),auction_guard:city.auction.guard_view(),offer_auction:city.auction.offer_view(),
                                            auction_state:Some(&mut city.auction.controller),
                                            cash_statuses:&city.objective.cash_statuses,
                                            computer_players:self.roster.status.ai_count,
                                        };
                                        crate::ai_runtime::advance(slot,manager,&mut self.roster.profiles,
                                            &mut crate::ai_tick::Controls{normal_tick:clock.timing[0],day_tick:clock.timing[3],event_gate:policy.ai_event_gate},
                                            &mut self.roster.scripts,&mut self.scripts.events,image,&mut world,|call,player,profiles,world|{
                                                if let crate::ai_runtime::Call::ConstructionCommand{descriptor}=call {
                                                    let command=crate::construction::Command::from_packet(&descriptor)?;
                                                    if let Some(connection) = &mut self.connected {
                                                        let targets = crate::network::commands::Targets::new(world.buildings, world.businesses, world.categories);
                                                        connection.commands.submit(&connection.worker,live_commands::Command::Build(command),
                                                            &mut self.live_commands,world.categories, targets,clock.timing[0])?;
                                                    } else {
                                                        self.live_commands.submit_with_delay(live_commands::Command::Build(command),clock.timing[0],descriptor[16]!=0,0,
                                                            |_|Err("AI construction delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::OfferExecution(crate::ai_messages::offers::execution::Call::Producer{address:0x48ae60,arguments,count:1})=call {
                                                    let routing=world.message_routing.ok_or("AI sale command routing unresolved")?;
                                                    let command=live_commands::Command::SellBusiness(crate::business_sale::Command{business:arguments[0],player:player.bytes[0x1bc]});
                                                    if let Some(connection) = &mut self.connected {
                                                        let targets = crate::network::commands::Targets::new(world.buildings, world.businesses, world.categories);
                                                        connection.commands.submit(&connection.worker, command, &mut self.live_commands, world.categories, targets, clock.timing[0])?;
                                                    } else {
                                                        if routing.network[0]&&!routing.network[1]{return Err("AI sale command requires network transport".into());}
                                                        self.live_commands.submit_with_delay(command,clock.timing[0],true,0,|_|Err("AI sale delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::OfferExecution(crate::ai_messages::offers::execution::Call::Producer{address:address @ (0x48ad20|0x48ad80),arguments,count:3})=call {
                                                    let routing=world.message_routing.ok_or("AI business command routing unresolved")?;
                                                    let command=if address==0x48ad20 {
                                                        live_commands::Command::Demolish(crate::demolition::Command{category:arguments[0] as i8,building:arguments[1] as u16,amount:f32::from_bits(arguments[2])})
                                                    }else{
                                                        live_commands::Command::Open(crate::business_open::Command::from_completion(player,arguments[0],arguments[1],arguments[2] as u8)?)
                                                    };
                                                    if let Some(connection) = &mut self.connected {
                                                        let targets = crate::network::commands::Targets::new(world.buildings, world.businesses, world.categories);
                                                        connection.commands.submit(&connection.worker, command, &mut self.live_commands, world.categories,
                                                            targets, clock.timing[0])?;
                                                    } else {
                                                        if routing.network[0]&&!routing.network[1]{return Err("AI business command requires network transport".into());}
                                                        self.live_commands.submit_with_delay(command,clock.timing[0],true,0,|_|Err("AI business command delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::AuctionCommand{descriptor,additional_delay}=call {
                                                    if let Some(connection)=&mut self.connected {
                                                        connection.commands.submit_auction(&connection.worker,descriptor,additional_delay,&mut self.live_commands,world.categories,clock.timing[0])?;
                                                    }else{
                                                    self.live_commands.submit_with_delay(live_commands::Command::Auction{descriptor},clock.timing[0],descriptor[16]!=0,additional_delay,
                                                        |_|Err("AI auction command delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::Management(crate::ai_dispatch::Event::Helper(0x4683f0)) = call {
                                                    crate::ai_maintenance::late_pricing(player,world.businesses,|command,businesses|{
                                                        if let Some(connection) = &mut self.connected {
                                                            let targets = crate::network::commands::Targets::new(world.buildings, businesses, world.categories);
                                                            connection.commands.submit(&connection.worker, live_commands::Command::Terms(command), &mut self.live_commands, world.categories, targets, clock.timing[0])
                                                        } else {
                                                            self.live_commands.submit(live_commands::Command::Terms(command),clock.timing[0],true,|_|Err("AI late pricing at wrapped clock requires synchronous housing context".into()))
                                                        }
                                                    })?;
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::OfferExecution(crate::ai_messages::offers::execution::Call::Producer{address:0x48adf0,arguments,count:2})=call {
                                                    let routing=world.message_routing.ok_or("AI conversion command routing unresolved")?;
                                                    let command=live_commands::Command::Convert(crate::business_conversion::Command{kind:arguments[0],building:arguments[1],owner:u32::from(player.bytes[0x1bc])+1});
                                                    if let Some(connection) = &mut self.connected {
                                                        let targets = crate::network::commands::Targets::new(world.buildings, world.businesses, world.categories);
                                                        connection.commands.submit(&connection.worker, command, &mut self.live_commands, world.categories, targets, clock.timing[0])?;
                                                    } else {
                                                        if routing.network[0]&&!routing.network[1]{return Err("AI conversion command requires network transport".into());}
                                                        self.live_commands.submit_with_delay(command,clock.timing[0],true,0,|_|Err("AI conversion delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::TakeoverCommand{building}=call {
                                                    let routing=world.message_routing.ok_or("AI takeover command routing unresolved")?;
                                                    let command=live_commands::Command::Takeover(crate::business_takeover::Command{building});
                                                    if let Some(connection) = &mut self.connected {
                                                        let targets = crate::network::commands::Targets::new(world.buildings, world.businesses, world.categories);
                                                        connection.commands.submit(&connection.worker, command, &mut self.live_commands, world.categories, targets, clock.timing[0])?;
                                                    } else {
                                                        if routing.network[0]&&!routing.network[1]{return Err("AI takeover command requires network transport".into());}
                                                        self.live_commands.submit_with_delay(command,clock.timing[0],true,0,|_|Err("AI takeover delay wrapped into immediate execution".into()))?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                if let crate::ai_runtime::Call::Management(event @ (crate::ai_dispatch::Event::BusinessSettings | crate::ai_dispatch::Event::RentSettings)) = call {
                                                    let ownership = world.ownership.state(player)?;
                                                    let buildings: Vec<[u8;64]> = world.buildings.iter().map(|r| r[..64].try_into().unwrap()).collect();
                                                    let settings = economy::BusinessDaySettings::from_catalog(&city.catalog.info);
                                                    let inputs = economy::BusinessDayInputs {
                                                        buildings:&buildings,
                                                        building_categories:&dispatch.population.shopping.building_categories,
                                                        category_owners:&world.categories.map(|r|r[5]),
                                                        catalogs:&dispatch.population.settings.catalogs,
                                                        unit_prices:&dispatch.population.settings.unit_costs,
                                                        settings:&settings,
                                                    };
                                                    let submit = if event == crate::ai_dispatch::Event::BusinessSettings {
                                                        crate::ai_business::adjust_owned(&ownership.lists[0],world.businesses,&inputs)?;
                                                        true
                                                    }else{
                                                        let profile=crate::ai_profiles::from_character(profiles,u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap()) as usize).ok_or("AI rent profile missing")?;
                                                        let rent=crate::ai_rent::Inputs::from_profile(&inputs,context.utilities.enabled,profile,u32::from_le_bytes(player.bytes[0x13f4..0x13f8].try_into().unwrap()) as i32)?;
                                                        crate::ai_rent::adjust_owned(&ownership.lists[0],world.businesses,&rent)?
                                                    };
                                                    if submit {
                                                        economy::submit_business_terms(world.businesses,i32::from(player.bytes[0x1bc]),|command,businesses|{
                                                            if let Some(connection) = &mut self.connected {
                                                                let targets = crate::network::commands::Targets::new(world.buildings, businesses, world.categories);
                                                                connection.commands.submit(&connection.worker, live_commands::Command::Terms(command), &mut self.live_commands, world.categories, targets, clock.timing[0])
                                                            } else {
                                                                self.live_commands.submit(live_commands::Command::Terms(command),clock.timing[0],true,|_|{
                                                                    Err("AI terms at wrapped immediate-admission clock require synchronous housing context".into())
                                                                })
                                                            }
                                                        })?;
                                                    }
                                                    return Ok(crate::ai_messages::Reply::default());
                                                }
                                                let event=if let crate::ai_runtime::Call::AuctionAction(action)=call {
                                                    Event::Command(live_commands::auction_action_event(action,time_cash))
                                                } else { Event::Ai(call) };
                                                boundary(event,clock).map(|value|crate::ai_messages::Reply{value,offer:0})
                                            })
                                    }
                                    other=>boundary(Event::Player(other),clock).map(|_|()),
                                });
                            self.roster.status.current_player=controls.current_player;
                            self.roster.collect_accounts(city)?;
                            result?;
                        }
                        scheduler::Event::Helper(0x4896e0) => {
                            messages.borrow_mut().current_player = self.roster.status.current_player;
                            let mut outcomes = Vec::new();
                            let mode = u32::from_le_bytes(
                                self.roster.manager.bytes[0xc..0x10].try_into().unwrap(),
                            );
                            self.roster.evaluate_objective(
                                city,
                                image,
                                0x591318,
                                &mut crate::objective_tick::Controls {
                                    network_enabled: scheduler.network_enabled,
                                    network_override: scheduler.network_override,
                                    mode,
                                    year: clock.calendar[2],
                                    day: clock.calendar[1],
                                },
                                |event, _, manager, _| {
                                    live_commands::send_outcome(event, manager, &mut messages.borrow_mut(),
                                        |call| boundary(Event::Command(call), clock).map(|_| ()),
                                        |command| outcome(self.connected.is_some(), &mut self.live_commands,
                                            &mut outcomes, command, clock.timing[0]))
                                },
                            )?;
                            commit_outcomes(self.connected.as_mut(), outcomes, &mut self.live_commands,
                                &city.buildings, &city.ledgers.businesses, &mut city.categories, clock.timing[0])?;
                        }
                        other => return boundary(Event::Tick(other), clock),
                    }
                    Ok(0)
                };
            // Resume 450a30 at the receive tick before any scheduler step,
            // including while reason-1 or script pauses disable timed work.
            let result = (|| {
                if resume_receive {
                    dispatch_command(
                        crate::level_runtime::Event::Scheduled(scheduler::Event::Helper(0x480ec0)),
                        &mut self.world.clock,
                        &mut self.world.city,
                        &mut policy.scheduler,
                        &mut dispatch,
                    )?;
                }
                if self.world.pause.has_reason() {
                    return Ok(());
                }
                dispatch.advance_with_animations(
                    &mut self.world,
                    &mut policy.scheduler,
                    animations,
                    &mut dispatch_command,
                )
            })();
            context.hourly.before_six_sound = policy.scheduler.before_six_sound;
            policy.hourly = context.hourly;
            result
        })();
        // Inside a batch the live accounts are copied into the manager's
        // player records only before code that reads them, the 0x48cea0
        // player tick every fifth global tick among them. A batch can end
        // between those copies, and a pause raised in the 0x480ec0 drain ends
        // it before that iteration's player tick. The original keeps one
        // record that sales update directly (0x4625c0), so copy the accounts
        // again here: between batches the records always hold the live values
        // the panels, saves and the next batch's first readers see.
        let result = if self.scripts.runtime.session_ended() {
            Ok(())
        } else {
            result
        };
        let result = result.and_then(|()| self.roster.publish_accounts(&self.world.city));
        if policy.scheduler.iterations == admitted_iterations {
            policy.scheduler.iterations = requested_iterations;
        }
        self.models = std::mem::take(geometry.registrar_mut());
        self.hooks.utilities = utilities;
        self.allocation_next = messages.into_inner().arena.next;
        result?;
        if let Some(connection) = &self.connected {
            for (route, packet) in outbox.take() {
                connection
                    .commands
                    .send_player_message(&connection.worker, route, &packet)?;
            }
        }
        Ok(())
    }
}

fn dispatch_boundary_event(
    carried: bool,
    outbox: &std::cell::RefCell<
        Vec<(
            crate::player_messages::Route,
            crate::player_messages::Packet,
        )>,
    >,
    event: Event<'_>,
    clock: &crate::clock::Clock,
    boundary: &mut impl FnMut(Event<'_>, &crate::clock::Clock) -> Result<u32, String>,
) -> Result<u32, String> {
    if carried {
        if let Event::Command(live_commands::Event::PlayerMessageRoute {
            route:
                route @ (crate::player_messages::Route::NetworkSend
                | crate::player_messages::Route::NetworkRecipient { .. }),
            packet,
        }) = event
        {
            outbox.borrow_mut().push((route, packet));
            return Ok(0);
        }
    } else if let Event::Command(live_commands::Event::PlayerMessageRoute {
        route: crate::player_messages::Route::NetworkRecipient { slot },
        packet,
    })
    | Event::Ai(crate::ai_runtime::Call::MessageRoute {
        route: crate::player_messages::Route::NetworkRecipient { slot },
        packet,
    }) = event
    {
        super::drop_offline_network_recipient(slot, &packet);
        return Ok(0);
    }
    boundary(event, clock)
}

#[cfg(test)]
mod hourly_script_tests;

#[cfg(test)]
mod modal_speed_tests {
    use super::*;

    fn scheduler(speed: u32, network_enabled: bool) -> scheduler::Controls {
        scheduler::Controls {
            iterations: speed,
            abort: false,
            alternate_script_active: false,
            network_enabled,
            network_override: false,
            deadline: 0,
            gate_32: false,
            gate_32_offset: false,
            before_six_sound: 0,
        }
    }

    #[test]
    fn card_modal_admission_resets_only_offline_speed() {
        for speed in [1, 4] {
            for network in [false, true] {
                for enabled in [false, true] {
                    let mut controls = scheduler(speed, network);
                    let event = live_commands::Event::EventCardNotice(
                        crate::event_cards::effects::Notice {
                            player: 1,
                            card: 0,
                            enabled,
                            affected: false,
                            amount: 0.,
                        },
                    );
                    command_modal_speed(&event, &mut controls);
                    assert_eq!(
                        controls.iterations,
                        if enabled && !network { 1 } else { speed }
                    );
                }
            }
        }
    }

    #[test]
    fn card_modal_at_four_times_speed_survives_one_thousand_central_updates() {
        for speed in [1, 4] {
            let mut controls = scheduler(speed, false);
            command_modal_speed(
                &live_commands::Event::EventCardNotice(crate::event_cards::effects::Notice {
                    player: 1,
                    card: 0,
                    enabled: true,
                    affected: false,
                    amount: 0.,
                }),
                &mut controls,
            );
            let mut ui = crate::prompt_queue::State::default();
            ui.advance_to(0);
            // Synthetic presentation data; card_request uses this same modal
            // shape, with language/portrait values read from the original.
            ui.submit(crate::prompt_queue::Request {
                script: None,
                title: 1488,
                body: 1,
                dismissal_id: 0,
                dialog: None,
                card: Some(crate::prompt_queue::CardText {
                    affected_body: None,
                    portrait: 1,
                    actor: [0; 96],
                    amount: None,
                }),
            });
            let mut updates = 0;
            for _ in 0..1000 {
                updates += u64::from(crate::time_panel::instance_passes(0, controls.iterations)[0]);
                ui.advance_to(updates);
                assert!(ui.request().is_some());
            }
            updates += u64::from(crate::time_panel::instance_passes(0, controls.iterations)[0]);
            ui.advance_to(updates);
            assert!(
                ui.request().is_none(),
                "expires on update 1001 at initial speed {speed}"
            );
            assert_eq!(controls.iterations, 1);
        }
    }

    #[test]
    fn offline_boundary_drops_network_recipient_routes_without_error() {
        let clock = crate::clock::Clock {
            calendar: [0; 5],
            timing: [0; 6],
        };
        let mut packet = [0u8; 48];
        packet[4..8].copy_from_slice(&99u32.to_le_bytes());
        packet[0x15] = 3;
        let outbox = std::cell::RefCell::new(Vec::new());
        let mut reject = |other: Event<'_>, _: &crate::clock::Clock| {
            Err(format!("Live session requires {other:?}"))
        };

        let command_route = Event::Command(live_commands::Event::PlayerMessageRoute {
            route: crate::player_messages::Route::NetworkRecipient { slot: 3 },
            packet,
        });
        assert_eq!(
            dispatch_boundary_event(false, &outbox, command_route, &clock, &mut reject),
            Ok(0)
        );

        let ai_route = Event::Ai(crate::ai_runtime::Call::MessageRoute {
            route: crate::player_messages::Route::NetworkRecipient { slot: 3 },
            packet,
        });
        assert_eq!(
            dispatch_boundary_event(false, &outbox, ai_route, &clock, &mut reject),
            Ok(0)
        );
        assert!(outbox.borrow().is_empty());

        let broadcast_route = Event::Command(live_commands::Event::PlayerMessageRoute {
            route: crate::player_messages::Route::Broadcast,
            packet,
        });
        assert!(
            dispatch_boundary_event(false, &outbox, broadcast_route, &clock, &mut reject).is_err()
        );

        let connected_route = Event::Command(live_commands::Event::PlayerMessageRoute {
            route: crate::player_messages::Route::NetworkRecipient { slot: 3 },
            packet,
        });
        assert_eq!(
            dispatch_boundary_event(true, &outbox, connected_route, &clock, &mut reject),
            Ok(0)
        );
        assert_eq!(
            outbox.borrow().as_slice(),
            &[(
                crate::player_messages::Route::NetworkRecipient { slot: 3 },
                packet
            )]
        );
    }
}
