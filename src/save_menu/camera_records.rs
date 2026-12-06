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
///   An entirely empty secondary is unused until strategic entry captures the
///   primary; process initialization deliberately leaves that storage zeroed.
///   Preserve it while the primary is not using strategic return storage.
/// - Records byte-identical to an old headless fresh-city view are replaced by
///   [`fresh_city`]. Any other record keeps every nonzero byte, so an unusable
///   camera is still refused by the loader.
pub fn prepare_engine(cameras: &mut [RawRecord; 2], engine_written: bool) -> Result<bool, String> {
    if !engine_written {
        return Ok(false);
    }
    let mut repaired = false;
    let strategic = u32::from_le_bytes(cameras[0][..4].try_into().unwrap()) == 4;
    for (index, row) in cameras.iter_mut().enumerate() {
        if index == 1 && !strategic && *row == [0; 196] {
            continue;
        }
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

/// The eye a strategic record holds once sampled: 0x4b5509 supplies the overview
/// eye with its Z moved by the process eye offset, which also keeps the view
/// direction non-degenerate for the loader.
pub fn strategic_sampled_eye() -> [f32; 3] {
    use crate::gameplay_values::{camera::STRATEGIC_VIEW_EYE, process::STRATEGIC_CAMERA};
    let [x, y, z] = STRATEGIC_VIEW_EYE;
    [
        x,
        y,
        (f64::from(z) - f64::from(STRATEGIC_CAMERA.eye_offset)) as f32,
    ]
}

/// Raw kind of the auction room camera (selected by 0x464b22 -> 0x4e06c0).
const AUCTION_ROOM_KIND: u32 = 16;

/// An engine save made while the auction room is open stores the room camera
/// (kind 16) as the primary record. The city record the room retained at its
/// start (0x464b22) lives in the auction record of the same save: use it when
/// it is a usable view for the saved interface mode. Otherwise (an older or
/// damaged save) fall back to the saved secondary when that is a usable city
/// view, else the start overview, entered through the strategic transition for
/// a strategic prior mode. Any other primary is left untouched.
pub fn room_return(
    cameras: &mut [RawRecord; 2],
    prior_mode: u32,
    retained: Option<RawRecord>,
) -> Result<bool, String> {
    let kind = |row: &RawRecord| u32::from_le_bytes(row[..4].try_into().unwrap());
    if kind(&cameras[0]) != AUCTION_ROOM_KIND {
        return Ok(false);
    }
    if !matches!(prior_mode, 0 | 3) {
        return Err(format!(
            "saved auction prior interface mode {prior_mode} is unsupported"
        ));
    }
    let word = |row: &RawRecord, at: usize| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
    let viewable = |row: &RawRecord| {
        (0x4c..0x70).step_by(4).all(|at| word(row, at).is_finite())
            && (word(row, 0x4c) - word(row, 0x58)).hypot(word(row, 0x54) - word(row, 0x60)) > 0.001
            && [0x64, 0x68, 0x6c].iter().any(|at| word(row, *at) != 0.)
    };
    if let Some(row) = retained
        && viewable(&row)
        && if prior_mode == 3 {
            kind(&row) == 4
        } else {
            matches!(kind(&row), 0 | 3 | 6 | 9..=13)
        }
    {
        cameras[0] = row;
        return Ok(true);
    }
    let usable = |row: &RawRecord| matches!(kind(row), 6 | 11 | 12) && viewable(row);
    let city = if usable(&cameras[1]) {
        cameras[1]
    } else {
        fresh_city()?[0]
    };
    let mut bank = Bank::from_capture(crate::camera::bank::Capture::from_records([city, city]));
    if prior_mode == 3 {
        bank.strategic_after_ui_clear(&mut 0);
        // The transition sets the wanted strategic words; the sampled pose the
        // loader reads (0x4c eye, 0x58 look-at) still holds the city view, which
        // would show strategic mode at block zoom. Seat the overview there too.
        use crate::gameplay_values::camera as camera_values;
        bank.try_update_primary::<_, ()>(|row| {
            for (at, values) in [
                (0x4c, strategic_sampled_eye()),
                (0x58, camera_values::STRATEGIC_VIEW_TARGET),
            ] {
                for (axis, value) in values.into_iter().enumerate() {
                    row[at + axis * 4..at + axis * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            Ok(())
        })
        .unwrap();
    }
    *cameras = bank.capture().into_records();
    Ok(true)
}

/// Raw kinds that follow a resident: 0x481a90 (kind 9) and 0x4819c0 (kind 10).
const FOLLOW_KINDS: [u32; 2] = [9, 10];

/// A save made while following a resident holds a follow kind as primary. The
/// followed target is a pointer inside the original's camera record, which the
/// original copies back raw (0x483dd0) without a valid actor behind it, so no
/// follow resumes. Give the load a city camera instead: the saved secondary
/// when it is a usable city view, else the start overview. Any other primary
/// is left untouched.
pub fn follow_return(cameras: &mut [RawRecord; 2]) -> Result<bool, String> {
    let kind = |row: &RawRecord| u32::from_le_bytes(row[..4].try_into().unwrap());
    if !FOLLOW_KINDS.contains(&kind(&cameras[0])) {
        return Ok(false);
    }
    let word = |row: &RawRecord, at: usize| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
    let secondary = &cameras[1];
    let usable = matches!(kind(secondary), 6 | 11 | 12)
        && (0x4c..0x70)
            .step_by(4)
            .all(|at| word(secondary, at).is_finite())
        && (word(secondary, 0x4c) - word(secondary, 0x58))
            .hypot(word(secondary, 0x54) - word(secondary, 0x60))
            > 0.001
        && [0x64, 0x68, 0x6c]
            .iter()
            .any(|at| word(secondary, *at) != 0.);
    cameras[0] = if usable { cameras[1] } else { fresh_city()?[0] };
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_and_read(cameras: &[RawRecord; 2]) -> [RawRecord; 2] {
        use crate::save::{SaveFile, writer};
        let mut state = writer::State {
            compatibility: &[0; 40],
            level: 0,
            difficulty: 0,
            current_cash: 0.,
            players: &[],
            businesses: &[],
            buildings: &[],
            building_base: 0,
            building_sentinel_next: 0,
            categories: &mut [[0; 380]; 52],
            residents: &[],
            cameras,
            calendar: [0; 5],
            timing: [0; 6],
            pending: &[0; 3588],
            resident_accounts: &[],
            scheduled: &[],
            auction: None,
            objective: &[0; 60],
            business_info: &[[0; 116]; 45],
            commodities: &[[0; 28]; 32],
            history: &[0; 0x10f44],
            session_option_word: 0,
        };
        let bytes = writer::encode(&mut state, 0x100, [0; 4]).unwrap();
        SaveFile::parse(&bytes)
            .unwrap()
            .cameras()
            .unwrap()
            .map(|row| *row)
    }

    #[test]
    fn current_writer_round_trip_preserves_camera_without_repair() {
        // Same process allocation/reset as the live UI. The return record
        // remains loader-zero until the player first enters strategic view.
        let mut bank = Bank::loader_zero_storage();
        bank.initialize_process(PROCESS_WIDTH, 0, &mut 0).unwrap();
        bank.reset_yaw();
        bank.set_world_reset_final_fields(&mut 0);
        assert_eq!(bank.secondary(), &[0; 196]);
        for mode in [6, 0, 12, 13] {
            bank.set_kind(mode, &mut 0);
            bank.try_update_primary::<_, ()>(|row| {
                // Distinct current, desired and sampled positions, orbit yaw,
                // radius (zoom) and center must all survive byte-for-byte.
                for (at, values) in [
                    (4, [90., 130., 45.]),
                    (0x10, [10., 5., 20.]),
                    (0x34, [100., 140., 50.]),
                    (0x40, [20., 10., 25.]),
                    (0x4c, [95., 135., 47.5]),
                    (0x58, [15., 7.5, 22.5]),
                    (0xb4, [20., 10., 25.]),
                ] {
                    for (axis, value) in values.into_iter().enumerate() {
                        row[at + axis * 4..at + axis * 4 + 4]
                            .copy_from_slice(&f32::to_le_bytes(value));
                    }
                }
                row[0x7c..0x80].copy_from_slice(&0.75f32.to_le_bytes());
                row[0xb0..0xb4].copy_from_slice(&85f32.to_le_bytes());
                Ok(())
            })
            .unwrap();
            let expected = bank.capture().into_records();
            let mut restored = write_and_read(&expected);
            assert_eq!(restored, expected);
            assert!(
                !prepare_engine(&mut restored, true).unwrap(),
                "current kind {mode} save must not need repair"
            );
            assert_eq!(restored, expected);
            let view = crate::camera::primary::Primary::decode(restored[0])
                .unwrap()
                .view();
            assert_eq!(view.mode, mode as i32);
            assert_eq!(view.sampled, [[95., 135., 47.5], [15., 7.5, 22.5]]);
            assert_eq!(
                (view.yaw, view.radius, view.center),
                (0.75, 85., [20., 10., 25.])
            );
        }
        bank.strategic_after_ui_clear(&mut 0);
        let expected = bank.capture().into_records();
        let mut restored = write_and_read(&expected);
        assert!(!prepare_engine(&mut restored, true).unwrap());
        assert_eq!(restored, expected);
        bank.restore(crate::camera::bank::Capture::from_records(restored));
        bank.strategic_after_ui_clear(&mut 0);
        assert_eq!(
            bank.primary(),
            &expected[1],
            "strategic return retains orbit/zoom"
        );
    }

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
    fn legacy_return_records_keep_their_divisor_repairs() {
        let mut bank = Bank::loader_zero_storage();
        bank.initialize_process(PROCESS_WIDTH, 0, &mut 0).unwrap();
        // A populated secondary needs its old repair even outside strategic
        // mode. A kind4 primary still treats an empty secondary as a return.
        for (kind, secondary) in [(6u32, initialized(25).unwrap()), (4, [0; 196])] {
            bank.set_kind(kind, &mut 0);
            let mut old = bank.capture().into_records();
            old[1] = secondary;
            old[1][0xa0..0xa8].fill(0);
            for engine_written in [false, true] {
                let mut restored = write_and_read(&old);
                assert_eq!(
                    prepare_engine(&mut restored, engine_written).unwrap(),
                    engine_written
                );
                let mut expected = old;
                if engine_written {
                    expected[1][0xa0..0xa4].copy_from_slice(&100f32.to_le_bytes());
                    expected[1][0xa4..0xa8]
                        .copy_from_slice(&(if kind == 6 { 400f32 } else { 200f32 }).to_le_bytes());
                }
                assert_eq!(restored, expected);
                assert!(!prepare_engine(&mut restored, engine_written).unwrap());
            }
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

    #[test]
    fn a_save_made_in_the_auction_room_gets_a_city_camera_to_return_to() {
        let mut city = fresh_city().unwrap()[0];
        city[..4].copy_from_slice(&12u32.to_le_bytes());
        for (at, value) in [(0x4c, 90f32), (0x58, 10.), (0x64, 0.)] {
            city[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        city[0x68..0x6c].copy_from_slice(&1f32.to_le_bytes());
        let mut room = fresh_city().unwrap()[0];
        room[..4].copy_from_slice(&16u32.to_le_bytes());
        let kind = |row: &RawRecord| u32::from_le_bytes(row[..4].try_into().unwrap());

        // Any other primary is left alone.
        let mut rows = [city, room];
        assert!(!room_return(&mut rows, 0, None).unwrap());
        assert_eq!(rows, [city, room]);

        // City view: a usable saved secondary becomes the return primary.
        let mut rows = [room, city];
        assert!(room_return(&mut rows, 0, None).unwrap());
        assert_eq!(rows, [city, city]);

        // No usable secondary (never-entered strategic storage): start overview.
        for secondary in [[0; 196], room] {
            let mut rows = [room, secondary];
            assert!(room_return(&mut rows, 0, None).unwrap());
            assert_eq!(rows, fresh_city().unwrap());
        }

        // Strategic view: the strategic primary over the city return record.
        let mut rows = [room, city];
        assert!(room_return(&mut rows, 3, None).unwrap());
        assert_eq!((kind(&rows[0]), rows[1]), (4, city));
        let mut expected =
            Bank::from_capture(crate::camera::bank::Capture::from_records([city; 2]));
        expected.strategic_after_ui_clear(&mut 0);
        let mut expected = expected.capture().into_records();
        // Strategic mode must not keep the city's block-zoom sampled pose.
        use crate::gameplay_values::camera as camera_values;
        for (at, values) in [
            (0x4c, strategic_sampled_eye()),
            (0x58, camera_values::STRATEGIC_VIEW_TARGET),
        ] {
            for (axis, value) in values.into_iter().enumerate() {
                expected[0][at + axis * 4..at + axis * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        assert_eq!(rows, expected);
        let pose = |row: &RawRecord, at: usize| -> [f32; 3] {
            std::array::from_fn(|axis| {
                f32::from_le_bytes(row[at + 4 * axis..at + 4 * axis + 4].try_into().unwrap())
            })
        };
        assert_eq!(pose(&rows[0], 0x4c), strategic_sampled_eye());
        assert_ne!(pose(&city, 0x4c), strategic_sampled_eye());

        let mut rows = [room, city];
        assert!(room_return(&mut rows, 1, None).is_err());

        // The record the room retained (0x464b22) is the exact return view.
        let mut retained = city;
        retained[0x4c..0x50].copy_from_slice(&33f32.to_le_bytes());
        let mut rows = [room, city];
        assert!(room_return(&mut rows, 0, Some(retained)).unwrap());
        assert_eq!(rows, [retained, city]);
        let mut strategic =
            Bank::from_capture(crate::camera::bank::Capture::from_records([retained; 2]));
        strategic.strategic_after_ui_clear(&mut 0);
        let strategic_primary = strategic.capture().records()[0];
        let mut rows = [room, city];
        assert!(room_return(&mut rows, 3, Some(strategic_primary)).unwrap());
        assert_eq!(rows, [strategic_primary, city]);
        // A retained record of the wrong kind for the saved mode is not trusted.
        for (prior, wrong) in [
            (0, strategic_primary),
            (3, retained),
            (0, room),
            (0, [0; 196]),
        ] {
            let mut rows = [room, city];
            assert!(room_return(&mut rows, prior, Some(wrong)).unwrap());
            let mut fallback = [room, city];
            room_return(&mut fallback, prior, None).unwrap();
            assert_eq!(rows, fallback, "prior {prior}");
        }
    }

    #[test]
    fn a_save_made_while_following_a_resident_loads_a_city_camera() {
        let mut city = fresh_city().unwrap()[0];
        city[..4].copy_from_slice(&12u32.to_le_bytes());
        city[0x4c..0x50].copy_from_slice(&90f32.to_le_bytes());
        let mut follow = fresh_city().unwrap()[0];
        let kind_of = |row: &RawRecord| u32::from_le_bytes(row[..4].try_into().unwrap());
        for kind in [9u32, 10] {
            follow[..4].copy_from_slice(&kind.to_le_bytes());
            // Usable secondary becomes the primary; the secondary stays.
            let mut rows = [follow, city];
            assert!(follow_return(&mut rows).unwrap());
            assert_eq!(rows, [city, city]);
            // Never entered strategic view (zero secondary): start overview.
            let mut rows = [follow, [0; 196]];
            assert!(follow_return(&mut rows).unwrap());
            assert_eq!((rows[0], rows[1]), (fresh_city().unwrap()[0], [0; 196]));
            assert_eq!(kind_of(&rows[0]), 6);
            // A secondary that is not a city view is not trusted either.
            let mut strategic = city;
            strategic[..4].copy_from_slice(&4u32.to_le_bytes());
            let mut rows = [follow, strategic];
            assert!(follow_return(&mut rows).unwrap());
            assert_eq!(rows[0], fresh_city().unwrap()[0]);
        }
        // Flight, block and building cameras are never rewritten.
        for kind in [0u32, 6, 11, 12, 13] {
            let mut row = follow;
            row[..4].copy_from_slice(&kind.to_le_bytes());
            let mut rows = [row, city];
            assert!(!follow_return(&mut rows).unwrap());
            assert_eq!(rows, [row, city]);
        }
    }
}
