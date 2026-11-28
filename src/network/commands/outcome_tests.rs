//! A connected game's result (0x4896e0 -> 0x489df0 -> 0x450490). Only the
//! authority evaluates objectives; it commits the winner's status and each
//! loser's removal at Total+25, and every peer applies them at that tick.
use super::*;
use std::{
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(60);
/// A periodic objective tick (`T % 50`) whose Total+25 is the 125 ceiling.
const EVALUATED: u32 = 100;
const DUE: u32 = EVALUATED + 25;

/// Sales objective (kind 6, read from +0x1b4 with no metric query): the host
/// player 0 has sold 600 of a 500 target, the client player 1 nothing.
fn sales_race(
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
    current: usize,
) -> TestSession {
    let mut session = TestSession::new(image, board);
    session.world.city.objective.kind = 6;
    session.world.city.objective.target = 500.;
    put(&mut session.roster.manager.players[0].bytes, 0x1b4, 600);
    session
        .roster
        .collect_accounts(&mut session.world.city)
        .unwrap();
    session.roster.status.current_player = session.roster.manager.players[current].reference;
    session.world.clock.timing[0] = EVALUATED;
    session
}

/// Run the periodic objective evaluation as a connected peer does, and send
/// what it produces through `send_outcome`. Returns the status and removal
/// commands and the player messages it routed.
fn evaluate(
    session: &mut TestSession,
    image: &crate::pe::PeImage<'_>,
    host: bool,
) -> (
    Vec<live_commands::Command>,
    Vec<crate::player_messages::Route>,
) {
    let mut messages = crate::player_messages::Context {
        arena: crate::player_messages::Arena { next: 0x10000 },
        current_player: session.roster.status.current_player,
        network: [true, host],
        prior: [0; 48],
    };
    let (mut commands, mut routes) = (Vec::new(), Vec::new());
    session
        .roster
        .evaluate_objective(
            &mut session.world.city,
            image,
            0x591318,
            &mut crate::objective_tick::Controls {
                network_enabled: true,
                network_override: host,
                mode: 2,
                year: 0,
                day: 0,
            },
            |event, _, manager, _| {
                live_commands::send_outcome(
                    event,
                    manager,
                    &mut messages,
                    |event| {
                        if let live_commands::Event::PlayerMessageRoute { route, .. } = event {
                            routes.push(route);
                        }
                        Ok(())
                    },
                    |command| {
                        commands.push(command);
                        Ok(())
                    },
                )
            },
        )
        .unwrap();
    (commands, routes)
}

fn name(command: &live_commands::Command) -> String {
    match command {
        live_commands::Command::OutcomeNotice { player, reason } => {
            format!("status {player} {reason}")
        }
        live_commands::Command::Eliminate { slot } => format!("removal {slot}"),
        _ => "other".into(),
    }
}

/// (kind, due) of each queued command, in queue order.
fn queued(session: &TestSession) -> Vec<(String, u32)> {
    session
        .queue
        .snapshot()
        .unwrap()
        .iter()
        .map(|(_, due, _, _, command)| (name(command), *due))
        .collect()
}

#[test]
fn host_win_commits_status_and_removal_applied_on_both_peers_at_the_same_tick() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    // Each peer's current player is its own row.
    let mut left = sales_race(&image, &board, 0);
    let mut right = sales_race(&image, &board, 1);
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(peer)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(cb, false, peer, owners).unwrap();

    // The client sees the same sales but never evaluates: no status, no
    // removal, no notice, and its reached bytes stay clear (0x4896e0 returns
    // at once off the authority).
    let (commands, routes) = evaluate(&mut right, &image, false);
    assert!(commands.is_empty() && routes.is_empty());
    assert_eq!(right.world.city.objective.reached, [0; 6]);

    // The host: winner 0 with status 2, then the loser's notice (message 45)
    // and removal.
    let (commands, routes) = evaluate(&mut left, &image, true);
    assert_eq!(
        commands.iter().map(name).collect::<Vec<_>>(),
        ["status 0 2", "removal 1"]
    );
    assert_eq!(routes.len(), 1);
    assert_eq!(left.world.city.objective.reached[0], 1);
    for command in commands {
        authority
            .submit(
                &host,
                command,
                &mut left.queue,
                &mut left.world.city.categories,
                Targets::default(),
                EVALUATED,
            )
            .unwrap();
    }
    let expected = vec![
        ("status 0 2".to_string(), DUE),
        ("removal 1".to_string(), DUE),
    ];
    assert_eq!(queued(&left), expected);
    let limit = Instant::now() + WAIT;
    while queued(&right) != expected {
        replica
            .pump(
                &client,
                EVALUATED,
                &mut right.queue,
                &mut right.world.city.categories,
                Targets::default(),
                &mut right.world.city.pause,
                &mut right.tasks,
            )
            .unwrap();
        assert!(Instant::now() < limit, "{:?}", queued(&right));
        thread::sleep(Duration::from_millis(5));
    }
    // A client cannot mint a status of its own.
    assert_eq!(
        replica
            .submit(
                &client,
                live_commands::Command::OutcomeNotice {
                    player: 1,
                    reason: 2,
                },
                &mut right.queue,
                &mut right.world.city.categories,
                Targets::default(),
                EVALUATED,
            )
            .unwrap_err(),
        Error::Peer.to_string()
    );

    for session in [&mut left, &mut right] {
        while session.world.clock.timing[0] < DUE {
            assert!(!session.world.pause.has_reason());
            assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
            session.tick(&image, &board);
        }
        assert_eq!(session.world.clock.timing[0], DUE);
        assert!(session.queue.snapshot().unwrap().is_empty());
        // The result dialog paused the game; the loser is out.
        assert!(session.world.pause.has_reason());
        let loser = &session.roster.manager.players[1].bytes;
        assert_eq!(loser[0x10], 0);
        assert_eq!(player_manager::word(loser, 0x154), 2);
        assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
    }
    // Only the losing client's own removal ends its network (0x4e1db0).
    assert_eq!((left.network_ended, right.network_ended), (0, 1));
    assert_eq!(left.world.city.categories, right.world.city.categories);
    assert_eq!(left.roster.manager.bytes, right.roster.manager.bytes);
    let rows = |s: &TestSession| {
        s.roster
            .manager
            .players
            .iter()
            .map(|p| p.bytes.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&left), rows(&right));
}

#[test]
fn every_status_the_authority_sends_has_a_network_form() {
    for status in 0..=4 {
        let request = Request::player_status(7, 2, status);
        assert_eq!(request.player_status_payload(), Ok((2, status)));
    }
    assert_eq!(
        Request::player_status(7, 2, 5).player_status_payload(),
        Err(Error::Row)
    );
}
