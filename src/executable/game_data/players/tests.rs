use super::*;
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture(base: u32, shift: usize) -> (Vec<u8>, [Anchor; 5], [usize; 5]) {
    let mut bytes = vec![0; 0x2400];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, base);
    for (index, (rva, offset, flags)) in [(0x1000, 0x400, 0x60000000), (0x5000, 0x1400, 0xc0000000)]
        .into_iter()
        .enumerate()
    {
        let at = 0x178 + index * 40;
        for (field, value) in [
            (8, 0x1000),
            (12, rva),
            (16, 0x1000),
            (20, offset),
            (36, flags),
        ] {
            put(&mut bytes, at + field, value);
        }
    }
    let offsets = std::array::from_fn(|i| 0x1500 + i * 0x100 + shift);
    let data_address = |offset: usize| base + 0x5000 + (offset - 0x1400) as u32;
    for (i, &offset) in offsets.iter().enumerate() {
        let code = 0x500 + i * 0x100;
        // Authored INC/DEC instructions, unrelated to any supplied code.
        for (index, byte) in bytes[code..code + CONTEXT_SIZE].iter_mut().enumerate() {
            *byte = [0x40, 0x48, 0x41, 0x49, 0x42, 0x4a, 0x43, 0x4b][index % 8];
        }
        // Both the image base/data operand and a relative call operand vary.
        bytes[code + 16] = 0xe8;
        let call_end = base + 0x1100 + i as u32 * 0x100 + 21;
        let helper = base + 0x1f00 - shift as u32;
        put(&mut bytes, code + 17, helper.wrapping_sub(call_end));
        bytes[code] = 0x6a;
        bytes[code + 1] = i as u8;
        bytes[code + PREFIX - 1] = 0xb8;
        put(&mut bytes, code + PREFIX, data_address(offset));
    }
    put(&mut bytes, offsets[0], 12345.5f32.to_bits());
    bytes[offsets[1]..offsets[1] + 8].copy_from_slice(b"Example\0");
    put(&mut bytes, offsets[2], (-13.75f32).to_bits());
    for i in 0..6 {
        put(&mut bytes, offsets[3] + i * 4, 70 + i as u32);
    }
    for i in 0..10 {
        put(&mut bytes, offsets[4] + i * 4, 900 + i as u32);
    }
    let raw = RawPe::parse(&bytes).unwrap();
    let anchors = std::array::from_fn(|i| {
        let (digest, significant) = normalized(
            &raw,
            &bytes[0x500 + i * 0x100..0x500 + i * 0x100 + CONTEXT_SIZE],
            base + 0x1100 + i as u32 * 0x100,
        )
        .unwrap();
        Anchor {
            item: i,
            digest,
            significant,
        }
    });
    (bytes, anchors, offsets)
}
#[test]
fn moved_player_contexts_supply_typed_items_without_payload_signatures() {
    let (_, anchors, _) = fixture(0x700000, 0);
    for (base, shift) in [(0x700000, 0), (0x900000, 52)] {
        let (bytes, _, offsets) = fixture(base, shift);
        let raw = RawPe::parse(&bytes).unwrap();
        let spans = discover(&raw, &anchors);
        for (i, span) in spans.iter().enumerate() {
            assert_eq!(span.unwrap().offset.0, offsets[i]);
        }
        let mut builder = StoreBuilder::new(super::super::super::notice::Report::default());
        project(&raw, &mut builder, spans).unwrap();
        let data = builder.finish().unwrap();
        let image = crate::pe::PeImage::with_game_data(&bytes, &data).unwrap();
        assert_eq!(
            image.initial_player_cash().unwrap().to_bits(),
            gameplay_values::players::INITIAL_CASH.amount.to_bits()
        );
        assert_eq!(
            image.default_player_name().unwrap(),
            Some(b"Example".as_slice())
        );
        assert_eq!(
            image.player_notification_threshold().unwrap(),
            Some(gameplay_values::players::NOTIFICATION.threshold)
        );
        assert_eq!(
            image.player_appearance().unwrap(),
            Some([70, 71, 72, 73, 74, 75])
        );
        assert_eq!(
            image.session_save_compatibility().unwrap(),
            gameplay_values::players::SAVE_COMPATIBILITY.encode()
        );
    }
}
#[test]
fn duplicate_player_contexts_reject_equal_and_different_target_data() {
    let (mut bytes, anchors, offsets) = fixture(0x700000, 0);
    let context = bytes[0x500..0x500 + CONTEXT_SIZE].to_vec();
    bytes[0xc00..0xc00 + CONTEXT_SIZE].copy_from_slice(&context);
    // Retarget the authored call after moving its instruction context.
    put(&mut bytes, 0xc00 + 17, 0x701f00u32.wrapping_sub(0x701815));
    put(
        &mut bytes,
        0xc00 + PREFIX,
        0x705000 + (offsets[0] + 64 - 0x1400) as u32,
    );
    let raw = RawPe::parse(&bytes).unwrap();
    assert_eq!(discover(&raw, &anchors)[0], Err(Absence::Ambiguous));
}
#[test]
fn missing_optional_player_inputs_remain_absent_with_one_notice() {
    let (bytes, _, _) = fixture(0x700000, 0);
    let raw = RawPe::parse(&bytes).unwrap();
    let mut builder = StoreBuilder::new(super::super::super::notice::Report::default());
    project(&raw, &mut builder, [Err(Absence::Missing); 5]).unwrap();
    let data = builder.finish().unwrap();
    let image = crate::pe::PeImage::with_game_data(&bytes, &data).unwrap();
    for _ in 0..3 {
        assert_eq!(image.player_appearance().unwrap(), None);
        assert_eq!(image.default_player_name().unwrap(), None);
    }
    assert_eq!(
        image.initial_player_cash().unwrap().to_bits(),
        gameplay_values::players::INITIAL_CASH.amount.to_bits()
    );
    assert_eq!(
        image.player_notification_threshold().unwrap(),
        Some(gameplay_values::players::NOTIFICATION.threshold)
    );
    assert_eq!(
        image.session_save_compatibility().unwrap(),
        gameplay_values::players::SAVE_COMPATIBILITY.encode()
    );
    // The engine names an unnamed player itself, so only missing appearance notices.
    assert_eq!(data.capabilities().notices().len(), 1);
}
#[test]
#[ignore = "requires supplied original executable"]
fn source_player_inputs_equal_own_positions_with_forced_discovery() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let (_, offsets) = KNOWN.iter().find(|(known, _)| *known == hash).unwrap();
    let category_offset = match hash.as_str() {
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95" => 0x128548,
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d" => 0x129568,
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928" => 0x136598,
        _ => 0x1385a0,
    };
    let mut unknown = bytes.clone();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    unknown[pe + 8] ^= 0x80;
    for supplied in [&bytes, &unknown] {
        let image = crate::pe::PeImage::parse(supplied).unwrap();
        let catalogue = image
            .game_data()
            .unwrap()
            .get(crate::game_data::world::CATEGORY_CATALOG)
            .unwrap();
        for (index, row) in catalogue.rows.iter().enumerate() {
            assert_eq!(row.district, bytes[category_offset + index * 88 + 4]);
        }
        let scalar =
            |i: usize| u32::from_le_bytes(bytes[offsets[i]..offsets[i] + 4].try_into().unwrap());
        assert_eq!(image.initial_player_cash().unwrap().to_bits(), scalar(0));
        let name = &bytes[offsets[1]..offsets[1] + 32];
        let end = name.iter().position(|&b| b == 0).unwrap();
        assert_eq!(image.default_player_name().unwrap(), Some(&name[..end]));
        assert_eq!(
            image
                .player_notification_threshold()
                .unwrap()
                .unwrap()
                .to_bits(),
            scalar(2)
        );
        if offsets[3] != 0 {
            assert_eq!(
                image
                    .player_appearance()
                    .unwrap()
                    .unwrap()
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<_>>(),
                bytes[offsets[3]..offsets[3] + 24]
            );
        } else {
            assert_eq!(image.player_appearance().unwrap(), None);
        }
        assert_eq!(
            image.session_save_compatibility().unwrap(),
            bytes[offsets[4]..offsets[4] + 40]
        );
    }
}

#[test]
fn missing_notification_keeps_player_tick_and_cash_snapshot_live() {
    let (bytes, _, _) = fixture(0x700000, 0);
    let mut builder = StoreBuilder::new(crate::executable::notice::Report::default());
    add(
        &mut builder,
        NOTIFICATION,
        "Player cash notifications",
        Err(Absence::Missing),
    )
    .unwrap();
    let data = builder.finish().unwrap();
    let image = crate::pe::PeImage::with_game_data(&bytes, &data).unwrap();
    let mut manager = crate::player_manager::Manager::initialize([0; 40]);
    let mut record = vec![0; 0x224];
    record[0x10] = 1;
    put(&mut record, 0x154, 1); // Network-controlled: no local controller dispatch.
    put(&mut record, 4, (-27.5f32).to_bits());
    put(&mut record, 0x1c0, 81.25f32.to_bits());
    manager.players.push(crate::player_manager::Player {
        reference: 1,
        bytes: record,
        auxiliaries: vec![],
    });
    let mut events = 0;
    crate::player_tick::advance(
        &mut manager,
        &mut crate::player_tick::Controls {
            network_enabled: true,
            network_override: false,
            current_player: 1,
        },
        &image,
        |_, _, _| {
            events += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(events, 0);
    assert_eq!(
        crate::player_manager::word(&manager.players[0].bytes, 0x1c0),
        (-27.5f32).to_bits()
    );
}

#[test]
fn padding_and_masked_operands_cannot_satisfy_the_public_hash_limit() {
    let (bytes, _, _) = fixture(0x700000, 0);
    let raw = RawPe::parse(&bytes).unwrap();
    let mut authored = [0x90; CONTEXT_SIZE];
    authored[..63].fill(0x40);
    assert!(normalized(&raw, &authored, 0x701100).is_none());
    authored[63] = 0x40;
    assert_eq!(normalized(&raw, &authored, 0x701100).unwrap().1, 64);
    for field in authored[..128].as_chunks_mut::<4>().0 {
        *field = 0x705100u32.to_le_bytes();
    }
    assert!(normalized(&raw, &authored, 0x701100).is_none());
    // Multi-byte NOPs, self moves and self LEAs are padding too.
    for (index, byte) in authored.iter_mut().enumerate() {
        *byte = [0x8b, 0xc0, 0x8d, 0x49, 0, 0x0f, 0x1f, 0][index % 8];
    }
    assert!(normalized(&raw, &authored, 0x701100).is_none());
    assert!(
        super::super::player_anchors::ANCHORS
            .iter()
            .all(|a| a.significant >= 64)
    );
}
