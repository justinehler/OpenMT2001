//! The weighted stage choice reads the live manager count, not the roster size.
//! Synthetic; no original executable or captures are needed.
use super::income_tests::income_image;
#[cfg(feature = "lua4")]
use super::income_tests::{player, with_image};
use super::*;
use crate::player_manager::put;

const DEVELOP: u32 = 1;
const ACQUIRE: u32 = 2;

#[cfg(feature = "lua4")]
#[test]
fn auction_stage_choices_stop_35_ticks_before_room_without_an_extra_draw() {
    let (choices, draws, _) = auction_stage_choices(552, false);
    let room_tick = 224185;
    assert_eq!(choices.last(), Some(&(room_tick - 35)));
    assert!(!choices.contains(&(room_tick - 30)));
    assert_eq!(
        choices,
        (room_tick - 300..=room_tick - 35)
            .step_by(5)
            .collect::<Vec<_>>()
    );
    assert_eq!(draws, 54);
}

#[cfg(feature = "lua4")]
#[test]
fn announcement_save_load_keeps_stage_cutoff_and_lcg_draws() {
    let uninterrupted = auction_stage_choices(553, false);
    let resumed = auction_stage_choices(553, true);
    assert_eq!(uninterrupted.0.last(), Some(&(224185 - 30)));
    assert_eq!(uninterrupted.1, 55);
    assert_eq!(resumed, uninterrupted);
}

#[cfg(feature = "lua4")]
fn auction_stage_choices(initial_countdown: u32, reload: bool) -> (Vec<u32>, usize, u32) {
    use crate::ai_messages::offers::auction::{admission::Presentation, announcement};

    let mut bytes = image();
    put(&mut bytes, 0x500004 - 0x400000 + 0x1000, 0x12345678);
    let mut result = None;
    with_image(&bytes, |world, image| {
        let mut chooser = player();
        put(&mut chooser.bytes, 0, 0x500000);
        put(&mut chooser.bytes, 4, 2000f32.to_bits());
        put(&mut chooser.bytes, 0xc, u32::MAX); // No current action.
        put(&mut chooser.bytes, 0x14 + 152, 750f32.to_bits());
        put(&mut chooser.bytes, 0x240, 2);
        chooser.bytes[0x1401] = 1;
        // Use a nonconstant LCG so its final state detects every extra draw.
        let seed = 12345u32;
        let multiplier = 214013u32;
        let increment = 2531011u32;
        put(&mut chooser.bytes, 0x224, seed);
        put(&mut chooser.bytes, 0x228, multiplier);
        put(&mut chooser.bytes, 0x22c, increment);
        for category in world.categories.iter_mut() {
            category[5] = 2;
        }
        let mut owner = player();
        owner.reference = 2;
        owner.bytes[0x1bc] = 1;
        let time = crate::ai_selection::Time { hour: 5, year: 2 };
        world.strategy_time = Some(time);
        let mut profiles = [[0; 0x650]];
        profiles[0][0x5be] = 10;
        let mut dispatch = announcement::Dispatch::default();
        dispatch.show_announcement();
        assert_eq!(dispatch.advance(1), 1);
        let mut presentation = Presentation {
            countdown: initial_countdown,
            visible: true,
            announcement: [1, 0, 550],
            ..Default::default()
        };
        // The message promotion adds one announcement update. Two ordinary
        // interface callbacks run per total tick; AI updates run every five.
        dispatch.show_message();
        let room_tick = 224185;
        let mut choices = Vec::new();
        let mut observed_draws = 0;
        for tick in room_tick - 300..=room_tick {
            if tick == room_tick - 100 {
                dispatch.show_message();
            }
            for _ in 0..dispatch.advance(2) {
                announcement::advance(&mut presentation, true, false, |_, _| Ok(0)).unwrap();
            }
            if reload && tick == room_tick - 300 {
                use crate::session_save::{AuctionContinuation, AuctionHostState};
                let mut auction = crate::ai_messages::offers::auction::State::default();
                auction.controller.reference = 0x7f4758;
                auction.controller.active_count = 1;
                auction.controller.record[0x7d] = 1;
                put(&mut auction.controller.record, 4, 1);
                put(&mut auction.controller.record, 0x80, presentation.countdown);
                put(&mut auction.controller.record, 0x84, 0);
                put(&mut auction.controller.record, 0x88, 550);
                auction.presentation = presentation;
                assert_eq!(
                    auction.presentation.countdown, 550,
                    "no native rounding at checkpoint"
                );
                let host = AuctionHostState {
                    controls: Default::default(),
                    visible: false,
                    interface_ticks: 2,
                    announcement_seconds: None,
                    announcement_dispatch: dispatch,
                };
                let saved =
                    AuctionContinuation::capture_state(&auction, 0, 1, Some(host), 0).unwrap();
                // Serialize the actual native auction section beside its engine
                // continuation, then use the production parser and native reader.
                let mut bytes = Vec::new();
                for (tag, payload) in [
                    (0x200u32, vec![0; 20]),
                    (0x400, crate::session_save::words([0, 0, 0, 0, 0, 1])),
                    (0x8000, auction.controller.record.to_vec()),
                ] {
                    bytes.extend(tag.to_le_bytes());
                    bytes.extend((payload.len() as u32).to_le_bytes());
                    bytes.extend(payload);
                }
                bytes.extend(u32::MAX.to_le_bytes());
                bytes.extend([0; 4]);
                crate::save::extension::append_version(&mut bytes, &[(14, saved.encode())], 2)
                    .unwrap();
                let file = crate::save::SaveFile::parse(&bytes).unwrap();
                let extension = crate::save::extension::Extension::parse(&file)
                    .unwrap()
                    .unwrap();
                let saved = AuctionContinuation::decode(extension.required(14).unwrap()).unwrap();
                saved.validate_native(&file).unwrap();
                let mut restored = crate::ai_messages::offers::auction::State::default();
                crate::auction_restore::restore(
                    file.auction().unwrap().unwrap(),
                    &mut restored,
                    &mut [[0; 380]; 2],
                    &[1],
                    0,
                    1,
                    |_, _, p, _| {
                        p.visible = true;
                        Ok(())
                    },
                )
                .unwrap();
                saved.apply_presentation(&mut restored.presentation);
                presentation = restored.presentation;
                dispatch = saved.host.unwrap().announcement_dispatch;
            }
            if tick % 5 != 0 {
                continue;
            }
            let before = word(&chooser.bytes, 0x224);
            // Keep unrelated offer/finance services inert. The controller,
            // auction guard, strategic selector and weighted chooser are real.
            put(&mut chooser.bytes, 8, 1);
            ai_tick::advance(
                &mut chooser,
                &mut profiles,
                &mut ai_tick::Controls {
                    normal_tick: tick,
                    day_tick: tick,
                    event_gate: false,
                },
                image,
                |call, player, profiles, _| {
                    match call.address {
                        0x47b870 => {
                            crate::ai_guards::auction(
                                player,
                                profiles,
                                Some(crate::ai_guards::Auction {
                                    active: tick < room_tick,
                                    progress: presentation.countdown as i32,
                                }),
                            )?;
                        }
                        0x47b8f0 => return Ok(1),
                        0x47b240 => {
                            crate::ai_selection::select(
                                player,
                                profiles,
                                image,
                                time,
                                |call, player, _| {
                                    Ok(crate::ai_selection::Reply {
                                        value: match call.address {
                                            0x467820 => {
                                                choices.push(tick);
                                                choose_stage(
                                                    player,
                                                    &[None, Some(&owner)],
                                                    image,
                                                    world,
                                                )?
                                            }
                                            0x46c870 => u32::MAX, // No landscaping target.
                                            0x466fa0 | 0x476a70 => 0,
                                            other => panic!("unexpected planner call {other:x}"),
                                        },
                                        output: 0,
                                    })
                                },
                            )?;
                        }
                        0x466fa0 | 0x47d6a0 | 0x4779b0 | 0x47b3e0 | 0x467690 | 0x467370
                        | 0x467440 | 0x468670 | 0x12345678 => {}
                        other => panic!("unexpected controller call {other:x}"),
                    }
                    Ok(0)
                },
            )
            .unwrap();
            observed_draws += usize::from(word(&chooser.bytes, 0x224) != before);
        }
        let expected = (0..observed_draws).fold(seed, |state, _| {
            state.wrapping_mul(multiplier).wrapping_add(increment)
        });
        assert_eq!(word(&chooser.bytes, 0x224), expected);
        assert_eq!(word(&chooser.bytes, 0x240), 7);
        result = Some((choices, observed_draws, expected));
    });
    result.unwrap()
}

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
