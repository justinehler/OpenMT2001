use super::*;
use crate::{level_startup, player_manager::word, session::restore::Presentation};

struct State {
    world: level_startup::World,
    roster: level_startup::Roster,
    cards: event_cards::Deck,
    counts: crate::player_metrics::BusinessCounts,
    utilities: economy::Utilities,
    messages: crate::player_messages::Context,
    presentation: Vec<Presentation>,
}

impl State {
    fn new(image: &crate::pe::PeImage<'_>) -> Self {
        let (mut world, mut roster) = world(image);
        let mut rival = roster.manager.players[0].bytes.clone();
        put(&mut rival, 0x1bc, 1);
        put(&mut rival, 0x154, 1); // local AI inbox
        roster.manager.players.push(crate::player_manager::Player {
            reference: 0x2000,
            bytes: rival,
            auxiliaries: vec![],
        });
        roster.collect_accounts(&mut world.city).unwrap();
        let business = &mut world.ledgers.businesses[0];
        put(business, 0, 0);
        put(business, 4, 0);
        business[8..10].fill(0);
        business[0x209] = 0;
        put(business, 0x6c, 0);
        business[0xa] = 2;
        business[0x21c] = 1;
        business[0x80..0x82].copy_from_slice(&13u16.to_le_bytes());
        put(business, 0x218, 40);
        put(business, 0x20, 400f32.to_bits());
        put(business, 0x64, 100f32.to_bits());
        let building = &mut world.buildings[0];
        put(building, 0x1c, 0);
        building[0x2d] = 2;
        building[0x2c] = 1;
        put(building, 0x24, 0);
        put(building, 0x38, 200f32.to_bits());
        put(building, 0x4c, 1);
        world.catalog.info.row_mut(0).unwrap()[0x4c] = 1;
        let mut cards = event_cards::Deck::new([1, 2, 3]);
        cards.used[..5].fill(1);
        Self {
            world,
            roster,
            cards,
            counts: crate::player_metrics::BusinessCounts {
                age: 0,
                values: [0; 6],
            },
            utilities: economy::Utilities::new([0; 4]),
            messages: crate::player_messages::Context {
                arena: crate::player_messages::Arena { next: 0x30000000 },
                current_player: 0x1000,
                network: [false; 2],
                prior: [0; 48],
            },
            presentation: vec![],
        }
    }

    fn load_effect(
        &mut self,
        command: &event_cards::lifecycle::Command,
        image: &crate::pe::PeImage<'_>,
    ) {
        apply(
            command,
            &mut self.cards,
            &mut self.world.city,
            &mut self.roster,
            &mut self.counts,
            &mut self.utilities,
            &mut self.messages,
            &self.world.clock,
            image,
            Some(&mut self.presentation),
            |building, row| {
                assert_eq!(building, 0);
                assert_eq!(row[0x2d], 1, "appearance sees transferred ownership");
                Ok(())
            },
        )
        .unwrap();
    }

    fn live_effect(
        &mut self,
        command: &event_cards::lifecycle::Command,
        image: &crate::pe::PeImage<'_>,
    ) {
        let city = &mut self.world.city;
        let active: Vec<_> = self
            .roster
            .manager
            .players
            .iter()
            .map(|p| p.bytes[0x10])
            .collect();
        let notice = live_commands::event_card(
            command,
            &mut self.cards,
            &mut event_cards::effects::World {
                accounts: &mut city.ledgers.players,
                active: &active,
                businesses: &mut city.ledgers.businesses,
                buildings: &mut city.buildings,
                categories: &city.categories,
                counts: &mut self.counts,
                current: 0,
            },
            &mut event_cards::targeted::Context {
                image,
                catalog: &city.catalog.info,
                products: &city.catalog.products,
                commodities: &city.commodities.rows,
                residents: &mut city.ledgers.residents,
                tick: self.world.clock.timing[1],
                accounting: true,
                network: false,
                network_override: false,
            },
            &mut self.utilities,
            |event, world| {
                use event_cards::targeted::Call;
                let presentation = match event {
                    live_commands::Event::AccountPosted(p) if p.player == 0 && p.amount != 0. => {
                        p.into()
                    }
                    live_commands::Event::AccountPosted(_) => return Ok(()),
                    live_commands::Event::EventCardTargeted(Call::Sound { actor_is_current }) => {
                        Presentation::TargetedSound { actor_is_current }
                    }
                    live_commands::Event::EventCardTargeted(Call::BuildingAppearance {
                        building,
                    }) => Presentation::BuildingAppearance { building },
                    live_commands::Event::EventCardTargeted(Call::RefreshInterface) => {
                        Presentation::RefreshInterface
                    }
                    live_commands::Event::EventCardTargeted(Call::Message {
                        from,
                        to,
                        building,
                    }) => {
                        return live_commands::player_message(
                            [from as i32, to as i32, 0x2e, building, 0, 0, 0, -999],
                            &mut self.roster.manager,
                            &mut self.messages,
                            |event| panic!("unexpected external route {event:?}"),
                        );
                    }
                    event => panic!("unexpected live event {event:?}"),
                };
                // Sound is observed before any state mutation.
                if self.presentation.is_empty() {
                    assert_eq!(world.accounts[0].cash, 10000.);
                }
                self.presentation.push(presentation);
                Ok(())
            },
        )
        .unwrap();
        if notice.enabled {
            self.presentation
                .push(Presentation::EventCardNotice(Box::new(
                    crate::prompt_queue::card_request(
                        image,
                        &self.roster.manager.players[notice.player].bytes,
                        notice,
                    )
                    .unwrap(),
                )));
        }
        self.roster.publish_accounts(city).unwrap();
    }

    fn assert_same(&self, other: &Self) {
        assert_eq!(
            self.world.ledgers.businesses,
            other.world.ledgers.businesses
        );
        assert_eq!(self.world.buildings, other.world.buildings);
        assert_eq!(self.cards.used, other.cards.used);
        assert_eq!(self.cards.cards, other.cards.cards);
        assert_eq!(self.cards.rng, other.cards.rng);
        assert_eq!(self.cards.remaining, other.cards.remaining);
        assert_eq!(self.counts.age, other.counts.age);
        for (left, right) in self
            .roster
            .manager
            .players
            .iter()
            .zip(&other.roster.manager.players)
        {
            assert_eq!(left.bytes, right.bytes);
            assert_eq!(left.auxiliaries.len(), right.auxiliaries.len());
            for (left, right) in left.auxiliaries.iter().zip(&right.auxiliaries) {
                assert_eq!(left.bytes, right.bytes);
            }
        }
        assert_eq!(self.presentation, other.presentation);
    }
}

fn image() -> Vec<u8> {
    let mut bytes = card_image();
    crate::game_data::cards::testing::seed_card_effects(
        &mut bytes,
        &crate::game_data::cards::EffectParameters {
            lowest_cash_start: 1e9,
            highest_cash_start: -1e9,
            buyout_factor: 0.375,
            transport_categories: [1, 2, 3, 4],
            utility_categories: [5, 6, 7, 8],
        },
        &crate::game_data::cards::NoticePortraits {
            textures: std::array::from_fn(|i| 900 + i as u32),
        },
        0,
    );
    // Category promotion, building promotion, stock loss, buyout, ownership age.
    for (card, subtype) in [1, 2, 4, 8, 7].into_iter().enumerate() {
        let at = 0x534208 - 0x400000 + 0x200 + card * 20;
        put(&mut bytes, at + 8, subtype);
        put(&mut bytes, at + 12, 6);
        bytes[at + 16] = 1;
    }
    bytes
}

#[test]
fn native_targeted_save_matches_live_effects_in_saved_order() {
    let bytes = image();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    for (domain, outer, inner) in [
        (ClockDomain::Total, 100, 100),
        (ClockDomain::Normal, 79, 90),
        (ClockDomain::Total, u32::MAX, 0),
    ] {
        for reverse in [false, true] {
            let mut live = State::new(&image);
            let mut loaded = State::new(&image);
            let mut commands: Vec<_> = (0..5)
                .map(|card| {
                    Command::EventCard(event_cards::lifecycle::Command {
                        card,
                        player: 0,
                        target: 0,
                    })
                })
                .collect();
            if reverse {
                commands.reverse();
            }
            let entries: Vec<_> = commands
                .iter()
                .cloned()
                .map(|c| (c, domain, outer, inner))
                .collect();
            let saved = save(&mut live.world, &live.roster, &entries);
            let parsed = crate::save::SaveFile::parse(&saved).unwrap();
            // Read back the serialized state before replaying its native queue.
            loaded.world.ledgers = economy::Ledgers::from_saved(&parsed).unwrap();
            loaded.world.clock = parsed.clock().unwrap();
            for (building, prefix) in loaded.world.buildings.iter_mut().zip(
                parsed.building_record().unwrap()[..0x9600]
                    .as_chunks::<64>()
                    .0,
            ) {
                building[..64].copy_from_slice(prefix);
            }
            loaded.roster.publish_accounts(&loaded.world.city).unwrap();
            let mut queue = live_commands::Queue::default();
            for (event, section) in parsed
                .scheduled()
                .unwrap()
                .iter()
                .zip(parsed.sections.iter().filter(|s| s.tag == 0x4000))
            {
                super::super::super::construction::decode(
                    &parsed,
                    event,
                    section.offset,
                    &loaded.world.clock,
                    false,
                )
                .unwrap()
                .unwrap()
                .restore(&mut queue, |command| {
                    let Command::EventCard(command) = command else {
                        panic!("not a card")
                    };
                    loaded.load_effect(command, &image);
                    Ok(())
                })
                .unwrap();
            }
            let mut live_queue = live_commands::Queue::default();
            for command in commands {
                live_queue.restore_queued(command, domain, outer, inner, false);
            }
            live_queue
                .drain(&mut [100, 80], |command| {
                    let Command::EventCard(command) = command else {
                        panic!("not a card")
                    };
                    live.live_effect(command, &image);
                    Ok(())
                })
                .unwrap();
            loaded.assert_same(&live);
            assert_eq!(
                word(&loaded.world.ledgers.businesses[0], 0x78),
                if reverse { 1 } else { 2 }
            );
            assert_eq!(word(&loaded.world.ledgers.businesses[0], 0x6c), 0);
            assert_eq!(&loaded.world.ledgers.businesses[0][0x80..0x82], &[0, 0]);
            assert_eq!(
                word(&loaded.world.buildings[0], 0x30),
                if reverse { 80 } else { 0xfff0bdc1 }
            );
            assert_eq!(loaded.world.ledgers.businesses[0][0xa], 1);
            assert_eq!(loaded.roster.manager.players[1].auxiliaries.len(), 1);
            assert_eq!(loaded.world.ledgers.players[0].housing_counter, 5);
            assert_eq!(loaded.world.ledgers.players[1].housing_counter, -5);
            assert!(queue.snapshot().unwrap().is_empty());
            queue
                .drain(&mut [101, 81], |_| panic!("loaded card replayed"))
                .unwrap();
            loaded.assert_same(&live);
        }
    }
}

#[test]
fn targeted_rival_modal_matches_live_effect_and_follows_sound() {
    let bytes = image();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let mut state = State::new(&image);
    let mut live = State::new(&image);
    let command = event_cards::lifecycle::Command {
        card: 1,
        player: 1,
        target: 0,
    };
    state.load_effect(&command, &image);
    live.live_effect(&command, &image);
    state.assert_same(&live);
    assert_eq!(state.cards.used[1], 0);
    assert_eq!(word(&state.world.ledgers.businesses[0], 0x78), 2);
    assert!(matches!(
        state.presentation.as_slice(),
        [
            Presentation::TargetedSound {
                actor_is_current: false
            },
            Presentation::EventCardNotice(_),
        ]
    ));
}

#[test]
fn rival_without_modal_retains_other_actor_sound() {
    let mut bytes = image();
    bytes[0x534208 - 0x400000 + 0x200 + 20 + 16] = 0;
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let mut loaded = State::new(&image);
    let mut live = State::new(&image);
    let command = event_cards::lifecycle::Command {
        card: 1,
        player: 1,
        target: 0,
    };
    loaded.load_effect(&command, &image);
    live.live_effect(&command, &image);
    loaded.assert_same(&live);
    assert_eq!(
        loaded.presentation,
        [Presentation::TargetedSound {
            actor_is_current: false
        }]
    );
    assert_eq!(word(&loaded.world.ledgers.businesses[0], 0x78), 2);
}
