use super::*;
use openmt2001::{event_cards, live_commands, session::restore::Presentation};

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub(super) fn targeted_native_load<'data>(
    saved: &[u8],
    image: &openmt2001::pe::PeImage<'data>,
    board: &openmt2001::board::Board,
    file: &openmt2001::build_file::BuildFile<'data>,
    load: impl Fn(&[u8]) -> Result<Session<'data>, String>,
) {
    let parsed = SaveFile::parse(saved).unwrap();
    let mut native = saved[..parsed.sections[0].offset].to_vec();
    for section in &parsed.sections {
        if section.tag != 0x4000 {
            native.extend_from_slice(
                &saved[section.offset..section.offset + 8 + section.payload.len()],
            );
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
    let target = live
        .world
        .buildings
        .iter()
        .position(|building| building[0x3f] != 0 && word(building, 0x1c) != u32::MAX)
        .unwrap();
    let commands: Vec<_> = [2, 4, 8]
        .into_iter()
        .map(|subtype| {
            let card = (0..83)
                .find(|&card| {
                    let row = event_cards::lifecycle::card_row(image, card).unwrap();
                    word(row, 12) == 6 && word(row, 8) == subtype
                })
                .unwrap();
            live_commands::Command::EventCard(event_cards::lifecycle::Command {
                card,
                player: current as u32,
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
    assert!(
        loaded.take_restored_presentation().is_empty(),
        "one-shot handoff"
    );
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
    live.drain_commands(&assets, |event| {
        let presentation = match event {
            live_commands::Event::AccountPosted(p) if p.player == current && p.amount != 0. => {
                Some(p.into())
            }
            live_commands::Event::EventCardTargeted(event_cards::targeted::Call::Sound {
                actor_is_current,
            }) => Some(Presentation::TargetedSound { actor_is_current }),
            live_commands::Event::EventCardTargeted(
                event_cards::targeted::Call::BuildingAppearance { building },
            ) => Some(Presentation::BuildingAppearance { building }),
            live_commands::Event::EventCardTargeted(
                event_cards::targeted::Call::RefreshInterface,
            ) => Some(Presentation::RefreshInterface),
            _ => None,
        };
        if let Some(call) = presentation {
            expected.push(call);
        }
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
    assert_eq!(loaded.event_cards.used, live.event_cards.used);
    for (loaded, live) in loaded
        .world
        .ledgers
        .players
        .iter()
        .zip(&live.world.ledgers.players)
    {
        let mut left = [0; 0x1b8];
        let mut right = [0; 0x1b8];
        loaded.write_runtime(&mut left).unwrap();
        live.write_runtime(&mut right).unwrap();
        assert_eq!(left, right);
    }
    for (loaded, live) in loaded
        .roster
        .manager
        .players
        .iter()
        .zip(&live.roster.manager.players)
    {
        assert_eq!(&loaded.bytes[0x214..0x218], &live.bytes[0x214..0x218]);
    }
    let mut host = crate::live_host::Host::new([0.; 3]);
    let (sound, requests) = std::sync::mpsc::channel();
    host.gameplay_sound = Some(sound);
    host.apply_restored_presentation(calls).unwrap();
    let sounds: Vec<_> = requests.try_iter().map(|r| r.operation).collect();
    assert_eq!(
        sounds
            .iter()
            .filter(|operation| matches!(
                operation,
                crate::gameplay_sound::Operation::Targeted {
                    actor_is_current: true
                }
            ))
            .count(),
        3
    );
    loaded
        .drain_commands(&assets, |_| panic!("due card replayed after loading"))
        .unwrap();
}
