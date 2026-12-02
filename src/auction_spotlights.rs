//! Original 4661d0 activity cones, selected from the auction controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spotlight {
    pub participant: usize,
    /// Original 7f9030, smoothed toward the current bidder's seat by 464f60.
    pub turn_x: Option<u32>,
    pub tip_alpha: u8,
    pub rim_alpha: u8,
}

pub fn from_record(record: &[u8; 344], count: usize, tick: u32, turn_x: u32) -> Vec<Spotlight> {
    let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    // +70 is the no-sale flag, not the presence of a winner at +60.
    if record[0x70] != 0 {
        return Vec::new();
    }
    (0..count.min(6))
        .filter(|&slot| record[8 + slot * 12] != 0 && word(0x50) != slot as u32)
        .map(|participant| {
            use crate::gameplay_values::street;
            let follows_turn = word(0x58) == participant as u32;
            let scale = (((tick & 31) as i32 - 15).abs() + 15) as f32 * (1. / 31.);
            Spotlight {
                participant,
                turn_x: follows_turn.then_some(turn_x),
                tip_alpha: if follows_turn {
                    (street::AUCTION_SPOTLIGHT_ACTIVE_TIP_ALPHA * scale) as u8
                } else {
                    street::AUCTION_SPOTLIGHT_IDLE_TIP_ALPHA
                },
                rim_alpha: if follows_turn {
                    (street::AUCTION_SPOTLIGHT_ACTIVE_RIM_ALPHA * scale) as u8
                } else {
                    street::AUCTION_SPOTLIGHT_IDLE_RIM_ALPHA
                },
            }
        })
        .collect()
}

/// Descriptor 1..6 X coordinates from 465c40; descriptor zero is the chair.
pub fn seat_x(count: usize, participant: u32) -> f32 {
    use crate::gameplay_values::street;
    if participant as usize >= count {
        return 0.;
    }
    let mut x = ((count + 1) as f64 * f64::from(street::AUCTION_SEAT_HALF_STEP)) as f32;
    for _ in 0..=participant {
        x = (f64::from(x) - f64::from(street::AUCTION_SEAT_STEP)) as f32;
    }
    x
}

#[test]
fn production_auction_actions_remove_cones_and_retain_winner() {
    use crate::{
        ai_messages::offers::auction::{self, Command},
        player_manager::put,
    };
    let mut record = [0; 344];
    for slot in 0..3 {
        record[8 + slot * 12] = 1;
    }
    for at in [0x50, 0x60] {
        put(&mut record, at, u32::MAX);
    }
    put(&mut record, 0x58, 0);
    put(&mut record, 0x5c, 0);
    use crate::gameplay_values::street;
    let cones = from_record(&record, 3, 15, 0);
    assert_eq!(cones.len(), 3);
    assert_eq!((cones[0].tip_alpha, cones[0].rim_alpha), (123, 2));
    assert_eq!(
        (cones[1].tip_alpha, cones[1].rim_alpha),
        (
            street::AUCTION_SPOTLIGHT_IDLE_TIP_ALPHA,
            street::AUCTION_SPOTLIGHT_IDLE_RIM_ALPHA,
        )
    );
    for participant in [1, 2] {
        auction::apply(
            Command {
                action: 2,
                participant,
                amount: 0,
            },
            (&mut record[..128]).try_into().unwrap(),
            3,
            false,
            |_, _| Ok(()),
        )
        .unwrap();
        assert!(
            from_record(&record, 3, 0, 0)
                .iter()
                .all(|c| c.participant != participant as usize)
        );
    }
    assert_eq!(crate::player_manager::word(&record, 0x60), 0);
    let cones = from_record(&record, 3, 31, 0);
    assert_eq!(cones.len(), 1);
    assert_eq!((cones[0].participant, cones[0].tip_alpha), (0, 255));
    record[0x70] = 1;
    assert!(from_record(&record, 3, 0, 0).is_empty());
    record[0x70] = 0;
    put(&mut record, 0x50, 0);
    assert!(from_record(&record, 3, 0, 0).is_empty());
}
