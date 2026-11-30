use super::*;
use openmt2001::{event_cards, live_commands, session::restore::Presentation};

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub(super) fn rival_native_load<'data>(
    saved: &[u8],
    image: &openmt2001::pe::PeImage<'data>,
    board: &openmt2001::board::Board,
    file: &openmt2001::build_file::BuildFile<'data>,
    load: impl Fn(&[u8]) -> Result<Session<'data>, String>,
) {
    // SAVE_ONE supplies the native city. Add a second original-format player
    // and due commands without an engine extension, as in the targeted test.
    let parsed = SaveFile::parse(saved).unwrap();
    let mut native = saved[..parsed.sections[0].offset].to_vec();
    let metadata = parsed.sections.iter().find(|s| s.tag == 0x80000).unwrap();
    let player = parsed.sections.iter().find(|s| s.tag == 0x40).unwrap();
    assert_eq!(parsed.players().unwrap().len(), 1);
    for section in &parsed.sections {
        if section.tag == 0x4000 {
            continue;
        }
        native
            .extend_from_slice(&saved[section.offset..section.offset + 8 + section.payload.len()]);
        if section.offset == player.offset {
            native.extend_from_slice(
                &saved[metadata.offset..metadata.offset + 8 + metadata.payload.len()],
            );
            let mut rival = player.payload.to_vec();
            // The original notice gate is actor != current, for both AI and
            // human rivals. This one is a computer opponent on this machine,
            // as in a single-player game: replies reach its own inbox instead
            // of the network. Give it the AI controller (48c800 then builds the
            // AI player) and a character the human has not taken.
            let character = (word(&rival, 0x14c) + 1) % 10;
            rival[0x14c..0x150].copy_from_slice(&character.to_le_bytes());
            rival[0x150..0x154].copy_from_slice(&1u32.to_le_bytes());
            // Player+0x0c (payload+8) is the identity of the offer a computer
            // player is waiting on, -1 for none (466870, 469bf0). A human
            // record carries an unrelated leftover there. The due cards run
            // while the file is read, with the saved word, and their messages
            // record it; only afterwards does 4bbd20 reset the AI.
            rival[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
            rival[0x154..0x1b4].fill(0);
            rival[0x154..0x159].copy_from_slice(b"Rival");
            // Exercise the normal held-card reply/deck rebuild before the due
            // card releases its flag; no load-specific RNG path is permitted.
            rival[0x1b4..0x1b8].copy_from_slice(&71u32.to_le_bytes());
            native.extend_from_slice(&0x40u32.to_le_bytes());
            native.extend_from_slice(&(rival.len() as u32).to_le_bytes());
            native.extend(rival);
        }
    }
    let last = parsed.sections.last().unwrap();
    native.extend_from_slice(&saved[last.offset + 8 + last.payload.len()..]);
    let mut live = load(&native).unwrap();
    let current = live
        .roster
        .manager
        .players
        .iter()
        .position(|p| p.reference == live.roster.status.current_player)
        .unwrap();
    assert_eq!(current, 0);
    let rival = &live.roster.manager.players[1].bytes;
    assert_eq!(word(rival, 0x154), 1, "the rival is a local AI player");
    assert_ne!(
        word(rival, 0x150),
        word(&live.roster.manager.players[0].bytes, 0x150)
    );
    let target = live
        .world
        .buildings
        .iter()
        .position(|b| b[0x3f] != 0 && b[0x2d] == 1 && word(b, 0x1c) != u32::MAX)
        .unwrap();
    // The business the last card moves to the rival (building+1c, 4455a0).
    let transferred = word(&live.world.buildings[target], 0x1c) as usize;
    let rival_owner = live.roster.manager.players[1].bytes[0x1bc] + 1;
    assert_ne!(live.world.ledgers.businesses[transferred][0xa], rival_owner);
    let find = |kind, raw: Option<u32>| {
        (0..83)
            .find(|&card| {
                let row = event_cards::lifecycle::card_row(image, card).unwrap();
                word(row, 12) == kind && raw.is_none_or(|raw| word(row, 8) == raw) && row[16] != 0
            })
            .unwrap()
    };
    let commands: Vec<_> = [find(1, None), find(6, Some(4)), find(6, Some(8))]
        .into_iter()
        .map(|card| {
            live_commands::Command::EventCard(event_cards::lifecycle::Command {
                card,
                player: 1,
                target: target as i32,
            })
        })
        .collect();
    let tick = live.world.clock.timing[0];
    let parsed = SaveFile::parse(&native).unwrap();
    let insert = parsed
        .sections
        .iter()
        .find(|s| {
            matches!(
                s.tag,
                0x8000 | 0x10000 | 0x40000 | 0x200000 | 0x20000 | 0x400000
            )
        })
        .unwrap()
        .offset;
    let mut changed = native[..insert].to_vec();
    for command in &commands {
        let (header, packet) = openmt2001::session_save::scheduled_record(
            openmt2001::scheduler::ClockDomain::Total,
            tick,
            tick,
            false,
            command,
        )
        .unwrap();
        changed.extend_from_slice(&0x4000u32.to_le_bytes());
        changed.extend_from_slice(&((header.len() + packet.len()) as u32).to_le_bytes());
        changed.extend(header);
        changed.extend(packet);
    }
    changed.extend_from_slice(&native[insert..]);
    let mut loaded = load(&changed).unwrap();
    let calls = loaded.take_restored_presentation();
    assert!(loaded.take_restored_presentation().is_empty());
    let assets = CommandAssets { image, board, file };
    for command in commands {
        live.live_commands.restore_queued(
            command,
            openmt2001::scheduler::ClockDomain::Total,
            tick,
            tick,
            false,
        );
    }
    let mut expected = vec![];
    let actors: Vec<_> = live
        .roster
        .manager
        .players
        .iter()
        .map(|p| p.bytes.clone())
        .collect();
    live.drain_commands(&assets, |event| {
        let call = match event {
            live_commands::Event::AccountPosted(p) if p.player == current && p.amount != 0. => {
                p.into()
            }
            live_commands::Event::EventCardTargeted(event_cards::targeted::Call::Sound {
                actor_is_current,
            }) => Presentation::TargetedSound { actor_is_current },
            live_commands::Event::EventCardTargeted(
                event_cards::targeted::Call::BuildingAppearance { building },
            ) => Presentation::BuildingAppearance { building },
            live_commands::Event::EventCardTargeted(
                event_cards::targeted::Call::RefreshInterface,
            ) => Presentation::RefreshInterface,
            live_commands::Event::EventCardNotice(notice) => {
                Presentation::EventCardNotice(Box::new(
                    openmt2001::prompt_queue::card_request(image, &actors[notice.player], notice)
                        .unwrap(),
                ))
            }
            _ => return Ok(()),
        };
        expected.push(call);
        Ok(())
    })
    .unwrap();
    assert_eq!(calls, expected);
    assert_eq!(
        loaded.world.ledgers.businesses,
        live.world.ledgers.businesses
    );
    assert_eq!(
        &loaded.world.buildings[target][..64],
        &live.world.buildings[target][..64]
    );
    // The rival's list of its own businesses is the one place the two paths
    // differ, as they do in the original. The transfer (41bdf0) changes the
    // owner and tells only the old owner (message 2e); it adds nothing to the
    // new owner's list. A load runs a due card while reading the file (4bc290,
    // 4810e0, 480af0) and rebuilds each computer player's lists from ownership
    // afterwards (4bbd20, 478ea0, 467a30). The running city was rebuilt before
    // the card ran, so its list does not have the business.
    let owned: Vec<_> = (0..live.world.ledgers.businesses.len())
        .filter(|&i| {
            let business = &live.world.ledgers.businesses[i];
            business[0x21c] != 0 && business[0xa] == rival_owner
        })
        .collect();
    assert_eq!(owned, [transferred]);
    let held = &live.roster.manager.players[1];
    let rebuilt = &loaded.roster.manager.players[1];
    let mut ownership = live.roster.ai_ownership.state(held).unwrap();
    assert!(ownership.lists[0].entries.is_empty());
    assert_eq!(ownership.lists[0].active_count, 0);
    // A new list entry (46aa40, 4708a0): in use, business, value, no link.
    let value = openmt2001::ai_ownership::live_entry_value_from_catalog(
        transferred as i32,
        &live.world.ledgers.businesses,
        &live.world.buildings,
        &live.world.categories,
        &live.world.catalog.info,
    )
    .unwrap();
    let mut entry = [0; 28];
    entry[0] = 1;
    entry[4..8].copy_from_slice(&(transferred as u32).to_le_bytes());
    entry[20..24].copy_from_slice(&value.to_le_bytes());
    entry[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    ownership.lists[0].entries.push(entry);
    ownership.lists[0].active_count = 1;
    assert_eq!(
        loaded.roster.ai_ownership.state(rebuilt).unwrap(),
        ownership
    );
    // In the record itself this is the list's address and its two counts
    // (in use, allocated). Every other byte of the rival is still compared.
    assert_eq!(word(&held.bytes, 0xb3c), 0);
    assert_ne!(word(&rebuilt.bytes, 0xb3c), 0);
    let mut rival_record = held.bytes.clone();
    rival_record[0xb3c..0xb40].copy_from_slice(&rebuilt.bytes[0xb3c..0xb40]);
    rival_record[0xb44..0xb48].copy_from_slice(&[1, 0, 1, 0]);
    for (slot, (loaded, live)) in loaded
        .roster
        .manager
        .players
        .iter()
        .zip(&live.roster.manager.players)
        .enumerate()
    {
        let expected = if slot == 1 {
            &rival_record
        } else {
            &live.bytes
        };
        assert_eq!(&loaded.bytes, expected, "player {slot}");
        assert_eq!(loaded.auxiliaries.len(), live.auxiliaries.len());
        for (loaded, live) in loaded.auxiliaries.iter().zip(&live.auxiliaries) {
            assert_eq!(loaded.bytes, live.bytes);
        }
    }
    assert_eq!(loaded.event_cards.used, live.event_cards.used);
    assert_eq!(loaded.event_cards.cards, live.event_cards.cards);
    assert_eq!(loaded.event_cards.remaining, live.event_cards.remaining);
    assert_eq!(loaded.event_cards.rng, live.event_cards.rng);
    assert_eq!(loaded.random_registry.process, live.random_registry.process);
    assert_eq!(loaded.script_random_state, live.script_random_state);
    assert_eq!(loaded.build_random_state, live.build_random_state);

    let mut host = crate::live_host::Host::new([0.; 3]);
    host.apply_restored_presentation(calls).unwrap();
    let requests = host.take_prompts(&loaded);
    assert_eq!(requests.len(), 3);
    let mut prompts = openmt2001::prompt_queue::State::default();
    for request in requests {
        assert_eq!(request.dismissal_id, 0);
        assert!(request.dialog.is_none());
        assert!(request.card.is_some());
        prompts.submit(request);
    }
    // Dismissal and timeout only remove/promote the notice; effects are already
    // complete and the ordinary player inbox remains untouched until its tick.
    assert!(prompts.begin_dismiss().is_none());
    for _ in 0..1000 {
        assert!(prompts.tick().is_none());
    }
    assert!(prompts.visible());
    assert!(prompts.tick().is_none());
    assert!(prompts.visible()); // third notice promoted
    prompts.begin_dismiss();
    assert!(!prompts.visible());
    loaded
        .drain_commands(&assets, |_| panic!("due rival card replayed"))
        .unwrap();
    assert!(loaded.live_commands.snapshot().unwrap().is_empty());
}
