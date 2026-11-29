//! The weighted stage choice reads the live manager count, not the roster size.
//! Synthetic; no original executable or captures are needed.
use super::income_tests::{income_image, player, with_image};
use super::*;
use crate::player_manager::put;

const DEVELOP: u32 = 1;
const ACQUIRE: u32 = 2;

fn image() -> Vec<u8> {
    let mut bytes = income_image(false);
    for (address, value) in [(0x525bb0, 500.0f32), (0x525ca0, 1000.0), (0x5250e0, 0.01)] {
        put(&mut bytes, address - 0x400000 + 0x1000, value.to_bits());
    }
    bytes
}

struct Seats {
    active: [bool; 6],
    businesses: [i32; 6],
    /// The manager's +0c word: roster slots minus closed and eliminated players.
    live: u32,
    chooser_businesses: u16,
    /// Finished-day income; above 1000 it adds 50 per started hundred to acquiring.
    income: f32,
}

/// One 467820 call by slot 1 of six, drawing `draw` from its private generator.
/// Returns the stage.
fn choose(seats: &Seats, draw: u32) -> u32 {
    let bytes = image();
    let mut stage = None;
    with_image(&bytes, |world, image| {
        let mut players: Vec<_> = (0..6u8)
            .map(|slot| {
                let mut player = player();
                // OwnsGroup compares object references, not roster IDs.
                player.reference = u32::from(slot) + 1;
                player.bytes[0x1bc] = slot;
                player.bytes[0x10] = u8::from(seats.active[usize::from(slot)]);
                player
            })
            .collect();
        let mut chooser = players.remove(1);
        chooser.bytes[0xb44..0xb46].copy_from_slice(&seats.chooser_businesses.to_le_bytes());
        // Bank 1 holds the finished day while bank 0 is current.
        put(&mut chooser.bytes, 0x14 + 152, seats.income.to_bits());
        // A zero multiplier makes the next state, and so the draw, the increment.
        put(&mut chooser.bytes, 0x22c, draw << 16);
        let mut peers: Vec<_> = players.iter().map(Some).collect();
        peers.insert(1, None);
        // Keep every district owned by slot 5, so that neither the district
        // completion nor the landscaping contributions apply to slot 1.
        for category in world.categories.iter_mut() {
            category[5] = 6;
        }
        world.strategy_time = Some(crate::ai_selection::Time { hour: 5, year: 2 });
        world.active_player_count = seats.live;
        world.business_counts.as_mut().unwrap().values = seats.businesses;
        stage = Some(choose_stage(&mut chooser, &peers, image, world).unwrap());
        assert_eq!(word(&chooser.bytes, 0x224), draw << 16, "one draw");
    });
    stage.unwrap()
}

#[test]
fn stage_choice_ignores_seats_past_the_live_player_count() {
    // Slot 3 is out, so only slots 0..4 are compared: slots 2 and 4 own more
    // than the chooser (40 each, 80 in all) and slot 5 is never looked at.
    let mut seats = Seats {
        active: [true, true, true, false, true, true],
        businesses: [0, 2, 9, 0, 13, 10],
        live: 5,
        chooser_businesses: 2,
        income: 1350.0,
    };
    // Income 1350 contributes 200 to acquire; the two larger rivals contribute
    // 80 to develop. All other entries are zero. Compare draw % 281 with 200.
    assert_eq!(choose(&seats, 200), ACQUIRE);
    assert_eq!(choose(&seats, 201), DEVELOP);
    assert_eq!(choose(&seats, 280), DEVELOP);
    assert_eq!(choose(&seats, 281), ACQUIRE);
    // The first choice of the step sequence develops, the second acquires.
    assert_eq!(choose(&seats, 253 + 3 * 281), DEVELOP);
    assert_eq!(choose(&seats, 53 + 2 * 281), ACQUIRE);
    // Before anyone is out, all six are active and slot 5 contributes another
    // 40 to develop: acquire 200, develop 120, hence draw % 321 against 200.
    seats.active.fill(true);
    seats.live = 6;
    assert_eq!(choose(&seats, 281), DEVELOP);
}

#[test]
fn stage_choice_keeps_all_six_live_rivals() {
    let seats = Seats {
        active: [true; 6],
        businesses: [0, 2, 9, 0, 13, 10],
        live: 6,
        chooser_businesses: 2,
        income: 1350.0,
    };
    // Acquire 200 from income, develop 120 from three larger rivals. Including
    // all six slots preserves the unbounded walk's draw % 321 <= 200 rule.
    for (draw, stage) in [
        (0, ACQUIRE),
        (200, ACQUIRE),
        (201, DEVELOP),
        (281, DEVELOP),
        (320, DEVELOP),
        (321, ACQUIRE),
    ] {
        assert_eq!(choose(&seats, draw), stage, "draw {draw}");
    }
}

#[test]
fn rival_in_a_late_seat_adds_no_weight_once_three_players_are_out() {
    // Three of six are out. The only larger rival sits in slot 3, past the
    // three compared slots. Income 750 contributes zero to both scores, and
    // every other entry is zero too: acquire 0, develop 0, every draw acquires.
    let mut seats = Seats {
        active: [true, true, false, true, false, false],
        businesses: [0, 10, 0, 22, 0, 0],
        live: 3,
        chooser_businesses: 10,
        income: 750.0,
    };
    for draw in [0, 1, 2, 40, 5414, 32767] {
        assert_eq!(choose(&seats, draw), ACQUIRE, "draw {draw}");
    }
    // With all six live, only slot 3 is larger: acquire 0, develop 40. The
    // very same draw 1 now develops; draw % 41 == 0 still acquires.
    seats.active.fill(true);
    seats.live = 6;
    assert_eq!(choose(&seats, 0), ACQUIRE);
    assert_eq!(choose(&seats, 1), DEVELOP);
    assert_eq!(choose(&seats, 40), DEVELOP);
    assert_eq!(choose(&seats, 41), ACQUIRE);
    assert_eq!(choose(&seats, 42), DEVELOP);
}
