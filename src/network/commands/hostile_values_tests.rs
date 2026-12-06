//! A connected peer can name any in-range id, category or amount. Whatever it
//! sends, the authority's session must keep running.
use super::*;

/// Requests whose shape is valid but whose values are hostile: categories that
/// own no board block, the pool edges, extreme and negative amounts, bidders
/// and recipients beyond the roster.
fn hostile() -> Vec<Request> {
    let mut requests = Vec::new();
    for category in [0, 5, 7, 18, 28, 45, 51] {
        for amount in [0., 1., -1., f32::MAX, -f32::MAX, f32::MIN_POSITIVE] {
            for building in [0, 1, 599, u16::MAX] {
                requests.push(Request::demolition(
                    0,
                    2,
                    &crate::demolition::Command {
                        category,
                        building,
                        amount,
                    },
                ));
            }
        }
        for amount in [0, 1, -1, i32::MAX, i32::MIN] {
            requests.push(Request::transfer(
                0,
                Transfer {
                    category,
                    owner: 2,
                    amount,
                    due: 0,
                },
            ));
        }
    }
    for business_index in [0, 1, 599, u32::MAX] {
        for price in [0., -1., 1e30, -1e30, f32::MIN_POSITIVE] {
            for stock in [0, 1, -1, i16::MAX, i16::MIN] {
                requests.push(Request::terms(
                    0,
                    2,
                    &economy::PendingBusinessTerms {
                        business_index,
                        terms: economy::BusinessTerms {
                            stock_targets: [stock; 6],
                            prices: [price; 6],
                            rent: price,
                        },
                    },
                ));
            }
        }
    }
    for kind in [0, 1, 44, 45, u32::MAX] {
        for building in [0, 1, 599, u32::MAX] {
            requests.push(Request::business_open(
                0,
                &crate::business_open::Command {
                    kind,
                    building,
                    owner: 2,
                    stock_argument: 0,
                },
            ));
            requests.push(Request::conversion(
                0,
                &crate::business_conversion::Command {
                    kind,
                    building,
                    owner: 2,
                },
            ));
        }
    }
    for business in [0, 1, 599, u32::MAX] {
        for player in [0, 1, 5, 6, u8::MAX] {
            requests.push(Request::business_sale(
                0,
                &crate::business_sale::Command { business, player },
            ));
        }
    }
    for building in [0, 1, 599, u32::MAX] {
        requests.push(Request::takeover(
            0,
            2,
            &crate::business_takeover::Command { building },
        ));
    }
    for category in [0, 5, 7, 45, 51] {
        for rectangle in [[0, 0, 1, 1], [0, 0, 6, 6], [-5, -5, 3, 3], [0, 0, 100, 100]] {
            for height in [0, 1, 30, 255] {
                requests.push(Request::construction(
                    0,
                    &crate::construction::Command {
                        category,
                        rectangle,
                        height,
                        kind: 2,
                        business: 44,
                        variation: 0,
                        quality: 2,
                        owner: 2,
                        components: [f32::MAX, -f32::MAX, 0., 1.],
                    },
                ));
            }
        }
    }
    // Auction descriptors: category, bidder and recipient words at the edges.
    let descriptor = |kind: u32, delayed: bool, words: &[(usize, u32)]| {
        let mut d = [0; 52];
        put(&mut d, 4, kind);
        d[16] = u8::from(delayed);
        for &(at, value) in words {
            put(&mut d, at, value);
        }
        d
    };
    for category in [0, 5, 7, 18, 28, 45, 51] {
        for bidder in [0, 1, 5, u32::MAX] {
            for amount in [0, 1, u32::MAX, i32::MIN as u32] {
                requests.push(Request::auction(
                    0,
                    0,
                    descriptor(0x1d, true, &[(20, category), (24, bidder), (28, amount)]),
                    0,
                ));
            }
        }
        requests.push(Request::auction(
            0,
            0,
            descriptor(0x19, true, &[(20, category)]),
            0,
        ));
        requests.push(Request::auction(
            0,
            0,
            descriptor(0x16, true, &[(20, 1), (24, category)]),
            0,
        ));
    }
    for kind in 0x27..=0x2a {
        for recipient in 0..6 {
            let mut d = descriptor(kind, false, &[]);
            d[0x15] = recipient;
            requests.push(Request::auction(0, 0, d, 0));
        }
    }
    requests
}

#[test]
fn hostile_in_range_values_never_end_the_authoritys_session() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    let requests = hostile();
    assert!(requests.len() > 500, "{} hostile requests", requests.len());
    for (order, request) in requests.into_iter().enumerate() {
        let mut session = TestSession::new(&image, &board);
        session.controls.network_enabled = true;
        let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(4)]).unwrap();
        let kind = request.kind;
        // Admission may refuse the request outright; that is a refusal too.
        if adapter
            .enqueue(
                &Commit {
                    order: 0,
                    due: 125,
                    request,
                },
                &mut session.queue,
                &mut session.world.city.categories,
                100,
            )
            .is_err()
        {
            continue;
        }
        while session.world.clock.timing[0] < 125 {
            if let Err(error) = session.try_tick(&image, &board) {
                panic!("hostile request #{order} (kind {kind:#x}) stopped the session: {error}");
            }
        }
        assert_eq!(
            session.network_ended, 0,
            "request #{order} (kind {kind:#x})"
        );
        assert!(!session.controls.abort, "request #{order} (kind {kind:#x})");
    }
}

#[test]
fn hostile_event_card_targets_never_end_the_authoritys_session() {
    let (_, binding, _) = owner();
    let board_bytes = image_bytes();
    let board_image = crate::pe::PeImage::parse(&board_bytes).unwrap();
    let board = crate::board::Board::from_v14(&board_image).unwrap();
    for subtype in 0..=9 {
        let mut bytes = image_bytes();
        let card = 0x534208 - 0x400000 + 0x200;
        crate::game_data::cards::seed_fixture(&mut bytes, card);
        put(&mut bytes, card + 8, subtype);
        put(&mut bytes, card + 12, 6);
        let image = crate::game_data::test_support::session_image(&bytes).unwrap();
        for player in [0, 1, 5, u32::MAX] {
            for target in [0, 1, 5, 7, 18, 45, 51, 52, 599, 600, -1] {
                let mut session = TestSession::new(&image, &board);
                session.controls.network_enabled = true;
                session.deck.used[0] = 1;
                let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(4)]).unwrap();
                let request = Request::event_card(
                    0,
                    &crate::event_cards::lifecycle::Command {
                        card: 0,
                        player,
                        target,
                    },
                );
                if adapter
                    .enqueue(
                        &Commit {
                            order: 0,
                            due: 125,
                            request,
                        },
                        &mut session.queue,
                        &mut session.world.city.categories,
                        100,
                    )
                    .is_err()
                {
                    continue;
                }
                while session.world.clock.timing[0] < 125 {
                    if let Err(error) = session.try_tick(&image, &board) {
                        panic!(
                            "card subtype {subtype}, player {player}, target {target} stopped the session: {error}"
                        );
                    }
                }
                assert_eq!(session.network_ended, 0);
                assert!(!session.controls.abort);
            }
        }
    }
}
