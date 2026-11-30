use super::*;
use crate::network::{
    Phase, commands::Adapter, lobby::worker::tests as workers, synchronization::Synchronization,
};

fn player(active: bool, kind: u32) -> Player {
    let mut bytes = vec![0; 0x1bd];
    bytes[0x10] = u8::from(active);
    bytes[0x154..0x158].copy_from_slice(&kind.to_le_bytes());
    Player {
        reference: 1,
        bytes,
        auxiliaries: vec![],
    }
}
fn link(
    worker: crate::network::lobby::worker::Handle,
    host: bool,
    peer: u8,
    other: u8,
) -> SessionLink {
    let binding = worker.bind_world(u64::from(peer) + 1).unwrap();
    let owners = vec![Some(0), Some(other)];
    SessionLink {
        binding,
        commands: Adapter::new(binding, host, peer, owners.clone()).unwrap(),
        synchronization: Synchronization::new(binding, host, peer, owners).unwrap(),
        worker,
    }
}
fn controls(host: bool) -> (scheduler::Controls, hourly::Controls) {
    (
        scheduler::Controls {
            iterations: 1,
            abort: false,
            alternate_script_active: false,
            network_enabled: true,
            network_override: host,
            deadline: 25,
            gate_32: false,
            gate_32_offset: false,
            before_six_sound: 0,
        },
        hourly::Controls {
            suppressed: false,
            world_mode: 1,
            before_six_sound: 0,
            network_enabled: true,
            network_override: host,
        },
    )
}
#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    effect: Effect,
    flags: [bool; 4],
    task: Task,
}
fn observe<'a>(
    owner: &'static crate::network::Owner,
    binding: crate::network::SessionBinding,
    snapshots: &'a mut Vec<Snapshot>,
) -> impl FnMut(Effect, &[Task], &scheduler::Controls, &hourly::Controls) + 'a {
    move |effect, tasks, scheduler, hourly| {
        // Inspect the real TCP owner after every effect, not an intent bit or
        // callback count. Retirement must have closed transport/listener and
        // invalidated this binding while the retained task is still enabled.
        assert!(
            workers::transport_closed(owner),
            "{effect:?}: TCP transport remains"
        );
        assert_eq!(owner.phase(), Ok(Phase::Stopped));
        assert!(owner.validate_binding(binding).is_err());
        snapshots.push(Snapshot {
            effect,
            flags: [
                scheduler.network_enabled,
                scheduler.network_override,
                hourly.network_enabled,
                hourly.network_override,
            ],
            task: tasks[0],
        });
    }
}
fn assert_order(snapshots: &[Snapshot], host: bool, unique: bool, original_task: Task) {
    let mut expected = Vec::new();
    if unique {
        expected.push(Snapshot {
            effect: Effect::TerminateSession,
            flags: [true, host, true, host],
            task: original_task,
        });
    }
    expected.push(Snapshot {
        effect: Effect::CloseTransport,
        flags: [true, host, true, host],
        task: original_task,
    });
    expected.push(Snapshot {
        effect: Effect::ClearFlags,
        flags: [false; 4],
        task: original_task,
    });
    let mut disabled = original_task;
    disabled[0] = 0;
    expected.push(Snapshot {
        effect: Effect::DisableTask,
        flags: [false; 4],
        task: disabled,
    });
    if unique {
        // 0x450160 disables it once; 0x4ba28c disables it again, retaining ID.
        expected.push(Snapshot {
            effect: Effect::DisableTask,
            flags: [false; 4],
            task: disabled,
        });
    }
    assert_eq!(snapshots, expected);
}

#[test]
fn result_and_options_quit_share_roster_selected_effect_order_over_two_peers() {
    // Host: exactly one, two, zero, observer kind 2, and an inactive allocated
    // human. Client: one remaining human never permits session termination.
    for (host_side, rows, unique) in [
        (true, vec![(true, 0), (false, 0), (true, 1)], true),
        (true, vec![(true, 0), (true, 0)], false),
        (true, vec![(false, 0), (true, 1)], false),
        (true, vec![(true, 2), (true, 1)], true),
        (false, vec![(true, 0), (false, 0)], false),
    ] {
        let (host, client, peer) = workers::playing_pair(false);
        let (ending, remaining) = if host_side {
            (host, client)
        } else {
            (client, host)
        };
        let owner = workers::captured_owner(&ending);
        let ending = link(ending, host_side, if host_side { 0 } else { peer }, peer);
        let binding = ending.binding;
        let mut connected = Some(ending);
        let players: Vec<_> = rows
            .into_iter()
            .map(|(active, kind)| player(active, kind))
            .collect();
        let (mut scheduler, mut hourly) = controls(host_side);
        let mut original_task = [0x5a; 20];
        original_task[0] = 1;
        let mut tasks = [original_task];
        let mut snapshots = Vec::new();
        End {
            connected: &mut connected,
            task: Some(0),
            timers: &mut tasks,
            scheduler: &mut scheduler,
            hourly: &mut hourly,
            observe: observe(owner, binding, &mut snapshots),
        }
        .runtime(&players)
        .unwrap();
        assert_order(&snapshots, host_side, unique, original_task);
        assert!(connected.is_none());
        // Repeated frontend completion cannot touch the timer again.
        tasks[0][0] = 1;
        end_connected(
            &mut connected,
            &players,
            Some(0),
            &mut tasks,
            &mut scheduler,
            &mut hourly,
        )
        .unwrap();
        assert_eq!(tasks[0][0], 1);
        drop(remaining);
    }
}

#[test]
fn current_player_elimination_closes_before_flags_and_task_inside_removal() {
    for host_side in [false, true] {
        let (host, client, peer) = workers::playing_pair(false);
        let (ending, remaining) = if host_side {
            (host, client)
        } else {
            (client, host)
        };
        let owner = workers::captured_owner(&ending);
        let ending = link(ending, host_side, if host_side { 0 } else { peer }, peer);
        let binding = ending.binding;
        let mut connected = Some(ending);
        let (mut scheduler, mut hourly) = controls(host_side);
        let mut original_task = [0x5a; 20];
        original_task[0] = 1;
        let mut tasks = [original_task];
        let mut snapshots = Vec::new();
        let mut end = End {
            connected: &mut connected,
            task: Some(0),
            timers: &mut tasks,
            scheduler: &mut scheduler,
            hourly: &mut hourly,
            observe: observe(owner, binding, &mut snapshots),
        };
        let mut manager = crate::player_manager::Manager {
            bytes: [0; 0x28],
            players: vec![player(true, 0)],
        };
        manager.bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        let mut categories = [[0; 0x17c]; 52];
        let mut businesses = vec![[0; 0x220]; 600];
        let mut buildings = vec![[0; 0x394]; 600];
        let mut controls = crate::player_elimination::Controls {
            network_enabled: true,
            current_player: 1,
            auction: None,
            refresh: [0; 2],
        };
        crate::player_elimination::advance(
            0,
            &mut manager,
            crate::player_elimination::Pools {
                categories: &mut categories,
                businesses: &mut businesses,
                buildings: &mut buildings,
            },
            &mut controls,
            |call, manager, _, _| {
                assert_eq!(manager.players[0].bytes[0x10], 0);
                // The original decrements remaining only AFTER network end.
                assert_eq!(
                    u32::from_le_bytes(manager.bytes[12..16].try_into().unwrap()),
                    1
                );
                match call {
                    Call::NetworkFinalize | Call::FinishLocal => end.elimination(call)?,
                    Call::PlayerUi { .. } => assert!(!workers::transport_closed(owner)),
                    _ => panic!("unexpected {call:?}"),
                }
                Ok(())
            },
        )
        .unwrap();
        drop(end);
        assert_order(&snapshots, host_side, false, original_task);
        assert_eq!(
            u32::from_le_bytes(manager.bytes[12..16].try_into().unwrap()),
            0
        );
        assert!(connected.is_none());
        drop(remaining);
    }
}

#[test]
fn offline_end_preserves_flags_and_retained_task() {
    let (mut scheduler, mut hourly) = controls(true);
    let mut tasks = [[1; 20]];
    end_connected(
        &mut None,
        &[],
        Some(0),
        &mut tasks,
        &mut scheduler,
        &mut hourly,
    )
    .unwrap();
    assert_eq!(tasks, [[1; 20]]);
    assert!(scheduler.network_enabled && scheduler.network_override);
    assert!(hourly.network_enabled && hourly.network_override);
}

#[test]
fn failed_timer_cleanup_retains_connected_end_until_retry() {
    // Cover both host branches (including explicit session termination) and a
    // client. The out-of-range timer injects the real finish_local failure.
    for (host_side, humans) in [(true, 1), (true, 2), (false, 1)] {
        let (host, client, peer) = workers::playing_pair(false);
        let (ending, remaining) = if host_side {
            (host, client)
        } else {
            (client, host)
        };
        let owner = workers::captured_owner(&ending);
        let ending = link(ending, host_side, if host_side { 0 } else { peer }, peer);
        let binding = ending.binding;
        let mut connected = Some(ending);
        let players: Vec<_> = (0..humans).map(|_| player(true, 0)).collect();
        let (mut scheduler, mut hourly) = controls(host_side);
        let original_task = [1; 20];
        let mut tasks = vec![original_task];
        let mut snapshots = Vec::new();
        assert_eq!(
            End {
                connected: &mut connected,
                task: Some(1),
                timers: &mut tasks,
                scheduler: &mut scheduler,
                hourly: &mut hourly,
                observe: |effect, _: &[Task], _: &scheduler::Controls, _: &hourly::Controls| {
                    snapshots.push(effect)
                },
            }
            .runtime(&players),
            Err("local command timer outside manager".into())
        );
        assert!(snapshots.is_empty());
        assert!(connected.is_some());
        assert_eq!(owner.validate_binding(binding), Ok(()));
        assert!(!workers::transport_closed(owner));
        assert!(scheduler.network_enabled && hourly.network_enabled);
        assert_eq!(tasks, [original_task]);

        tasks.push(original_task);
        end_connected(
            &mut connected,
            &players,
            Some(1),
            &mut tasks,
            &mut scheduler,
            &mut hourly,
        )
        .unwrap();
        assert!(connected.is_none());
        assert!(workers::transport_closed(owner));
        assert!(owner.validate_binding(binding).is_err());
        assert!(!scheduler.network_enabled && !scheduler.network_override);
        assert!(!hourly.network_enabled && !hourly.network_override);
        assert_eq!(tasks[0], original_task);
        assert_eq!(tasks[1][0], 0);
        assert_eq!(&tasks[1][1..], &original_task[1..]);
        drop(remaining);
    }
}
