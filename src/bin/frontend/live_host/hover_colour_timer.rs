//! Optional colour presentation must never make an otherwise valid city fail.
use super::process_runtime::{Byte, Error};
use openmt2001::{hover_colour, timers::Task};

const HOVER: u32 = 0x4ba4d0;
fn address(task: &Task) -> u32 {
    u32::from_le_bytes(task[16..20].try_into().unwrap())
}

pub(super) fn indices(tasks: &[Task], connected: bool) -> Result<Vec<usize>, String> {
    // Shipped starts use startup_tasks exactly once. Retained/custom dispatch
    // seeds need not contain this optional presentation row. Never dispatch a
    // duplicate either: that would double the pulse frequency.
    let hover = tasks.iter().filter(|task| address(task) == HOVER).count() == 1;
    let indices: Vec<_> = tasks
        .iter()
        .enumerate()
        .filter_map(|(i, task)| {
            let a = address(task);
            (matches!(a, 0x4baa10 | 0x4ba580 | 0x481680 | 0x450410) || hover && a == HOVER)
                .then_some(i)
        })
        .collect();
    // Preserve the pre-existing activity/interface/logic/network contract.
    if indices.len() != 3 + usize::from(connected) + usize::from(hover)
        || [0x4baa10, 0x4ba580, 0x481680]
            .into_iter()
            .any(|a| indices.iter().filter(|&&i| address(&tasks[i]) == a).count() != 1)
    {
        return Err("Missing unique original activity/interface/logic timer registration".into());
    }
    Ok(indices)
}

pub(super) fn tick(colour: &hover_colour::Handle, mut read: impl FnMut(Byte) -> Result<u8, Error>) {
    // 4ba4d0's sequence gate comes first. Missing/failed process producers skip
    // this optional effect; no error from this callback can end Host::frame.
    let Ok(0) = read(Byte::Suppressed8b0700) else {
        return;
    };
    let Ok(enabled) = read(Byte::Controller920888) else {
        return;
    };
    if enabled != 0 {
        let _ = colour.tick(false, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_standard_start_has_one_controller_row_including_connected() {
        let mut tasks = openmt2001::session::Hooks::new().timers;
        assert_eq!(tasks.iter().filter(|t| address(t) == HOVER).count(), 1);
        assert_eq!(indices(&tasks, false).unwrap().len(), 4);
        let mut network = [0; 20];
        openmt2001::timers::configure(&mut network, 5., 0x450410);
        tasks.push(network);
        assert_eq!(indices(&tasks, true).unwrap().len(), 5);
    }

    #[test]
    fn missing_or_duplicate_hover_row_does_not_stop_other_timers() {
        for copies in [0, 2] {
            let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
            let hover = tasks.remove(1);
            tasks.extend(std::iter::repeat_n(hover, copies));
            let admitted = indices(&tasks, false).unwrap();
            let mut active = admitted.into_iter().map(|i| tasks[i]).collect();
            let mut central = 0;
            let mut logic = 0;
            openmt2001::timers::dispatch(&mut active, 1000, |_, a, _| {
                assert_ne!(a, HOVER);
                central += usize::from(a == 0x4ba580);
                logic += usize::from(a == 0x481680);
                Ok(())
            })
            .unwrap();
            assert_eq!((central, logic), (50, 25));
        }
    }

    #[test]
    fn either_unreadable_byte_skips_without_changing_colour_or_host_failure() {
        use super::super::Host;
        for failed in [Byte::Suppressed8b0700, Byte::Controller920888] {
            for error in [Error::UnbornSequence, Error::Poisoned] {
                let host = Host::new([0.; 3]);
                host.hover_colour
                    .publish(Some(hover_colour::property(1)), None, 0, false)
                    .unwrap();
                host.hover_colour.tick(false, true).unwrap();
                let before = host.hover_colour.output().unwrap();
                tick(&host.hover_colour, |b| {
                    if b == failed {
                        Err(error.clone())
                    } else {
                        Ok(0)
                    }
                });
                assert_eq!(host.hover_colour.output().unwrap(), before);
                assert!(host.failure.is_none());
            }
        }
    }

    #[test]
    fn sequence_gate_does_not_read_controller_and_valid_producers_advance() {
        let colour = hover_colour::Handle::default();
        colour
            .publish(Some(hover_colour::property(1)), None, 0, false)
            .unwrap();
        tick(&colour, |b| {
            assert_eq!(b, Byte::Suppressed8b0700);
            Ok(1)
        });
        assert_eq!(colour.output().unwrap(), None);
        let process = openmt2001::process_runtime::test_fixture();
        tick(&colour, |b| process.byte(b));
        assert_eq!(
            colour.output().unwrap(),
            Some((hover_colour::property(1), 383))
        );
    }
}
