//! Synthetic ingress timelines over the real adapter and loopback transport.
use super::*;
use crate::{live_commands, network::lobby::worker, player_manager::put};
use std::time::{Duration, Instant};

struct Peer {
    adapter: Adapter,
    queue: live_commands::Queue,
    categories: [[u8; 380]; 52],
    pause: crate::pause::State,
    tasks: Vec<[u8; 20]>,
}
impl Peer {
    fn new(adapter: Adapter) -> Self {
        Self {
            adapter,
            queue: Default::default(),
            categories: [[0; 380]; 52],
            pause: Default::default(),
            tasks: crate::timers::startup_tasks([0; 20]),
        }
    }
    fn poll(&mut self, worker: &worker::Handle, tick: u32, maintenance: bool) {
        self.adapter
            .poll(
                worker,
                tick,
                &mut self.queue,
                &mut self.categories,
                Targets::default(),
                &mut self.pause,
                &mut self.tasks,
                maintenance,
            )
            .unwrap();
    }
    fn accept(&mut self, worker: &worker::Handle, tick: u32, category: u32) {
        let live_commands::Command::Auction { descriptor } = acceptance(category) else {
            unreachable!()
        };
        self.adapter
            .submit_offer_acceptance(
                worker,
                descriptor,
                0,
                &mut self.queue,
                &mut self.categories,
                tick,
            )
            .unwrap();
    }
    fn stamped(&self) -> Vec<(u32, u32)> {
        self.queue
            .snapshot()
            .unwrap()
            .into_iter()
            .map(|(_, due, _, _, command)| {
                let live_commands::Command::Auction { descriptor } = command else {
                    panic!("expected an offer acceptance")
                };
                (due, crate::player_manager::word(descriptor, 20))
            })
            .collect()
    }
}
fn acceptance(category: u32) -> live_commands::Command {
    let mut descriptor = [0; 52];
    put(&mut descriptor, 4, 0x1d);
    descriptor[16] = 1;
    put(&mut descriptor, 20, category);
    put(&mut descriptor, 24, u32::MAX); // City offer; accepted by the local row.
    live_commands::Command::Auction { descriptor }
}
/// Submit through the client adapter, then use the retained ordered transport
/// directly so a following barrier proves the request is in the host FIFO.
/// This avoids relying on sleeps to assert that an unpumped request arrived.
fn received_acceptance(
    client: &worker::Handle,
    replica: &mut Peer,
    host: &worker::Handle,
    tick: u32,
    category: u32,
) {
    let live_commands::Command::Auction { descriptor } = acceptance(category) else {
        unreachable!()
    };
    let serial = replica.adapter.next_serial().unwrap();
    let request = Request::auction(serial, 2, descriptor, 0);
    let message = replica
        .adapter
        .request(client.gameplay_owner(), request, tick, Targets::default())
        .unwrap();
    let owner = client.gameplay_owner();
    let connection = {
        let state = owner.lock().unwrap();
        Connection {
            attempt: replica.adapter.binding.attempt(),
            slot: 0,
            identity: state.peers[0].as_ref().unwrap().identity,
        }
    };
    owner.send_reliable(connection, message).unwrap();
    client
        .send_synchronization(
            replica.adapter.binding,
            None,
            Message::Barrier {
                sender: 1,
                complete: 0,
            },
        )
        .unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(marker) = host.poll_synchronization() {
            assert!(matches!(marker.message, Message::Barrier { .. }));
            break;
        }
        assert!(Instant::now() < until, "request did not reach the host");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn ingress_timeline(grant_tick: bool) {
    let (host, client, slot) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(slot)];
    let mut left = Peer::new(Adapter::new(hb, true, 0, owners.clone()).unwrap());
    let mut right = Peer::new(Adapter::new(cb, false, slot, owners).unwrap());
    let expected = if grant_tick {
        // Timeline 2: publish the ceiling, admit the already-received client
        // acceptance at maintenance, then accept locally on the very same tick.
        left.adapter.grant(&host, 10025).unwrap();
        received_acceptance(&client, &mut right, &host, 10025, 8);
        left.poll(&host, 10025, true);
        left.accept(&host, 10025, 7);
        vec![(10050, 8), (10050, 7)]
    } else {
        // Timeline 1: maintenance at 10000 and 10005; arrival at 10001 and
        // the host's acceptance at 10003. Only the local decision stamps now.
        left.poll(&host, 10000, true);
        received_acceptance(&client, &mut right, &host, 10001, 8);
        for tick in 10001..=10003 {
            left.poll(&host, tick, false);
            assert!(left.stamped().is_empty());
        }
        left.accept(&host, 10003, 7);
        assert_eq!(left.stamped(), [(10028, 7)]);
        left.poll(&host, 10005, true);
        vec![(10028, 7), (10030, 8)]
    };
    assert_eq!(left.stamped(), expected);
    let until = Instant::now() + Duration::from_secs(10);
    while right.adapter.next_enqueued < 2 {
        // Clients keep admitting between maintenance points as before.
        right.poll(&client, 10025, false);
        assert!(Instant::now() < until, "commits did not reach the client");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(right.stamped(), expected);
    assert_eq!(
        (left.adapter.next_commit, right.adapter.next_commit),
        (2, 2)
    );
    // A command arriving exactly at Total uses receive-time dispatch, without
    // the warning reserved for a command whose due tick is already behind us.
    let commit = Commit {
        order: 2,
        due: 10050,
        request: Request::transfer(
            9,
            Transfer {
                category: 9,
                owner: 1,
                amount: 1,
                due: 0,
            },
        ),
    };
    right
        .adapter
        .enqueue(&commit, &mut right.queue, &mut right.categories, 10050)
        .unwrap();
    assert!(!right.adapter.late_notice.is_waiting());
    assert!(right.adapter.take_late_ready().is_some());
    host.cancellation().cancel();
    client.cancellation().cancel();
}
#[test]
fn received_acceptance_waits_for_maintenance_while_host_acceptance_is_immediate() {
    ingress_timeline(false);
}
#[test]
fn grant_tick_preserves_received_then_local_acceptance_dues_and_order() {
    ingress_timeline(true);
}

#[test]
fn client_at_granted_ceiling_admits_a_same_tick_host_decision_due_now() {
    let (host, client, slot) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(slot)];
    let mut left = Peer::new(Adapter::new(hb, true, 0, owners.clone()).unwrap());
    let mut right = Peer::new(Adapter::new(cb, false, slot, owners).unwrap());
    let until = Instant::now() + Duration::from_secs(10);
    left.adapter.grant(&host, 25).unwrap();
    while right.adapter.deadline() != 50 {
        right.poll(&client, 25, false);
        assert!(Instant::now() < until, "grant never arrived");
        std::thread::sleep(Duration::from_millis(2));
    }
    // Hold the authority at its grant tick while the client reaches the
    // already-granted ceiling. TCP still preserves every message's order.
    pause_at_limit(&mut right.pause, &mut right.tasks).unwrap();
    left.accept(&host, 25, 7);
    left.adapter.grant(&host, 50).unwrap();
    while right.adapter.next_enqueued != 1 {
        right.poll(&client, 50, false);
        assert!(Instant::now() < until, "commit never arrived");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(right.queue.snapshot().unwrap().is_empty());
    assert_eq!(right.pause.bytes[1], 1);
    assert_eq!(right.adapter.deadline(), 50);
    assert!(!right.adapter.late_notice.is_waiting());
    let command = right.adapter.take_late_ready().unwrap();
    let mut applied = 0;
    right
        .queue
        .apply_immediate(&command, &[50, 0], |_, _| {
            applied += 1;
            Ok(())
        })
        .unwrap();
    assert!(right.adapter.take_late_ready().is_none());
    while right.adapter.deadline() != 75 {
        right.poll(&client, 50, false);
        assert!(Instant::now() < until, "following grant never arrived");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(right.pause.bytes[1], 0);
    right
        .queue
        .drain(&mut [51, 0], |_| panic!("command replayed"))
        .unwrap();
    assert_eq!(applied, 1);
    host.cancellation().cancel();
    client.cancellation().cancel();
}

#[test]
fn invalid_peer_sequences_do_not_end_the_authority_game() {
    for transport_sequence in [false, true] {
        let (host, client, slot) = worker::tests::playing_pair(false);
        let hb = host.bind_world(1).unwrap();
        let cb = client.bind_world(2).unwrap();
        let mut left = Peer::new(Adapter::new(hb, true, 0, vec![Some(0), Some(slot)]).unwrap());
        let request = Message::CommandRequest(Request::transfer(
            9,
            Transfer {
                category: 7,
                owner: 2,
                amount: 100,
                due: 0,
            },
        ));
        let until = Instant::now() + Duration::from_secs(10);
        client.send_gameplay(cb, None, request.clone()).unwrap();
        while left.adapter.next_commit != 1 {
            left.poll(&host, 100, true);
            assert!(Instant::now() < until, "first command never arrived");
            std::thread::sleep(Duration::from_millis(2));
        }
        if transport_sequence {
            crate::network::transport::tests::send_with_skipped_sequence(
                client.gameplay_owner(),
                request,
            );
            while !left.adapter.departed[usize::from(slot)] {
                left.poll(&host, 100, true);
                assert!(
                    Instant::now() < until,
                    "bad transport sequence was not retired"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        } else {
            client.send_gameplay(cb, None, request).unwrap();
            loop {
                left.poll(&host, 100, true);
                if let Some(Gameplay::Frame(ingress)) = client.poll_gameplay()
                    && matches!(ingress.message, Message::CommandRejected { serial: 9, .. })
                {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "bad command serial was not rejected"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(!left.adapter.departed[usize::from(slot)]);
        }
        assert_eq!(left.adapter.next_commit, 1);
        assert_eq!(
            host.gameplay_owner().phase(),
            Ok(crate::network::Phase::Playing)
        );
        assert!(host.validate_binding(hb).is_ok());
        assert!(!host.host_lost());
        left.accept(&host, 100, 8);
        left.adapter.grant(&host, 125).unwrap();
        assert_eq!(left.adapter.next_commit, 2);
        assert_eq!(left.adapter.deadline(), 150);
        assert_eq!(left.queue.snapshot().unwrap().len(), 2);
        host.cancellation().cancel();
        client.cancellation().cancel();
    }
}
#[test]
fn maintenance_uses_elapsed_time_while_logic_is_paused_at_a_nonmultiple_of_five() {
    let (host, client, slot) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(slot)];
    let mut left = Peer::new(Adapter::new(hb, true, 0, owners.clone()).unwrap());
    let mut right = Peer::new(Adapter::new(cb, false, slot, owners).unwrap());
    received_acceptance(&client, &mut right, &host, 37, 8);
    let mut task = [0; 20];
    crate::timers::configure(&mut task, 5., 0x450410);
    let logic = *left.tasks.last().unwrap();
    let mut tasks = vec![task, logic];
    crate::pause::Timers::Suspend.apply(&mut tasks); // group 0 remains enabled
    left.pause.bytes[2] = 1;
    for elapsed in [199, 1, 200] {
        crate::timers::dispatch(&mut tasks, elapsed, |_, callback, _| {
            assert_eq!(callback, 0x450410);
            left.poll(&host, 37, true);
            Ok(())
        })
        .unwrap();
        if elapsed == 199 {
            assert!(left.stamped().is_empty());
        } else {
            assert_eq!(left.stamped(), [(62, 8)]);
        }
    }
    assert_eq!(left.pause.bytes[2], 1);
    host.cancellation().cancel();
    client.cancellation().cancel();
}
