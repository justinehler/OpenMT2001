use super::*;
use crate::{clock::Clock, pending_world, scheduler};

fn collect_batch(iterations: u32, initial_progress: u32) -> [[Option<ConstructionSource>; 2]; 4] {
    let mut clock = Clock {
        calendar: [8, 0, 0, 0, 0],
        timing: [0, 0, 0, 0, 0, 1],
    };
    let mut scheduler = scheduler::Controls {
        iterations,
        abort: false,
        alternate_script_active: false,
        network_enabled: false,
        network_override: false,
        deadline: 0,
        gate_32: false,
        gate_32_offset: false,
        before_six_sound: 0,
    };
    let mut pending = pending_world::State::default();
    let mut building = [0; 0x394];
    building[8] = 1;
    building[0x58..0x5c].copy_from_slice(&100f32.to_le_bytes());
    pending.construct(0, &mut building, 0, 1).unwrap();
    pending.records[0][4] = initial_progress;
    let mut sources = ConstructionSources::default();
    scheduler::advance(&mut clock, &mut scheduler, |event, _, _| {
        sources.observe_tick(event);
        if event == scheduler::Event::Helper(0x4b0810) {
            pending.advance(
                std::slice::from_mut(&mut building),
                &mut pending_world::Controls {
                    network_enabled: false,
                    network_override: false,
                    effect_model_reference: 0,
                },
                |event, _, buildings, _| {
                    if let pending_world::Event::Progress { group, building } = event {
                        let position = std::array::from_fn(|axis| {
                            let at = 0x58 + axis * 4;
                            f32::from_le_bytes(buildings[building][at..at + 4].try_into().unwrap())
                        });
                        sources.insert(group, position, [0.; 3])?;
                    }
                    Ok(0)
                },
            )?;
        }
        Ok(0)
    })
    .unwrap();
    sources.into_groups()
}

#[test]
fn fast_scheduler_batch_keeps_one_candidate_per_building() {
    let single = collect_batch(1, 0);
    assert_eq!(single[0].iter().flatten().count(), 1);
    assert_eq!(collect_batch(2, 0), single);
    assert_eq!(collect_batch(5, 0), single);
}

#[test]
fn final_pending_scan_clears_the_previous_phase_even_without_a_replacement() {
    // The first scan reaches the scaffold limit; the second changes phase
    // without emitting Progress. No source from the earlier scan survives.
    assert!(collect_batch(1, 24)[0][0].is_some());
    assert_eq!(collect_batch(2, 24), [[None; 2]; 4]);
    let next = collect_batch(3, 24);
    assert!(next[0].iter().all(Option::is_none));
    assert_eq!(next[2].iter().flatten().count(), 1);
}
