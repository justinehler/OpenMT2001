//! Synthetic state at the scheduler/pending-pool load boundary. Asset/script
//! preparation is covered separately by the original-backed Session tests.
use super::*;
use crate::session::restore::event_cards::tests::{card, card_image};
use sha2::{Digest, Sha256};

struct State {
    world: level_startup::World,
    roster: level_startup::Roster,
    queue: live_commands::Queue,
    cards: crate::event_cards::Deck,
}

impl State {
    fn new(image: &crate::pe::PeImage<'_>) -> Self {
        let (mut world, roster) = world(image);
        // Pending transitions have no absolute due word. Stage1/progress -1
        // means the construction completes on the next normal-world update.
        world.pending_world.count = 1;
        world.pending_world.records[0] = [0, 0, 1, 1, u32::MAX, 7, 0];
        put(&mut world.buildings[0], 0x14, 2);
        let mut queue = live_commands::Queue::default();
        queue.restore_queued(card(0), ClockDomain::Total, 100, 100, false);
        queue.restore_queued(card(1), ClockDomain::Total, 101, 101, false);
        let mut cards = crate::event_cards::Deck::new([1, 2, 3]);
        cards.used[..2].fill(1);
        Self {
            world,
            roster,
            queue,
            cards,
        }
    }

    fn save(&mut self, image: &crate::pe::PeImage<'_>, autosave: bool) -> Vec<u8> {
        encode_with_cards(
            &mut self.world,
            &mut self.roster,
            &self.queue,
            image,
            autosave,
            &self.cards,
            None,
        )
        .unwrap()
    }

    fn load(bytes: &[u8], image: &crate::pe::PeImage<'_>) -> Self {
        // Recreate the same deterministic, synthetic city, then use the real
        // native readers and extension queue replacement from Session load.
        // This fixture has no asset-dependent geometry or script-created rows.
        let mut state = Self::new(image);
        state.queue = live_commands::Queue::default();
        let save = SaveFile::parse(bytes).unwrap();
        state.world.clock = save.clock().unwrap();
        state.world.pending_world = save.pending_world().unwrap();
        let ledgers = economy::Ledgers::from_saved(&save).unwrap();
        state.world.ledgers.players = ledgers.players;
        state.world.ledgers.businesses = ledgers.businesses;
        state.world.ledgers.residents.accounts = ledgers.residents.accounts;
        // Native tag10 contains only occupied rows. Keep the complete reset
        // pool, allocate each actor, and perform the production movement fixup.
        for bytes in save.residents().unwrap().nodes {
            let slot = u16::from_le_bytes(bytes[0x148..].try_into().unwrap()) as usize;
            let actor = state.world.creation.auxiliary.allocate(&[0; 284]).unwrap();
            let mut node =
                crate::resident::Resident::from_runtime_bytes(*bytes, 1, actor as u32 + 1);
            node.restore_saved_movement(
                actor as u32 + 1,
                state.world.creation.auxiliary.get_mut(actor).unwrap(),
                &[[0.; 2]; 52],
            )
            .unwrap();
            state.world.ledgers.residents.nodes[slot] = node;
            state.world.ledgers.residents.active_count += 1;
        }
        let deferred = verified_modern_presentation_queue(&save).unwrap();
        for ((event, section), defer) in save
            .scheduled()
            .unwrap()
            .iter()
            .zip(save.sections.iter().filter(|s| s.tag == 0x4000))
            .zip(deferred)
        {
            decode(&save, event, section.offset, &state.world.clock, defer)
                .unwrap()
                .unwrap()
                .restore(&mut state.queue, |_| panic!("modern card ran during load"))
                .unwrap();
        }
        let extension = crate::save::extension::Extension::parse(&save)
            .unwrap()
            .unwrap();
        let city = &mut state.world.city;
        crate::session_save::restore_resident_runtime(
            &mut city.ledgers.residents,
            &mut city.creation.auxiliary,
            extension.required(5).unwrap(),
        )
        .unwrap();
        let mut deck = Input::new(extension.required(8).unwrap());
        state.cards.rng = [
            deck.word().unwrap(),
            deck.word().unwrap(),
            deck.word().unwrap(),
        ];
        for card in &mut state.cards.cards {
            *card = deck.word().unwrap();
        }
        state.cards.remaining = deck.word().unwrap();
        state.cards.used.copy_from_slice(deck.take(83).unwrap());
        deck.end().unwrap();
        state.queue = restore_command_queue(extension.required(9).unwrap()).unwrap();
        state.roster.publish_accounts(&state.world.city).unwrap();
        state
    }

    fn advance(&mut self, image: &crate::pe::PeImage<'_>) -> Vec<f32> {
        let board = crate::board::Board::from_v14(image).unwrap();
        let mut population = population(&self.world.city, image).unwrap();
        let mut utilities = economy::Utilities::new([0; 4]);
        let mut messages = crate::player_messages::Context {
            arena: crate::player_messages::Arena { next: 0x30000000 },
            current_player: self.roster.status.current_player,
            network: [false; 2],
            prior: [0; 48],
        };
        let mut postings = Vec::new();
        let mut runtime = live_commands::Runtime {
            city: &mut self.world.city,
            roster: &mut self.roster,
            population: &mut population,
            utilities: &mut utilities,
            message_context: &mut messages,
            event_cards: &mut self.cards,
            board: &board,
        };
        let mut context = live_commands::CommandContext {
            image,
            clock: &mut self.world.clock,
            accounting_enabled: false,
            notifications: false,
            tutorial_state: 0,
            network_enabled: false,
            network_override: false,
            utility_factor: 0.,
        };
        // Session's Scheduler stage drains at the current clocks, before the
        // clock increment, and its normal-world stage advances pending rows.
        self.queue
            .drain(
                &mut [context.clock.timing[0], context.clock.timing[1]],
                |command| {
                    runtime.apply(command, &mut context, &mut Geometry, |event| {
                        if let Event::AccountPosted(p) = event {
                            postings.push(p.amount);
                        }
                        Ok(())
                    })
                },
            )
            .unwrap();
        runtime
            .city
            .pending_world
            .advance(
                &mut runtime.city.buildings,
                &mut crate::pending_world::Controls {
                    network_enabled: false,
                    network_override: false,
                    effect_model_reference: 0,
                },
                |event, _, _, _| panic!("unexpected pending callback {event:?}"),
            )
            .unwrap();
        let city = &mut runtime.city;
        for resident in city
            .ledgers
            .residents
            .nodes
            .iter_mut()
            .filter(|r| r.is_active())
        {
            if resident.as_bytes()[0x7e] & 4 != 0 {
                let actor = city
                    .creation
                    .auxiliary
                    .get_mut(resident.auxiliary_slot().unwrap())
                    .unwrap();
                let done = resident.advance_movement(actor);
                resident
                    .finish_movement_update(actor, &[[0.; 2]; 52], done)
                    .unwrap();
            }
        }
        context.clock.timing[0] += 1;
        context.clock.timing[1] += 1;
        postings
    }

    fn digest(&self) -> [u8; 32] {
        // Hash every mutable record in this synthetic state, including all
        // resident slots/accounts, both player ledger banks, queue and pending
        // rows. The frontend checkpoint helper omits queues/pending/deck state.
        let mut hash = Sha256::new();
        hash.update(crate::session_save::words(
            self.world
                .clock
                .timing
                .into_iter()
                .chain(self.world.clock.calendar),
        ));
        hash.update(self.world.categories.as_flattened());
        hash.update(self.world.buildings.as_flattened());
        hash.update(self.world.ledgers.businesses.as_flattened());
        hash.update(self.world.ledgers.residents.active_count.to_le_bytes());
        for node in &self.world.ledgers.residents.nodes {
            hash.update(node.as_bytes());
            hash.update([node.active_byte()]);
            hash.update(node.auxiliary_reference().to_le_bytes());
        }
        for account in &self.world.ledgers.residents.accounts {
            hash.update(account.as_bytes());
        }
        hash.update(self.world.creation.auxiliary.slots().as_flattened());
        for account in &self.world.ledgers.players {
            let mut bytes = [0; 0x1b8];
            account.write_runtime(&mut bytes).unwrap();
            hash.update(bytes);
        }
        for player in &self.roster.manager.players {
            hash.update(&player.bytes);
        }
        hash.update(self.world.pending_world.to_bytes());
        hash.update(crate::session_save::words(
            self.world.pending_world.counters,
        ));
        for (domain, outer, admission, direct, command) in self.queue.snapshot().unwrap() {
            let (header, packet) =
                crate::session_save::scheduled_record(domain, outer, admission, direct, command)
                    .unwrap();
            hash.update(header);
            hash.update(packet);
        }
        hash.update(crate::session_save::words(
            self.cards
                .rng
                .into_iter()
                .chain(self.cards.cards)
                .chain([self.cards.remaining]),
        ));
        hash.update(self.cards.used);
        hash.finalize().into()
    }
}

#[test]
fn due_now_next_tick_and_pending_completion_continue_identically() {
    let bytes = card_image();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for autosave in [false, true] {
        let mut control = State::new(&image);
        let bytes = control.save(&image, autosave);
        let mut loaded = State::load(&bytes, &image);
        assert_eq!(loaded.digest(), control.digest(), "zero resumed ticks");
        for tick in 0..4 {
            let expected = control.advance(&image);
            assert_eq!(loaded.advance(&image), expected);
            assert_eq!(
                expected,
                match tick {
                    0 => vec![11.],
                    1 => vec![-3.],
                    _ => vec![],
                }
            );
            assert_eq!(
                loaded.digest(),
                control.digest(),
                "after {} ticks",
                tick + 1
            );
            assert_eq!(loaded.world.pending_world.count, 0);
            assert_eq!(
                crate::session_save::word(&loaded.world.buildings[0], 0x14),
                4
            );
        }
    }
}

fn moving_resident() -> crate::resident::Resident {
    let mut bytes = [0; 330];
    bytes[0x7e] = 4;
    put(&mut bytes, 0xf0, 1);
    for (at, value) in [
        (0xf4, 480f32),
        (0xfc, 460.),
        (0x100, 500.),
        (0x108, 460.),
        (0x110, 1.),
        (0x11c, 20.),
        (0x120, 2.),
    ] {
        put(&mut bytes, at, value.to_bits());
    }
    crate::resident::Resident::from_runtime_bytes(bytes, 1, 1)
}

#[test]
fn native_load_movement_explains_zero_tick_digest_difference() {
    let mut control = moving_resident();
    let mut loaded = crate::resident::Resident::from_runtime_bytes(*control.as_bytes(), 1, 1);
    let before = Sha256::digest(control.as_bytes());
    loaded
        .restore_saved_movement(1, &mut [0; 284], &[[0.; 2]; 52])
        .unwrap();
    assert_ne!(Sha256::digest(loaded.as_bytes()), before);
    assert_eq!(
        crate::session_save::word(loaded.as_bytes(), 0xf4),
        482f32.to_bits()
    );
    assert_eq!(
        crate::session_save::word(loaded.as_bytes(), 0x11c),
        18f32.to_bits()
    );
    // An independent call to the per-tick movement consumer explains both
    // movement fields; load also refreshes local pose +ac/+b0/+b4.
    control.advance_movement(&mut [0; 284]);
    assert_eq!(
        &control.as_bytes()[0xf4..0x148],
        &loaded.as_bytes()[0xf4..0x148]
    );
}

#[test]
fn optional_art_and_labels_preserve_synthetic_city_ticks_with_one_notice_each() {
    use crate::executable::notice::Report;
    let report = Report::default();
    let _scope = report.enter();
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    let mut city = State::new(&image);
    let mut control = State::new(&image);
    let index = crate::archive::ArchiveIndex {
        header_words: [0; 8],
        version: 0,
        header_flags: 0,
        entries: vec![],
    };
    let language =
        crate::packed_language::PackedLanguage::parse(&[95, 0], (0..95).collect()).unwrap();
    for _ in 0..3 {
        assert!(crate::city_light_locators::optional(&index, &[]).is_none());
        assert!(!language.row(999).unwrap().is_empty());
        assert_eq!(city.advance(&image), control.advance(&image));
        assert_eq!(city.digest(), control.digest());
    }
    // The retry capability is resolved, so it is not a degradation. Blank
    // catalogues may independently lack their business and commodity labels.
    let rows: Vec<_> = report
        .notices()
        .into_iter()
        .filter(|row| {
            matches!(
                row.feature.as_str(),
                "Ambient lights" | "Labels" | "Business labels" | "Commodity labels"
            )
        })
        .collect();
    let data = image.game_data().unwrap();
    let mut missing_catalogues = 0;
    for (key, feature) in [
        (crate::game_data::BUSINESS_LABELS, "Business labels"),
        (crate::game_data::COMMODITY_LABELS, "Commodity labels"),
    ] {
        let missing = usize::from(data.get(key).is_err());
        missing_catalogues += missing;
        assert_eq!(
            rows.iter().filter(|row| row.feature == feature).count(),
            missing
        );
    }
    assert_eq!(rows.len(), 2 + missing_catalogues);
    assert_eq!(
        rows.iter()
            .filter(|row| row.feature == "Ambient lights")
            .count(),
        1
    );
    assert_eq!(rows.iter().filter(|row| row.feature == "Labels").count(), 1);
}
