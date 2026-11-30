//! Camera records for saves made without a live camera owner.
use crate::camera::bank::{Bank, RawRecord};

const PROCESS_WIDTH: i32 = 50;

fn initialized(width: i32) -> Result<RawRecord, String> {
    let mut bank = Bank::loader_zero_storage();
    // 0x4e0700: kind/up, target, smoothing flags/count, yaw, width,
    // horizontal100, vertical10000/width and context0. External callback
    // storage and movement speeds are process state, outside the save record.
    bank.initialize_process(width, 0, &mut 0)?;
    Ok(*bank.primary())
}

pub(super) fn stationary(camera: crate::flyby::CameraSample) -> Result<[RawRecord; 2], String> {
    let mut row = initialized(PROCESS_WIDTH)?;
    // No callback has produced a current/desired pose in a headless run.
    // Seed both from the supplied view so the first common step can smooth
    // from that view rather than the loader's zero-filled position.
    for (at, values) in [
        (4, camera.eye),
        (0x10, camera.target),
        (0x34, camera.eye),
        (0x40, camera.target),
    ] {
        for (axis, value) in values.into_iter().enumerate() {
            row[at + axis * 4..at + axis * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    Ok([row; 2])
}

/// Cameras of a city nobody has looked at: the overview every normal city
/// start selects (kind 6, stores at 0x4b9e5f..91), already reached, so the
/// current, wanted and sampled poses agree. Headless runs save these.
pub fn fresh_city() -> Result<[RawRecord; 2], String> {
    let mut bank = Bank::loader_zero_storage();
    bank.initialize_process(PROCESS_WIDTH, 0, &mut 0)?;
    bank.reset_yaw();
    bank.set_world_reset_final_fields(&mut 0);
    let mut row = *bank.primary();
    // Wanted eye and look-at at 34/40; current at 04/10, sampled at 4c/58.
    for to in [0x04, 0x4c] {
        row.copy_within(0x34..0x40, to);
    }
    for to in [0x10, 0x58] {
        row.copy_within(0x40..0x4c, to);
    }
    Ok([row; 2])
}

/// The two records older headless runs wrote for a fresh `--scenario` city: a
/// view straight down from [0,20,0], which the windowed loader cannot turn
/// into city camera controls. The earlier one was zero-filled apart from the
/// pose (its divisors are repaired below before this comparison).
fn old_headless_rows() -> Result<[RawRecord; 2], String> {
    let view = crate::flyby::CameraSample {
        eye: [0., 20., 0.],
        target: [0.; 3],
        up: [0., 0., 1.],
        vertical_fov: 0.7,
    };
    let seeded = super::cameras(None, view)?[0];
    let mut zero_filled = super::cameras(Some([[0; 196]; 2]), view)?[0];
    let defaults = initialized(PROCESS_WIDTH)?;
    zero_filled[0xa0..0xa8].copy_from_slice(&defaults[0xa0..0xa8]);
    Ok([seeded, zero_filled])
}

/// Repairs records that older engine writers synthesized, before the saved view
/// is attached. Original imports are never touched.
///
/// - Zero-filled records had no flight divisors: fill only those two words.
/// - Records byte-identical to an old headless fresh-city view are replaced by
///   [`fresh_city`]. Any other record keeps every nonzero byte, so an unusable
///   camera is still refused by the loader.
pub fn prepare_engine(cameras: &mut [RawRecord; 2], engine_written: bool) -> Result<bool, String> {
    if !engine_written {
        return Ok(false);
    }
    let mut repaired = false;
    for row in cameras.iter_mut() {
        let zero = |at| f32::from_le_bytes(row[at..at + 4].try_into().unwrap()) == 0.;
        if !zero(0xa0) && !zero(0xa4) {
            continue;
        }
        let width = i32::from_le_bytes(row[0x9c..0xa0].try_into().unwrap());
        let defaults = initialized(if width > 0 { width } else { PROCESS_WIDTH })?;
        for at in [0xa0, 0xa4] {
            if f32::from_le_bytes(row[at..at + 4].try_into().unwrap()) == 0. {
                row[at..at + 4].copy_from_slice(&defaults[at..at + 4]);
                repaired = true;
            }
        }
    }
    let old = old_headless_rows()?;
    for (row, fresh) in cameras.iter_mut().zip(fresh_city()?) {
        if old.contains(row) {
            *row = fresh;
            repaired = true;
        }
    }
    Ok(repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_engine_camera_load_accepts_flight_mouse_delta() {
        let mut rows = [[0; 196]; 2];
        for row in &mut rows {
            row[0x68..0x6c].copy_from_slice(&1f32.to_le_bytes());
        }
        let original = rows;
        assert!(!prepare_engine(&mut rows, false).unwrap());
        assert_eq!(rows, original);
        assert!(prepare_engine(&mut rows, true).unwrap());
        assert!(!prepare_engine(&mut rows, true).unwrap());
        for row in rows {
            let mut expected = original[0];
            expected[0xa0..0xa4].copy_from_slice(&100f32.to_le_bytes());
            expected[0xa4..0xa8].copy_from_slice(&200f32.to_le_bytes());
            assert_eq!(row, expected);
            let mut primary = crate::camera::primary::Primary::decode(row).unwrap();
            let mut trig = crate::x87::portable_trig::PortableTrig;
            primary
                .flight(
                    crate::camera::primary::FlightInput {
                        enabled: true,
                        delta: [1, -1],
                        ..Default::default()
                    },
                    &mut trig,
                )
                .unwrap();
            primary.common_with_trig(&mut trig).unwrap();
            assert!(
                primary
                    .sample(0.5)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .all(f32::is_finite)
            );
        }
    }

    #[test]
    fn old_headless_fresh_city_records_become_the_start_overview() {
        let view = crate::flyby::CameraSample {
            eye: [0., 20., 0.],
            target: [0.; 3],
            up: [0., 0., 1.],
            vertical_fov: 0.7,
        };
        let seeded = super::super::cameras(None, view).unwrap();
        let zero_filled = super::super::cameras(Some([[0; 196]; 2]), view).unwrap();
        for old in [seeded, zero_filled] {
            let mut rows = old;
            assert!(!prepare_engine(&mut rows, false).unwrap());
            assert_eq!(rows, old, "original saves are never rewritten");
            assert!(prepare_engine(&mut rows, true).unwrap());
            assert_eq!(rows, fresh_city().unwrap());
            assert!(!prepare_engine(&mut rows, true).unwrap());
        }
        // Any other straight-down record keeps its bytes for the loader to refuse.
        for at in [0x00, 0x04, 0x50, 0x7c] {
            let mut rows = seeded;
            for row in &mut rows {
                row[at] ^= 1;
            }
            let unrecognised = rows;
            prepare_engine(&mut rows, true).unwrap();
            assert_eq!(rows, unrecognised, "{at:#x}");
        }
    }

    #[test]
    fn repair_retains_supplied_width_and_nonzero_divisors() {
        let mut row = initialized(25).unwrap();
        row[0xa0..0xa4].copy_from_slice(&75f32.to_le_bytes());
        row[0xa4..0xa8].copy_from_slice(&(-0f32).to_le_bytes());
        let mut rows = [row; 2];
        assert!(prepare_engine(&mut rows, true).unwrap());
        for repaired in rows {
            let mut expected = row;
            expected[0xa4..0xa8].copy_from_slice(&400f32.to_le_bytes());
            assert_eq!(repaired, expected);
        }
    }
}
