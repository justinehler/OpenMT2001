//! Real loopback auction lifecycle over the live Runtime/queue/scheduler.
use super::*;
use crate::network::{lobby::worker, synchronization::Synchronization};
use std::{
    thread,
    time::{Duration, Instant},
};

fn descriptor(kind: u32, delayed: bool, values: &[(usize, u32)]) -> [u8; 52] {
    let mut d = [0; 52];
    put(&mut d, 4, kind);
    d[16] = u8::from(delayed);
    for &(at, value) in values {
        put(&mut d, at, value);
    }
    d
}
fn auction_event(
    event: live_commands::Event,
    outgoing: &mut Vec<([u8; 52], u32)>,
    prepared: &mut bool,
) -> std::result::Result<u32, String> {
    match event {
        live_commands::Event::AuctionNetworkBarrier => *prepared = true,
        live_commands::Event::AuctionQueue {
            descriptor,
            additional_delay,
        } => outgoing.push((descriptor, additional_delay)),
        live_commands::Event::PlayerMessageRoute {
            route: crate::player_messages::Route::NetworkRecipient { .. },
            packet,
        } => {
            let mut d = [0; 52];
            d[..48].copy_from_slice(&packet);
            outgoing.push((d, 0));
        }
        _ => (), // Presentation only; no scene assets are required by CI.
    }
    Ok(0)
}

impl TestSession {
    pub(super) fn receive_ready(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        board: &crate::board::Board,
        adapter: &mut Adapter,
    ) {
        while let Some(command) = adapter.take_late_ready() {
            self.receive_command(image, board, command);
        }
    }
    pub(super) fn auction_frame(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        board: &crate::board::Board,
        adapter: &mut Adapter,
        sync: &mut Synchronization,
        worker: &worker::Handle,
        acknowledge: bool,
    ) {
        let targets = Targets::new(
            &self.world.city.buildings,
            &self.world.city.ledgers.businesses,
            &self.world.city.categories,
        );
        adapter
            .pump(
                worker,
                self.world.clock.timing[0],
                &mut self.queue,
                &mut self.world.city.categories,
                targets,
                &mut self.world.city.pause,
                &mut self.tasks,
            )
            .unwrap();
        adapter.release_dropped(
            &mut self.world.city.buildings,
            &self.world.city.ledgers.businesses,
        );
        self.controls.deadline = adapter.deadline();
        self.controls.network_override = adapter.is_host();
        if acknowledge {
            let mut tasks = self.tasks.clone();
            crate::timers::dispatch(&mut tasks, 40, |_, address, tasks| {
                if address == 0x450410 {
                    sync.pump(
                        worker,
                        crate::network::synchronization::active_humans(
                            &self.roster.manager.players,
                        ),
                        &mut self.world.city.pause,
                        tasks,
                    )?;
                }
                Ok(())
            })
            .unwrap();
            self.tasks = tasks;
        }
        let mut received = Vec::new();
        while let Some(command) = adapter.take_late_ready() {
            received.push(command);
        }
        let receiving = !received.is_empty();
        if self.world.city.pause.has_reason() && !receiving {
            return;
        }
        let mut messages = crate::player_messages::Context {
            arena: crate::player_messages::Arena { next: 0x100000 },
            current_player: self.roster.status.current_player,
            network: [true, adapter.is_host()],
            prior: [0; 48],
        };
        // Retain the allocator across frames as a real Session does.
        messages.arena.next += self
            .roster
            .manager
            .players
            .iter()
            .map(|p| p.auxiliaries.len() as u32 * 0x100)
            .sum::<u32>();
        let mut utilities = economy::Utilities::new([0; 4]);
        let mut deck = crate::event_cards::Deck::new([0; 3]);
        let mut outgoing = Vec::new();
        let mut prepared = false;
        let city = &mut self.world.city;
        let mut dispatch = |event, clock: &mut crate::clock::Clock, _: &mut scheduler::Controls| {
            if event == scheduler::Event::Helper(0x4bac90) {
                crate::network::commands::pause_at_limit(&mut city.pause, &mut self.tasks)?;
            }
            if !matches!(event, scheduler::Event::Helper(0x480ec0 | 0x465230)) {
                return Ok(0);
            }
            let mut runtime = live_commands::Runtime {
                city,
                roster: &mut self.roster,
                population: &mut self.population,
                utilities: &mut utilities,
                board,
                event_cards: &mut deck,
                message_context: &mut messages,
            };
            if event == scheduler::Event::Helper(0x465230) {
                runtime.advance_auction(clock, [true, adapter.is_host()], |e, _| {
                    auction_event(e, &mut outgoing, &mut prepared)
                })?;
            } else {
                let mut clocks = [clock.timing[0], clock.timing[1]];
                let mut apply = |command: &live_commands::Command| {
                    if let live_commands::Command::Auction { descriptor } = command {
                        let kind = crate::player_manager::word(descriptor, 4);
                        self.applied.push(kind as u8);
                        if kind == 0x1f {
                            self.applied_auction.push(
                                [20, 24, 28].map(|at| crate::player_manager::word(descriptor, at)),
                            );
                        }
                        if matches!(kind, 0x1e..=0x20) {
                            return runtime.auction_phase(
                                descriptor,
                                clock,
                                [true, adapter.is_host()],
                                |e, _| auction_event(e, &mut outgoing, &mut prepared),
                            );
                        }
                    }
                    runtime.apply_with_announcement(
                        command,
                        &mut live_commands::CommandContext {
                            image,
                            clock,
                            accounting_enabled: true,
                            notifications: false,
                            tutorial_state: 0,
                            network_enabled: true,
                            network_override: adapter.is_host(),
                            utility_factor: 0.,
                        },
                        &mut TestGeometry,
                        None,
                        |e, _| auction_event(e, &mut outgoing, &mut prepared).map(|_| ()),
                    )
                };
                if receiving {
                    for command in received.drain(..) {
                        self.queue
                            .apply_immediate(&command, &clocks, |command, _| apply(command))?;
                    }
                } else {
                    self.queue.drain(&mut clocks, &mut apply)?;
                }
                if prepared {
                    sync.auction_prepared(&mut runtime.city.pause, &mut self.tasks)?;
                    prepared = false;
                }
            }
            Ok(0)
        };
        if receiving {
            dispatch(
                scheduler::Event::Helper(0x480ec0),
                &mut self.world.clock,
                &mut self.controls,
            )
            .unwrap();
        } else {
            scheduler::advance(&mut self.world.clock, &mut self.controls, &mut dispatch).unwrap();
        }
        for (d, additional) in outgoing {
            adapter
                .submit_auction(
                    worker,
                    d,
                    additional,
                    &mut self.queue,
                    &mut self.world.city.categories,
                    self.world.clock.timing[0],
                )
                .unwrap_or_else(|error| panic!("auction submission {d:?}: {error}"));
        }
    }
}

/// Drive the same normal controller entry as Session, with an urgent retained
/// action-11 offer. Only unrelated strategic work is held until a later tick.
fn ai_offer_action(
    session: &mut TestSession,
    image: &crate::pe::PeImage<'_>,
    adapter: Option<(&mut Adapter, &worker::Handle)>,
    action: u32,
) -> usize {
    let connected = adapter.is_some();
    let slot = session.roster.manager.players.len() - 1;
    let player = &mut session.roster.manager.players[slot];
    player.bytes.resize(0x1e50, 0);
    // The base marker keeps the full periodic AI out of this synthetic seat:
    // these tests drive its offer actions directly.
    put(
        &mut player.bytes,
        0,
        crate::executable::identity::Controller::Base.vtable(),
    );
    put(&mut player.bytes, 0x154, 1);
    player.bytes[0x1401] = 1;
    player.bytes[0x1df8] = 1;
    player.bytes[0xb4e..0xb50].copy_from_slice(&u16::MAX.to_le_bytes());
    player.bytes[0x1405] = 1;
    put(&mut player.bytes, 8, 0);
    put(&mut player.bytes, 0x658 + 8, 1);
    put(&mut player.bytes, 0x658 + 0x10, 11);
    player.bytes[0x1e04] = u8::from(action == 1);
    put(
        &mut player.bytes,
        0x1e00,
        if action == 0 { 1000 } else { 0 },
    );
    let city = &mut session.world.city;
    let before = city.auction.controller.record;
    let mut arena = 0x100000;
    let mut world = crate::ai_runtime::World {
        building_parameters: city.building_parameters,
        neighbor_cache: &mut city.ai_neighbors,
        ownership_refresh_counter: &mut city.ownership_refresh_counter,
        utility_enabled: [false; 4],
        liquidation_targets: &mut session.roster.liquidation_targets,
        colors: None,
        category_counts: &mut session.roster.category_counts,
        ai_demand_rows: &city.ai_demand.rows,
        active_player_count: 3,
        construction_components: &mut city.construction_components,
        construction_allowance: 0,
        construction_discount: 0.,
        affordability_override: false,
        acquisition_checks: false,
        proposal_identity: &mut session.roster.proposal_identity,
        residents: &city.ledgers.residents,
        commodity_active: [false; 32],
        catalog: &city.catalog.info,
        products: &city.catalog.products,
        commodities: &city.commodities.rows,
        category_footprints: &mut city.category_footprints,
        strategy_time: None,
        ownership_tick: None,
        strategy_mode: 0,
        business_counts: None,
        categories: &mut city.categories,
        buildings: &city.buildings,
        businesses: &mut city.ledgers.businesses,
        ownership: &mut session.roster.ai_ownership,
        removed_business: crate::business_pool::RemovedBusiness::from_live(
            &city.configuration.timetables,
            0,
        ),
        allocation_next: &mut arena,
        message_routing: Some(crate::player_messages::Routing {
            current_player: session.roster.status.current_player,
            network: [connected, connected],
            prior: [0; 48],
        }),
        global_reset: &mut city.ai_demand.ready,
        income: crate::ai_finance::IncomeTotals {
            railroads: [0.; 4],
            utilities: [0.; 4],
        },
        auction: city.auction.message_view(),
        auction_blocked: Some(true),
        auction_guard: city.auction.guard_view(),
        offer_auction: city.auction.offer_view(),
        auction_state: Some(&mut city.auction.controller),
        cash_statuses: &city.objective.cash_statuses,
        computer_players: session.roster.status.ai_count,
    };
    let mut adapter = adapter;
    let mut commands = 0;
    crate::ai_runtime::advance(
        slot,
        &mut session.roster.manager,
        &mut [[0; 0x650]],
        &mut crate::ai_tick::Controls {
            normal_tick: session.world.clock.timing[0],
            day_tick: 0,
            event_gate: false,
        },
        &mut session.roster.scripts,
        &mut crate::script_events::Events::default(),
        image,
        &mut world,
        |call, _, _, world| {
            if let crate::ai_runtime::Call::AuctionCommand {
                descriptor,
                additional_delay,
            } = call
            {
                commands += 1;
                assert_eq!(descriptor[16], 0);
                assert_eq!(additional_delay, 0);
                assert_eq!(crate::player_manager::word(&descriptor, 20), action);
                // The command consumer must see the original retained allocation.
                assert_eq!(world.auction_state.as_deref().unwrap().record, before);
                let (adapter, worker) = adapter.as_mut().unwrap();
                adapter.submit_auction(
                    worker,
                    descriptor,
                    additional_delay,
                    &mut session.queue,
                    world.categories,
                    session.world.clock.timing[0],
                )?;
            }
            Ok(Default::default())
        },
    )
    .unwrap();
    assert!(world.auction_state.is_some());
    if connected {
        assert!(commands <= 1, "AI action submitted more than once");
    } else {
        assert_eq!(commands, 0, "offline actions stay synchronous");
    }
    commands
}

#[test]
fn loopback_auction_prepared_barrier_bid_closure_and_city_resume() {
    connected_auction(None);
}

#[test]
fn live_ai_offer_actions_reach_each_peer_once_and_resume_city() {
    for action in 0..=2 {
        connected_auction(Some(action));
    }
}

fn connected_auction(ai_action: Option<u32>) {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = TestSession::new(&image, &board);
    let mut right = TestSession::new(&image, &board);
    if ai_action.is_some() {
        for session in [&mut left, &mut right] {
            add_ai_participant(session);
        }
    }
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host
        .bind_world(left.world.topology.epoch().serial())
        .unwrap();
    let cb = client
        .bind_world(right.world.topology.epoch().serial())
        .unwrap();
    let mut peers = vec![Some(0), Some(peer)];
    if ai_action.is_some() {
        peers.push(None);
    }
    let mut ha = Adapter::new(hb, true, 0, peers.clone()).unwrap();
    let mut ca = Adapter::new(cb, false, peer, peers.clone()).unwrap();
    let mut hs = Synchronization::new(hb, true, 0, peers.clone()).unwrap();
    let mut cs = Synchronization::new(cb, false, peer, peers).unwrap();
    right.roster.status.current_player = right.roster.manager.players[1].reference;
    for (s, sync) in [(&mut left, &mut hs), (&mut right, &mut cs)] {
        s.world.clock.timing[5] = 1;
        sync.enable(&mut s.tasks).unwrap();
    }
    // Admission and its 120-second announcement both use real authority routing.
    ha.submit_auction(
        &host,
        descriptor(0x1d, false, &[(20, 7), (24, 0), (28, 100)]),
        0,
        &mut left.queue,
        &mut left.world.city.categories,
        100,
    )
    .unwrap();
    // Progress is bounded by frames, not wall time: each loop is one frame for
    // each peer. The wall-clock limit only stops a genuine stall, and is
    // generous because slow CI runners (macOS) manage ~70 frames a second.
    let until = Instant::now() + Duration::from_secs(180);
    let mut held = 0;
    let mut held_tick = None;
    let mut bid = false;
    let mut passed = false;
    let mut closed = None;
    let mut final_withdrawal = false;
    let mut host_action = false;
    loop {
        left.auction_frame(&image, &board, &mut ha, &mut hs, &host, true);
        // A live connected peer which has prepared its room but does not pump
        // synchronization cannot manufacture an acknowledgment for the host.
        let hold = hs.barrier.active && cs.barrier.active && held < 100;
        if hold {
            held += 1;
        }
        right.auction_frame(&image, &board, &mut ca, &mut cs, &client, !hold);
        if hold {
            assert!(hs.barrier.active);
            let tick = *held_tick.get_or_insert(left.world.clock.timing[0]);
            assert_eq!(left.world.clock.timing[0], tick);
            assert_eq!(left.world.city.pause.bytes[2], 1);
        }
        if held == 100
            && !hs.barrier.active
            && !cs.barrier.active
            && !bid
            && crate::player_manager::word(&left.world.city.auction.controller.record, 0x74) == 2
            && crate::player_manager::word(&right.world.city.auction.controller.record, 0x74) == 2
        {
            ca.submit_auction(
                &client,
                descriptor(0x1f, false, &[(20, 0), (24, 1), (28, 500)]),
                0,
                &mut right.queue,
                &mut right.world.city.categories,
                right.world.clock.timing[0],
            )
            .unwrap();
            bid = true;
        }
        if bid
            && !passed
            && [&left, &right].iter().all(|s| {
                crate::player_manager::word(&s.world.city.auction.controller.record, 0x6c) == 500
            })
        {
            if let Some(action) = ai_action {
                let commands = ai_offer_action(&mut left, &image, Some((&mut ha, &host)), action);
                if commands == 0 {
                    assert_eq!(
                        left.world.city.auction.controller.record[..0x78],
                        right.world.city.auction.controller.record[..0x78],
                        "live AI action changed only the authority; client auction is unchanged"
                    );
                }
                assert_eq!(commands, 1);
            } else {
                ha.submit_auction(
                    &host,
                    descriptor(0x1f, false, &[(20, 1), (24, 0)]),
                    0,
                    &mut left.queue,
                    &mut left.world.city.categories,
                    left.world.clock.timing[0],
                )
                .unwrap();
            }
            passed = true;
        }
        if ai_action.is_some()
            && passed
            && !host_action
            && left.applied_auction.iter().any(|a| a[1] == 2)
            && right.applied_auction.iter().any(|a| a[1] == 2)
        {
            ha.submit_auction(
                &host,
                descriptor(
                    0x1f,
                    false,
                    &[(20, if ai_action == Some(0) { 2 } else { 1 }), (24, 0)],
                ),
                0,
                &mut left.queue,
                &mut left.world.city.categories,
                left.world.clock.timing[0],
            )
            .unwrap();
            host_action = true;
        }
        if ai_action == Some(0)
            && host_action
            && !final_withdrawal
            && [&left, &right].iter().all(|s| {
                crate::player_manager::word(&s.world.city.auction.controller.record, 0x6c) == 1000
            })
        {
            ca.submit_auction(
                &client,
                descriptor(0x1f, false, &[(20, 2), (24, 1)]),
                0,
                &mut right.queue,
                &mut right.world.city.categories,
                right.world.clock.timing[0],
            )
            .unwrap();
            final_withdrawal = true;
        }
        if passed
            && left.world.city.categories[7][5] == if ai_action == Some(0) { 3 } else { 2 }
            && right.world.city.categories[7][5] == if ai_action == Some(0) { 3 } else { 2 }
            && left.world.city.auction.controller.active_count == 0
            && right.world.city.auction.controller.active_count == 0
        {
            let ticks =
                *closed.get_or_insert((left.world.clock.timing[0], right.world.clock.timing[0]));
            if left.world.clock.timing[0] > ticks.0 + 30
                && right.world.clock.timing[0] > ticks.1 + 30
            {
                break;
            }
        }
        assert!(
            Instant::now() < until,
            "auction stalled: ticks {:?}, held {held}, bid {bid}, passed {passed}, phases {:?}, active {:?}",
            (left.world.clock.timing[0], right.world.clock.timing[0]),
            (
                crate::player_manager::word(&left.world.city.auction.controller.record, 0x74),
                crate::player_manager::word(&right.world.city.auction.controller.record, 0x74)
            ),
            (hs.barrier.active, cs.barrier.active)
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(held, 100);
    assert!(!hs.barrier.active && !cs.barrier.active);
    assert_eq!(left.world.city.pause.bytes[2], 0);
    assert_eq!(right.world.city.pause.bytes[2], 0);
    assert_eq!(left.world.clock.timing[5], 1);
    assert_eq!(right.world.clock.timing[5], 1);
    assert_eq!(
        left.world.city.categories[7],
        right.world.city.categories[7]
    );
    assert_eq!(
        left.world.city.auction.controller.record[..0x78],
        right.world.city.auction.controller.record[..0x78]
    );
    assert_eq!(
        left.world.city.ledgers.players[1].cash,
        right.world.city.ledgers.players[1].cash
    );
    assert_eq!(
        left.world.city.ledgers.players[1].cash,
        if ai_action == Some(0) { 10000. } else { 9500. }
    );
    if ai_action == Some(0) {
        assert_eq!(left.world.city.ledgers.players[2].cash, 9000.);
    }
    for s in [&left, &right] {
        assert_eq!(s.applied.iter().filter(|k| **k == 0x20).count(), 1);
        if let Some(action) = ai_action {
            assert_eq!(
                s.applied_auction
                    .iter()
                    .filter(|a| a[0] == action && a[1] == 2)
                    .count(),
                1
            );
        }
    }
}

/// The host's request for an unowned block (kind 29 with the host as the
/// initiating bidder) that the client leaves without bidding. Activation
/// (0x464aa0) rotates the opening turn past the requester to the client, and
/// the client's leave hands the turn back to the requester as the last bidder
/// with one eligible participant, so 0x464820 declares it the winner.
#[test]
fn uncontested_host_request_is_awarded_to_the_host_on_both_peers() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = TestSession::new(&image, &board);
    let mut right = TestSession::new(&image, &board);
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host
        .bind_world(left.world.topology.epoch().serial())
        .unwrap();
    let cb = client
        .bind_world(right.world.topology.epoch().serial())
        .unwrap();
    let peers = vec![Some(0), Some(peer)];
    let mut ha = Adapter::new(hb, true, 0, peers.clone()).unwrap();
    let mut ca = Adapter::new(cb, false, peer, peers.clone()).unwrap();
    let mut hs = Synchronization::new(hb, true, 0, peers.clone()).unwrap();
    let mut cs = Synchronization::new(cb, false, peer, peers).unwrap();
    right.roster.status.current_player = right.roster.manager.players[1].reference;
    for (s, sync) in [(&mut left, &mut hs), (&mut right, &mut cs)] {
        s.world.clock.timing[5] = 1;
        sync.enable(&mut s.tasks).unwrap();
    }
    let cash = left.world.city.ledgers.players[0].cash;
    ha.submit_auction(
        &host,
        descriptor(0x1d, false, &[(20, 7), (24, 0), (28, 100)]),
        0,
        &mut left.queue,
        &mut left.world.city.categories,
        100,
    )
    .unwrap();
    let until = Instant::now() + Duration::from_secs(180);
    let mut left_auction = false;
    let mut opened = false;
    let mut closed = None;
    loop {
        left.auction_frame(&image, &board, &mut ha, &mut hs, &host, true);
        right.auction_frame(&image, &board, &mut ca, &mut cs, &client, true);
        let phase = |s: &TestSession| {
            crate::player_manager::word(&s.world.city.auction.controller.record, 0x74)
        };
        if !opened && phase(&left) == 2 && phase(&right) == 2 {
            opened = true;
            // The opening turn is the client's, not the requester's.
            for s in [&left, &right] {
                let record = &s.world.city.auction.controller.record;
                assert_eq!(crate::player_manager::word(record, 0x58), 1);
                assert_eq!(crate::player_manager::word(record, 0x5c), 0);
                assert_eq!(crate::player_manager::word(record, 0x6c), 100);
            }
        }
        if opened && !left_auction && !hs.barrier.active && !cs.barrier.active {
            // The client's leave button (0x414730 button 3, action 2).
            ca.submit_auction(
                &client,
                descriptor(0x1f, false, &[(20, 2), (24, 1)]),
                0,
                &mut right.queue,
                &mut right.world.city.categories,
                right.world.clock.timing[0],
            )
            .unwrap();
            left_auction = true;
        }
        let owner = |s: &TestSession| s.world.city.categories[7][5];
        if left_auction && closed.is_none() && (owner(&left) != 0 || owner(&right) != 0) {
            closed = Some((left.world.clock.timing[0], right.world.clock.timing[0]));
        }
        if closed.is_some()
            && owner(&left) != 0
            && owner(&right) != 0
            && left.world.city.auction.controller.active_count == 0
            && right.world.city.auction.controller.active_count == 0
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "uncontested auction stalled: ticks {:?}, left {left_auction}, phases {:?}, winners {:?}",
            (left.world.clock.timing[0], right.world.clock.timing[0]),
            (phase(&left), phase(&right)),
            (
                crate::player_manager::word(&left.world.city.auction.controller.record, 0x60),
                crate::player_manager::word(&right.world.city.auction.controller.record, 0x60)
            ),
        );
        thread::sleep(Duration::from_millis(2));
    }
    for s in [&left, &right] {
        // Kind 22 carries owner byte winner + 1: the host's row.
        assert_eq!(s.world.city.categories[7][5], 1);
        assert_eq!(s.world.city.ledgers.players[0].cash, cash - 100.);
        assert_eq!(s.applied.iter().filter(|k| **k == 0x20).count(), 1);
    }
    assert_eq!(
        left.world.city.categories[7],
        right.world.city.categories[7]
    );
    assert_eq!(
        left.world.city.auction.controller.record[..0x78],
        right.world.city.auction.controller.record[..0x78]
    );
}

#[test]
fn auction_commands_require_authority_or_the_bound_participant_and_keep_native_timing() {
    let (owner, binding, peer) = owner();
    let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(4)]).unwrap();
    let start = Request::auction(0, 0, descriptor(0x1e, true, &[]), 3000);
    let Message::CommandCommit(commit) = adapter
        .request(&owner, start.clone(), 100, Targets::default())
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(commit.due, 3125);
    assert_eq!(
        crate::network::codec::decode(
            &crate::network::codec::encode(&crate::network::Frame {
                session: [7; 16],
                sequence: 0,
                message: Message::CommandCommit(commit.clone()),
            })
            .unwrap()
        )
        .unwrap()
        .message,
        Message::CommandCommit(commit)
    );
    for request in [
        start,
        Request::auction(1, 0, descriptor(0x20, true, &[]), 0),
        Request::auction(
            2,
            1,
            descriptor(0x1f, false, &[(20, 0), (24, 0), (28, 10)]),
            0,
        ),
        Request::auction(3, 2, descriptor(0x1f, false, &[(20, 4), (24, 3)]), 0),
    ] {
        let admitted = ingress(
            &owner,
            binding,
            peer,
            Message::CommandRequest(request.clone()),
            request.serial,
        )
        .unwrap();
        assert_eq!(
            adapter.receive(&owner, admitted, 101, Targets::default()),
            Err(Error::Peer)
        );
    }
    let bid = Request::auction(
        4,
        2,
        descriptor(0x1f, false, &[(20, 0), (24, 1), (28, 10)]),
        0,
    );
    let admitted = ingress(
        &owner,
        binding,
        peer,
        Message::CommandRequest(bid.clone()),
        4,
    )
    .unwrap();
    let Message::CommandCommit(commit) = adapter
        .receive(&owner, admitted, 101, Targets::default())
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        commit.due, 0,
        "flag-zero bids do not acquire a scheduling lead"
    );
    let replay = ingress(
        &owner,
        binding,
        peer,
        Message::CommandRequest(bid.clone()),
        5,
    )
    .unwrap();
    assert_eq!(
        adapter.receive(&owner, replay, 102, Targets::default()),
        Err(Error::Sequence)
    );
    for action in [5, u32::MAX] {
        let bad = Request::auction(5, 2, descriptor(0x1f, false, &[(20, action), (24, 1)]), 0);
        assert_eq!(bad.validate(), Err(Error::Row));
    }
    let mut delayed_bid = bid;
    delayed_bid.payload[16] = 1;
    assert_eq!(delayed_bid.validate(), Err(Error::Row));
    let mut truncated = Request::auction(5, 0, descriptor(0x1e, true, &[]), 0);
    truncated.payload.pop();
    assert_eq!(truncated.validate(), Err(Error::Unsupported));
    let unsold = Request::auction(5, 0, descriptor(0x16, true, &[(20, 100), (24, 7)]), 0);
    assert_eq!(adapter.authorize_auction(0, &unsold), Ok(()));
    assert_eq!(adapter.authorize_auction(4, &unsold), Err(Error::Peer));
}

#[test]
fn only_the_authority_can_withdraw_a_departed_human_bidder() {
    let (_, binding, departing) = owner();
    let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(4), Some(5)]).unwrap();
    let withdrawal = Request::auction(0, 2, descriptor(0x1f, false, &[(20, 2), (24, 1)]), 0);
    assert_eq!(adapter.authorize_auction(0, &withdrawal), Err(Error::Peer));
    adapter.lose(binding, departing).unwrap();
    assert_eq!(adapter.authorize_auction(0, &withdrawal), Ok(()));
    assert_eq!(adapter.authorize_auction(5, &withdrawal), Err(Error::Peer));
    for action in [0, 1] {
        let request = Request::auction(0, 2, descriptor(0x1f, false, &[(20, action), (24, 1)]), 0);
        assert_eq!(adapter.authorize_auction(0, &request), Err(Error::Peer));
    }
    let live = Request::auction(0, 3, descriptor(0x1f, false, &[(20, 2), (24, 2)]), 0);
    assert_eq!(adapter.authorize_auction(0, &live), Err(Error::Peer));
    let mut wrong_owner = withdrawal.clone();
    wrong_owner.owner = 3;
    assert_eq!(adapter.authorize_auction(0, &wrong_owner), Err(Error::Peer));
    adapter.requests[0] = Some(withdrawal.serial);
    assert_eq!(
        adapter.authorize_auction(0, &withdrawal),
        Err(Error::Sequence)
    );
}

#[test]
fn offline_auction_room_keeps_local_activation_and_closure_unpaused() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let mut messages = crate::player_messages::Context {
        arena: crate::player_messages::Arena { next: 0x100000 },
        current_player: session.roster.status.current_player,
        network: [false, false],
        prior: [0; 48],
    };
    let mut deck = crate::event_cards::Deck::new([0; 3]);
    let mut utilities = economy::Utilities::new([0; 4]);
    let mut runtime = live_commands::Runtime {
        city: &mut session.world.city,
        roster: &mut session.roster,
        population: &mut session.population,
        utilities: &mut utilities,
        board: &board,
        event_cards: &mut deck,
        message_context: &mut messages,
    };
    let mut outgoing = vec![];
    let mut prepared = false;
    runtime
        .apply_with_announcement(
            &live_commands::Command::Auction {
                descriptor: descriptor(0x1d, false, &[(20, 7), (24, 0), (28, 100)]),
            },
            &mut live_commands::CommandContext {
                image: &image,
                clock: &mut session.world.clock,
                accounting_enabled: true,
                notifications: false,
                tutorial_state: 0,
                network_enabled: false,
                network_override: false,
                utility_factor: 0.,
            },
            &mut TestGeometry,
            None,
            |e, _| auction_event(e, &mut outgoing, &mut prepared).map(|_| ()),
        )
        .unwrap();
    let camera: [u8; 196] = std::array::from_fn(|i| (i as u8).wrapping_mul(37));
    let mut camera_reads = Vec::new();
    let mut normal_speed = 0;
    runtime
        .auction_phase(
            &descriptor(0x1e, true, &[]),
            &mut session.world.clock,
            [false, false],
            |e, _| {
                if let live_commands::Event::AuctionActivation(
                    crate::ai_messages::offers::auction::activation::Call::CameraWord(index),
                ) = e
                {
                    camera_reads.push(index);
                    return Ok(crate::player_manager::word(&camera, usize::from(index) * 4));
                }
                if matches!(
                    e,
                    live_commands::Event::AuctionActivation(
                        crate::ai_messages::offers::auction::activation::Call::NormalSpeed
                    )
                ) {
                    normal_speed += 1;
                }
                auction_event(e, &mut outgoing, &mut prepared)
            },
        )
        .unwrap();
    assert_eq!(camera_reads, (0..49).collect::<Vec<_>>());
    assert_eq!(
        &runtime.city.auction.controller.record[0x8c..0x150],
        &camera
    );
    auction_camera_save_round_trip(&mut runtime.city.auction, &camera);
    assert_eq!(normal_speed, 1);
    assert!(!prepared);
    assert!(!runtime.city.pause.has_reason());
    for d in [
        descriptor(0x1f, false, &[(20, 0), (24, 1), (28, 500)]),
        descriptor(0x1f, false, &[(20, 1), (24, 0)]),
        descriptor(0x20, true, &[]),
    ] {
        runtime
            .auction_phase(&d, &mut session.world.clock, [false, false], |e, _| {
                auction_event(e, &mut outgoing, &mut prepared)
            })
            .unwrap();
    }
    assert_eq!(runtime.city.auction.controller.active_count, 0);
    assert_eq!(
        &runtime.city.auction.controller.record[0x8c..0x150],
        &camera
    );
    assert_eq!(session.world.clock.timing[5], 1);
    assert!(!runtime.city.pause.has_reason());
    assert!(!prepared);
    assert_eq!(
        outgoing
            .iter()
            .filter(|(d, _)| crate::player_manager::word(d, 4) == 0x16)
            .count(),
        1
    );
}

#[test]
fn auction_closure_deferred_by_an_inherited_deadline_keeps_its_phase_order() {
    let (host, client, peer) = worker::tests::playing_pair(false);
    let binding = host.bind_world(1).unwrap();
    client.bind_world(1).unwrap();
    let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(peer)]).unwrap();
    adapter.deadline = 125;
    adapter.inherited_deadline = Some(125);
    let mut queue = live_commands::Queue::default();
    let mut categories = [[0; 380]; 52];
    adapter
        .submit_auction(
            &host,
            descriptor(0x20, true, &[]),
            0,
            &mut queue,
            &mut categories,
            100,
        )
        .unwrap();
    adapter
        .submit_auction(
            &host,
            descriptor(0x1f, false, &[(20, 4), (24, 5)]),
            0,
            &mut queue,
            &mut categories,
            100,
        )
        .unwrap();
    assert!(adapter.auction_control_pending());
    assert!(queue.snapshot().unwrap().is_empty());
    adapter
        .pump(
            &host,
            101,
            &mut queue,
            &mut categories,
            Targets::default(),
            &mut crate::pause::State::default(),
            &mut [],
        )
        .unwrap();
    assert!(!adapter.auction_control_pending());
    assert_eq!(adapter.next_commit, 2);
    assert_eq!(adapter.next_enqueued, 2);
    let until = Instant::now() + Duration::from_secs(10);
    let mut commits = vec![];
    while commits.len() < 2 {
        if let Some(Gameplay::Frame(ingress)) = client.poll_gameplay()
            && let Message::CommandCommit(commit) = ingress.message
        {
            commits.push(commit);
        }
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        commits
            .iter()
            .map(|c| (c.order, c.request.serial, c.request.kind, c.due))
            .collect::<Vec<_>>(),
        [(0, 0, 0x20, 126), (1, 1, 0x1f, 0)]
    );
}

// Use the native writer and loader used by Session, without original assets.
fn auction_camera_save_round_trip(
    auction: &mut crate::ai_messages::offers::auction::State,
    camera: &[u8; 196],
) {
    use crate::{
        auction_restore,
        save::{SaveFile, writer},
    };
    let mut categories = [[0; 380]; 52];
    let bytes = writer::encode(
        &mut writer::State {
            compatibility: &[0; 40],
            level: 0,
            difficulty: 0,
            current_cash: 0.,
            players: &[],
            businesses: &[],
            buildings: &[],
            building_base: 0,
            building_sentinel_next: 0,
            categories: &mut categories,
            residents: &[],
            cameras: &[[0; 196]; 2],
            calendar: [0; 5],
            timing: [0; 6],
            pending: &[0; 3588],
            resident_accounts: &[],
            scheduled: &[],
            auction: Some(writer::Auction {
                record: &mut auction.controller.record,
                countdown: 0,
            }),
            objective: &[0; 60],
            business_info: &[[0; 116]; 45],
            commodities: &[[0; 28]; 32],
            history: &[0; 0x10f44],
            session_option_word: 0,
        },
        0x8000,
        [0; 4],
    )
    .unwrap();
    let save = SaveFile::parse(&bytes).unwrap();
    let saved = save.auction().unwrap().unwrap();
    assert_eq!(&saved[0x8c..0x150], camera);
    for (index, expected) in camera.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(&saved[0x8c + index * 4..0x90 + index * 4], expected);
    }
    let mut restored = crate::ai_messages::offers::auction::State::default();
    restored.controller.active_count = 1;
    auction_restore::restore(
        saved,
        &mut restored,
        &mut categories,
        &[1, 1],
        0,
        1,
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(&restored.controller.record[0x8c..0x150], camera);
}

fn bidding_room(session: &mut TestSession) {
    let controller = &mut session.world.city.auction.controller;
    controller.reference = 0x700000;
    controller.active_count = 1;
    controller.record[0x7d] = 1;
    for participant in 0..session.roster.manager.players.len() {
        controller.record[participant * 12 + 8] = 1;
    }
    for (at, value) in [
        (0x50, u32::MAX),
        (0x54, 0),
        (0x58, 1),
        (0x5c, 0),
        (0x60, u32::MAX),
        (0x68, 50),
        (0x6c, 500),
        (0x74, 2),
    ] {
        put(&mut controller.record, at, value);
    }
}

#[test]
fn offline_ai_offer_actions_still_apply_synchronously() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    for action in 0..=2 {
        let mut session = TestSession::new(&image, &board);
        bidding_room(&mut session);
        let mut expected: [u8; 128] = session.world.city.auction.controller.record[..128]
            .try_into()
            .unwrap();
        crate::ai_messages::offers::auction::apply(
            crate::ai_messages::offers::auction::Command {
                action,
                participant: 1,
                amount: if action == 0 { 1000 } else { 0 },
            },
            &mut expected,
            2,
            true,
            |_, _| Ok(()),
        )
        .unwrap();
        ai_offer_action(&mut session, &image, None, action);
        assert_eq!(
            session.world.city.auction.controller.record[..128],
            expected
        );
        assert!(session.queue.snapshot().unwrap().is_empty());
    }
}

#[test]
fn hostile_client_auction_actions_do_not_change_or_end_the_host_game() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host
        .bind_world(session.world.topology.epoch().serial())
        .unwrap();
    let cb = client
        .bind_world(session.world.topology.epoch().serial())
        .unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(peer), None]).unwrap();
    let mut serial = 0;
    // Missing, closed and live rooms. The transport remains live after every
    // rejection; we deliberately do not run the hostile client's adapter.
    for phase in [None, Some(3), Some(2)] {
        if let Some(phase) = phase {
            bidding_room(&mut session);
            put(
                &mut session.world.city.auction.controller.record,
                0x74,
                phase,
            );
        }
        let before = session.world.city.auction.controller.record;
        let start = session.world.clock.timing[0];
        for (action, participant, amount) in [
            (0, 2, 1000),
            (1, 2, 0),
            (2, 2, 0),
            (0, u32::MAX, 1000),
            (0, 5, 1000),
            (0, 1, u32::MAX),
            (0, 1, 0),
            (0, 1, 500),
            (1, 0, 0),
        ] {
            serial += 1;
            client
                .send_gameplay(
                    cb,
                    None,
                    Message::CommandRequest(Request::auction(
                        serial,
                        if participant == 2 { 3 } else { 2 },
                        descriptor(
                            0x1f,
                            false,
                            &[(20, action), (24, participant), (28, amount)],
                        ),
                        0,
                    )),
                )
                .unwrap();
        }
        if phase != Some(2) {
            // Well-shaped commands from the correct human still require a
            // live bidding room at consumption.
            for action in 0..=2 {
                serial += 1;
                client
                    .send_gameplay(
                        cb,
                        None,
                        Message::CommandRequest(Request::auction(
                            serial,
                            2,
                            descriptor(0x1f, false, &[(20, action), (24, 1), (28, 1000)]),
                            0,
                        )),
                    )
                    .unwrap();
            }
        }
        worker::tests::gameplay_fence(&client, cb, &host);
        adapter
            .pump(
                &host,
                start,
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
        session.receive_ready(&image, &board, &mut adapter);
        for _ in 0..5 {
            session.tick(&image, &board);
        }
        assert_eq!(session.world.city.auction.controller.record, before);
        assert!(session.world.clock.timing[0] > start);
        assert!(!session.controls.abort);
        host.validate_binding(hb).unwrap();
    }
}

/// Issue 1295: a bid further above the price than any button reaches.
#[test]
fn a_bid_no_button_makes_is_ignored() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, client, peer) = worker::tests::playing_pair(false);
    let epoch = session.world.topology.epoch().serial();
    let hb = host.bind_world(epoch).unwrap();
    let cb = client.bind_world(epoch).unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(peer), None]).unwrap();
    bidding_room(&mut session);
    let price = |session: &TestSession| {
        crate::player_manager::word(&session.world.city.auction.controller.record, 0x6c)
    };
    for (serial, amount, expected) in [(1, i32::MAX as u32, 500), (2, 1001, 500), (3, 1000, 1000)] {
        client
            .send_gameplay(
                cb,
                None,
                Message::CommandRequest(Request::auction(
                    serial,
                    2,
                    descriptor(0x1f, false, &[(20, 0), (24, 1), (28, amount)]),
                    0,
                )),
            )
            .unwrap();
        worker::tests::gameplay_fence(&client, cb, &host);
        let start = session.world.clock.timing[0];
        adapter
            .pump(
                &host,
                start,
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
        session.receive_ready(&image, &board, &mut adapter);
        for _ in 0..5 {
            session.tick(&image, &board);
        }
        assert_eq!(price(&session), expected, "bid {amount}");
    }
}

#[test]
fn repeated_client_passes_and_withdrawals_rotate_on_every_peer() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    for action in [1, 2] {
        let mut sessions = [
            TestSession::new(&image, &board),
            TestSession::new(&image, &board),
        ];
        for session in &mut sessions {
            add_ai_participant(session);
            bidding_room(session);
        }
        let mut expected: [u8; 128] = sessions[0].world.city.auction.controller.record[..128]
            .try_into()
            .unwrap();
        for _ in 0..2 {
            crate::ai_messages::offers::auction::apply(
                crate::ai_messages::offers::auction::Command {
                    action,
                    participant: 1,
                    amount: 0,
                },
                &mut expected,
                3,
                true,
                |_, _| Ok(()),
            )
            .unwrap();
        }
        assert_eq!(crate::player_manager::word(&expected, 0x58), 0);
        assert_eq!(
            crate::player_manager::word(&expected, 0x64),
            if action == 1 { 2 } else { 0 }
        );
        let (host, client, peer) = worker::tests::playing_pair(false);
        let hb = host
            .bind_world(sessions[0].world.topology.epoch().serial())
            .unwrap();
        let cb = client
            .bind_world(sessions[1].world.topology.epoch().serial())
            .unwrap();
        let peers = vec![Some(0), Some(peer), None];
        let mut adapters = [
            Adapter::new(hb, true, 0, peers.clone()).unwrap(),
            Adapter::new(cb, false, peer, peers).unwrap(),
        ];
        // Both ordinary clicks leave the client's controller untouched until
        // the host reply arrives. The second command is a new request serial.
        let before = sessions[1].world.city.auction.controller.record;
        for _ in 0..2 {
            let session = &mut sessions[1];
            adapters[1]
                .submit_auction(
                    &client,
                    descriptor(0x1f, false, &[(20, action), (24, 1)]),
                    0,
                    &mut session.queue,
                    &mut session.world.city.categories,
                    100,
                )
                .unwrap();
        }
        assert_eq!(sessions[1].world.city.auction.controller.record, before);
        let until = Instant::now() + Duration::from_secs(30);
        while sessions
            .iter()
            .any(|s| s.world.city.auction.controller.record[..128] != expected)
        {
            for ((session, adapter), worker) in
                sessions.iter_mut().zip(&mut adapters).zip([&host, &client])
            {
                adapter
                    .pump(
                        worker,
                        session.world.clock.timing[0],
                        &mut session.queue,
                        &mut session.world.city.categories,
                        Targets::default(),
                        &mut session.world.city.pause,
                        &mut session.tasks,
                    )
                    .unwrap();
                session.receive_ready(&image, &board, adapter);
                session.tick(&image, &board);
            }
            assert!(
                Instant::now() < until,
                "repeated auction commands did not arrive"
            );
            thread::sleep(Duration::from_millis(2));
        }
        for session in &sessions {
            assert_eq!(
                session.world.city.auction.controller.record[..128],
                expected
            );
            assert_eq!(session.network_ended, 0);
            assert!(!session.controls.abort);
        }
    }
}

#[test]
fn pass_and_withdraw_floods_cannot_reopen_results_or_underflow_passes() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    for host in [true, false] {
        for action in [1, 2] {
            let mut session = TestSession::new(&image, &board);
            bidding_room(&mut session);
            put(
                &mut session.world.city.auction.controller.record,
                0x5c,
                u32::MAX,
            );
            if action == 2 {
                // A withdrawn row can still submit passes in the original.
                // Withdrawing the remaining row must settle rather than wrap.
                session.world.city.auction.controller.record[8] = 0;
                put(&mut session.world.city.auction.controller.record, 0x64, 2);
            }
            let mut messages = crate::player_messages::Context {
                arena: crate::player_messages::Arena { next: 0x10000 },
                current_player: session.roster.status.current_player,
                network: [true, host],
                prior: [0; 48],
            };
            let mut utilities = economy::Utilities::new([0; 4]);
            let mut runtime = live_commands::Runtime {
                city: &mut session.world.city,
                roster: &mut session.roster,
                population: &mut session.population,
                utilities: &mut utilities,
                board: &board,
                event_cards: &mut session.deck,
                message_context: &mut messages,
            };
            for _ in 0..64 {
                runtime
                    .auction_phase(
                        &descriptor(0x1f, false, &[(20, action), (24, 1)]),
                        &mut session.world.clock,
                        [true, host],
                        |_, _| Ok(0),
                    )
                    .unwrap();
            }
            assert_eq!(runtime.city.auction.controller.record[0x70], 1);
            assert_eq!(
                crate::player_manager::word(&runtime.city.auction.controller.record, 0x64),
                if action == 1 { 2 } else { 0 }
            );
            let result = runtime.city.auction.controller.record;
            // Neither more passes nor withdrawals can mutate a pending result
            // or reset its timeout while the authority publishes phase 4/5.
            for phase in [2, 4, 5] {
                put(&mut runtime.city.auction.controller.record, 0x74, phase);
                put(&mut runtime.city.auction.controller.record, 0x78, 100);
                let before = runtime.city.auction.controller.record;
                for action in [0, 1, 2] {
                    runtime
                        .auction_phase(
                            &descriptor(0x1f, false, &[(20, action), (24, 1), (28, 1000)]),
                            &mut session.world.clock,
                            [true, host],
                            |_, _| Ok(0),
                        )
                        .unwrap();
                }
                assert_eq!(runtime.city.auction.controller.record, before);
            }
            assert_eq!(
                runtime.city.auction.controller.record[..0x74],
                result[..0x74]
            );
        }
    }
}

fn add_ai_participant(session: &mut TestSession) {
    let mut ai = player_manager::Player {
        reference: 0x3000,
        bytes: session.roster.manager.players[0].bytes.clone(),
        auxiliaries: vec![],
    };
    ai.bytes.resize(0x1e50, 0);
    ai.bytes[0x1bc] = 2;
    put(&mut ai.bytes, 0x154, 1);
    session.roster.manager.players.push(ai);
    session
        .roster
        .collect_accounts(&mut session.world.city)
        .unwrap();
}

#[test]
fn promoted_authority_carries_live_ai_offer_actions() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    add_ai_participant(&mut session);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    let (host, client, peer) = worker::tests::playing_pair(false);
    host.bind_world(session.world.topology.epoch().serial())
        .unwrap();
    let binding = client
        .bind_world(session.world.topology.epoch().serial())
        .unwrap();
    let owners = vec![Some(0), Some(peer), None];
    let mut link = crate::network::SessionLink {
        binding,
        commands: Adapter::new(binding, false, peer, owners.clone()).unwrap(),
        synchronization: Synchronization::new(binding, false, peer, owners).unwrap(),
        worker: client,
    };
    drop(host);
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        link.commands
            .pump(
                &link.worker,
                session.world.clock.timing[0],
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
        if link.commands.take_promotion() {
            break;
        }
        assert!(Instant::now() < until, "authority handoff stalled");
        thread::sleep(Duration::from_millis(2));
    }
    crate::session::tick::promote_connection(
        &mut link,
        &mut session.world.city.pause,
        &mut session.tasks,
    )
    .unwrap();
    assert!(link.commands.is_host());
    for action in 0..=2 {
        bidding_room(&mut session);
        put(&mut session.world.city.auction.controller.record, 0x58, 2);
        let mut expected: [u8; 128] = session.world.city.auction.controller.record[..128]
            .try_into()
            .unwrap();
        crate::ai_messages::offers::auction::apply(
            crate::ai_messages::offers::auction::Command {
                action,
                participant: 2,
                amount: if action == 0 { 1000 } else { 0 },
            },
            &mut expected,
            3,
            true,
            |_, _| Ok(()),
        )
        .unwrap();
        assert_eq!(
            ai_offer_action(
                &mut session,
                &image,
                Some((&mut link.commands, &link.worker)),
                action
            ),
            1
        );
        session.receive_ready(&image, &board, &mut link.commands);
        for _ in 0..5 {
            session.tick(&image, &board);
        }
        assert_eq!(
            session.world.city.auction.controller.record[..128],
            expected
        );
        assert!(session.queue.snapshot().unwrap().is_empty());
    }
}

#[test]
fn loopback_zero_due_actions_apply_while_paused_without_draining_timed_work() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = TestSession::new(&image, &board);
    let mut right = TestSession::new(&image, &board);
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host
        .bind_world(left.world.topology.epoch().serial())
        .unwrap();
    let cb = client
        .bind_world(right.world.topology.epoch().serial())
        .unwrap();
    let owners = vec![Some(0), Some(peer)];
    let mut ha = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut ca = Adapter::new(cb, false, peer, owners).unwrap();
    for (s, a) in [(&mut left, &mut ha), (&mut right, &mut ca)] {
        a.admit_deadline(0, 124).unwrap();
        s.controls.network_override = a.is_host();
        s.world.city.pause.bytes[2] = 1;
        s.queue.restore_queued(
            live_commands::Command::PropertyTransfer {
                category: 9,
                owner: 1,
                amount: 13,
            },
            scheduler::ClockDomain::Total,
            100,
            100,
            false,
        );
    }
    for (action, participant, amount) in [(0, 1, 1000), (1, 1, 0), (2, 1, 0), (3, 0, 0), (4, 4, 0)]
    {
        for s in [&mut left, &mut right] {
            s.world.city.auction.controller.record.fill(0);
            bidding_room(s);
        }
        let d = descriptor(
            0x1f,
            false,
            &[(20, action), (24, participant), (28, amount)],
        );
        let (adapter, worker, s) = if action <= 2 {
            (&mut ca, &client, &mut right)
        } else {
            (&mut ha, &host, &mut left)
        };
        adapter
            .submit_auction(
                worker,
                d,
                0,
                &mut s.queue,
                &mut s.world.city.categories,
                100,
            )
            .unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        let mut applied = [false; 2];
        while !applied.into_iter().all(|done| done) {
            for (i, (a, w, s)) in [(&mut ha, &host, &mut left), (&mut ca, &client, &mut right)]
                .into_iter()
                .enumerate()
            {
                a.pump(
                    w,
                    100,
                    &mut s.queue,
                    &mut s.world.city.categories,
                    Targets::default(),
                    &mut s.world.city.pause,
                    &mut s.tasks,
                )
                .unwrap();
                if let Some(command) = a.take_late_ready() {
                    assert!(!applied[i], "immediate command replayed");
                    s.receive_command(&image, &board, command);
                    applied[i] = true;
                }
                assert!(!a.late_notice.is_waiting());
                assert_eq!(s.world.clock.timing[0], 100);
                assert_eq!(s.world.city.pause.bytes[2], 1);
                assert_eq!(s.world.city.categories[9][5], 0);
                assert_eq!(
                    s.queue.snapshot().unwrap().len(),
                    1,
                    "immediate command entered the timed queue"
                );
            }
            assert!(
                Instant::now() < until,
                "paused immediate action {action} was not dispatched: {applied:?}"
            );
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            left.world.city.auction.controller.record,
            right.world.city.auction.controller.record
        );
        let state = &left.world.city.auction.controller.record;
        match action {
            0 => assert_eq!(player_manager::word(state, 0x6c), 1000),
            1 => assert_eq!(player_manager::word(state, 0x64), 1),
            2 => assert_eq!(state[20], 0),
            3 => assert_eq!(
                state[player_manager::word(state, 0x58) as usize * 12 + 8],
                0
            ),
            4 => assert_eq!(player_manager::word(state, 0x74), 4),
            _ => unreachable!(),
        }
    }
    host.leave();
    client.leave();
}
