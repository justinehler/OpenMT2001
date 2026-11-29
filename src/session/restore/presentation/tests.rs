use super::*;
use crate::save::{SaveFile, SavedClock, Section, restore_timing400};
use std::{thread, time::Duration};

const WAIT: Duration = Duration::from_secs(5);

fn payload(mode: u32) -> Vec<u8> {
    [11u32, 12, 13, 14, mode, 99]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

struct Timing {
    clock: SavedClock,
    human: bool,
    port: Option<Port>,
    observed: mpsc::Sender<[u32; 6]>,
}

fn restore(state: &mut Timing, bytes: &[u8]) -> Result<(), String> {
    restore_timing400(
        bytes,
        state,
        |state, index, value| {
            state.clock.timing[index] = value;
            Ok(())
        },
        |state| state.human,
        |state, mode| {
            state.observed.send(state.clock.timing).unwrap();
            state.clock.timing[4] = mode as u32;
            if let Some(port) = &state.port {
                port.execute(Command::InterfaceMode(mode))?;
            }
            Ok(())
        },
    )
}

fn initial() -> SavedClock {
    SavedClock {
        calendar: [0; 5],
        timing: [1, 2, 3, 4, 7, 8],
    }
}

#[test]
fn strategic_and_auction_mode_requests_finish_before_sixth_store() {
    for mode in [3, 4] {
        let (port, inbox) = channel();
        let (observed, observations) = mpsc::channel();
        let (done, completed) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut state = Timing {
                clock: initial(),
                human: true,
                port: Some(port),
                observed,
            };
            restore(&mut state, &payload(mode)).unwrap();
            done.send(state.clock.timing).unwrap();
        });
        assert_eq!(
            observations.recv_timeout(WAIT).unwrap(),
            [11, 12, 13, 14, 7, 8]
        );
        let request = inbox.0.recv_timeout(WAIT).unwrap();
        assert_eq!(request.command, Command::InterfaceMode(mode as i32));
        assert!(matches!(
            completed.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        request.complete(Ok(()));
        assert_eq!(
            completed.recv_timeout(WAIT).unwrap(),
            [11, 12, 13, 14, mode, 99]
        );
        worker.join().unwrap();
    }
}

#[test]
fn missing_current_player_skips_mode_even_with_attached_presentation() {
    let (port, inbox) = channel();
    let (observed, observations) = mpsc::channel();
    let mut state = Timing {
        clock: initial(),
        human: false,
        port: Some(port),
        observed,
    };
    restore(&mut state, &payload(3)).unwrap();
    assert_eq!(state.clock.timing, [11, 12, 13, 14, 7, 99]);
    assert!(observations.try_recv().is_err());
    assert!(
        !inbox
            .try_service(|_| panic!("no mode consumer expected"))
            .unwrap()
    );
}

#[test]
fn preliminary_record_uses_ordered_consumer_and_preserves_interface_mode() {
    let mut clock = initial();
    clock.restore_load_timing_record(&payload(3)).unwrap();
    assert_eq!(clock.timing, [11, 12, 13, 14, 7, 99]);
    assert!(clock.restore_load_timing_record(&payload(3)[..23]).is_err());
}

#[test]
fn detached_normal_mode_matches_bulk_clock_projection() {
    let (observed, observations) = mpsc::channel();
    let mut state = Timing {
        clock: initial(),
        human: true,
        port: None,
        observed,
    };
    restore(&mut state, &payload(0)).unwrap();
    assert_eq!(state.clock.timing, [11, 12, 13, 14, 0, 99]);
    assert_eq!(
        observations.recv_timeout(WAIT).unwrap(),
        [11, 12, 13, 14, 7, 8]
    );
}

#[test]
fn consumer_failure_and_cancellation_stop_before_sixth_store() {
    for cancel in [false, true] {
        let (port, inbox) = channel();
        let (observed, _observations) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut state = Timing {
                clock: initial(),
                human: true,
                port: Some(port),
                observed,
            };
            let result = restore(&mut state, &payload(3));
            (result, state.clock.timing)
        });
        let request = inbox.0.recv_timeout(WAIT).unwrap();
        if cancel {
            drop(request);
        } else {
            request.complete(Err("mode consumer failed".into()));
        }
        let (result, clock) = worker.join().unwrap();
        assert!(result.is_err());
        assert_eq!(clock, [11, 12, 13, 14, 3, 8]);
    }
    let (port, inbox) = channel();
    drop(inbox);
    assert!(port.execute(Command::InterfaceMode(0)).is_err());
}

#[test]
fn joined_order_admission_preserves_detached_queue_and_auction_streams() {
    let (port, _inbox) = channel();
    for tail in [0x4000, 0x8000] {
        for tag in [0x100, 0x100000, 0x200, 0x400] {
            let mut save = SaveFile {
                sections: vec![],
                terminator_padding: [0; 4],
            };
            for (offset, tag) in [tag, tail].into_iter().enumerate() {
                save.sections.push(Section {
                    tag,
                    offset,
                    payload: &[],
                });
            }
            validate_order(&save, Some(&port)).unwrap();
            validate_order(&save, None).unwrap();
            save.sections.reverse();
            assert!(validate_order(&save, Some(&port)).is_err());
            validate_order(&save, None).unwrap();
        }
    }
}

#[test]
fn writer_stream_is_admitted_with_queued_actions_and_active_auction() {
    use crate::save::writer::{self, Auction, Resident, Scheduled, State};
    let (port, _inbox) = channel();
    let businesses = vec![[0; 544]; 600];
    let buildings = vec![[0; 916]; 600];
    let accounts = vec![[0; 144]; 2000];
    let residents: Vec<_> = (0..2000)
        .map(|_| Resident {
            prefix: &[0; 330],
            active: 0,
        })
        .collect();
    let mut header = [0; 24];
    header[..4].copy_from_slice(&1u32.to_le_bytes());
    let scheduled = [Scheduled {
        header: &header,
        packet: None,
    }];
    for active in [false, true] {
        let mut categories = [[0; 380]; 52];
        let mut auction = [0; 344];
        auction[0x7c] = u8::from(active);
        let mut state = State {
            compatibility: &[0; 40],
            level: 200003,
            difficulty: 1,
            current_cash: 0.,
            players: &[],
            businesses: &businesses,
            buildings: &buildings,
            building_base: 0,
            building_sentinel_next: 0,
            categories: &mut categories,
            residents: &residents,
            cameras: &[[0; 196]; 2],
            calendar: [0; 5],
            timing: [0; 6],
            pending: &[0; 3588],
            resident_accounts: &accounts,
            scheduled: &scheduled,
            auction: Some(Auction {
                record: &mut auction,
                countdown: 10,
            }),
            objective: &[0; 60],
            business_info: &[[0; 116]; 45],
            commodities: &[[0; 28]; 32],
            history: &[0; 0x10f44],
            session_option_word: 0,
        };
        let bytes = writer::encode(&mut state, u32::MAX, [0; 4]).unwrap();
        let save = SaveFile::parse(&bytes).unwrap();
        assert_eq!(save.sections.iter().any(|s| s.tag == 0x8000), active);
        assert!(save.sections.iter().any(|s| s.tag == 0x4000));
        validate_order(&save, Some(&port)).unwrap();
    }
}
