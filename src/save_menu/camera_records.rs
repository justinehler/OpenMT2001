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

/// Older engine writers synthesized zero-filled records and overlaid only
/// the sampled pose. Repair their missing flight divisors before attaching
/// the saved view. Original imports and every nonzero word remain untouched.
pub fn prepare_engine(cameras: &mut [RawRecord; 2], engine_written: bool) -> Result<bool, String> {
    if !engine_written {
        return Ok(false);
    }
    let mut repaired = false;
    for row in cameras {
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
