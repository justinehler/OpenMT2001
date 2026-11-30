use super::*;

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn fixture(base: u32, code_at: usize, constants_at: usize) -> Vec<u8> {
    let mut b = vec![0; 0x1800];
    b[..2].copy_from_slice(b"MZ");
    put(&mut b, 60, 0x80);
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    b[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut b, 0xb4, base);
    for (i, (rva, offset, len, flags)) in [
        (0x3000, 0x200, 0x800, EXECUTE),
        (0x9000, 0xa00, 0x800, 0x40000000),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 0x178 + i * 40;
        put(&mut b, at + 8, len);
        put(&mut b, at + 12, rva);
        put(&mut b, at + 16, len);
        put(&mut b, at + 20, offset);
        put(&mut b, at + 36, flags);
    }
    let sources = [
        base + 0x9000 + constants_at as u32,
        base + 0x9000 + constants_at as u32 + 20,
        base + 0x9000 + constants_at as u32 + 12,
        base + 0x9000 + constants_at as u32 + 40,
    ];
    for (i, value) in [713.25f32, 0.123, -0.0, 17.75].into_iter().enumerate() {
        put(
            &mut b,
            0xa00 + (sources[i] - base - 0x9000) as usize,
            value.to_bits(),
        );
    }
    // Invented train-shaped arithmetic, with different operand locations and
    // register instructions/gaps between operations. No original code or data.
    let mut p = 0x200 + code_at;
    for (op, slot) in [(0x0d, 0), (0x25, 1), (0x1d, 2), (0x05, 1), (0x1d, 3)] {
        b[p] = 0xd8;
        b[p + 1] = op;
        put(&mut b, p + 2, sources[slot]);
        b[p + 6] = 0x90;
        p += 7;
    }
    b
}
#[test]
fn moved_train_operands_reach_named_store_with_exact_float_bits() {
    for (base, code, constants) in [(0x710000, 13, 84), (0x930000, 211, 180)] {
        let bytes = fixture(base, code, constants);
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let store = image.game_data().unwrap();
        let v = store.get(TRAIN_MOTION).unwrap();
        assert_eq!(
            [
                v.speed_scale.to_bits(),
                v.step.to_bits(),
                v.zero.to_bits(),
                v.max_distance.to_bits()
            ],
            [
                713.25f32.to_bits(),
                0.123f32.to_bits(),
                (-0.0f32).to_bits(),
                17.75f32.to_bits()
            ]
        );
        let consumer =
            crate::traffic::train_motion::Constants::from_original(&image, [31., 41., 59.])
                .unwrap();
        assert_eq!(consumer.origin, [31., 41., 59.]);
        assert_eq!(consumer.zero.to_bits(), (-0.0f32).to_bits());
        assert!(store.get(ROAD_CONSTRUCTION).is_err());
        assert!(store.require_city("invented city").is_ok());
    }
}
#[test]
fn absent_ambiguous_and_malformed_train_sources_never_pick_first_or_supply_defaults() {
    let mut bytes = fixture(0x710000, 0, 64);
    let duplicate = bytes[0x200..0x223].to_vec();
    bytes[0x300..0x323].copy_from_slice(&duplicate);
    for at in [0x302, 0x309, 0x310, 0x317, 0x31e] {
        let old = word(&bytes, at);
        put(&mut bytes, at, old + 128);
    }
    let raw = RawPe::parse(&bytes).unwrap();
    assert_eq!(
        Extractor::new(&raw).unwrap().train(),
        Err(Absence::Ambiguous)
    );
    bytes[0x300..0x323].fill(0);
    put(&mut bytes, 0xa40, f32::INFINITY.to_bits());
    let raw = RawPe::parse(&bytes).unwrap();
    assert_eq!(
        Extractor::new(&raw).unwrap().train(),
        Err(Absence::Malformed)
    );
    bytes[0x200..0x223].fill(0);
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let store = image.game_data().unwrap();
    assert_eq!(
        store.get(TRAIN_MOTION).unwrap_err().reason,
        Absence::Missing
    );
    for _ in 0..5 {
        assert!(crate::traffic::train_motion::Constants::from_original(&image, [0.; 3]).is_err());
    }
    assert_eq!(
        store
            .capabilities()
            .notices()
            .iter()
            .filter(|v| v.feature == "Train motion")
            .count(),
        1
    );
}

#[test]
#[ignore = "requires the player's supplied executable fixtures"]
fn original_transport_items_equal_each_builds_own_sources() {
    for (version, key) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .enumerate()
    {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let mut structural = Extractor::new(&raw).unwrap();
        structural.known = None;
        let train = structural
            .train()
            .unwrap_or_else(|e| panic!("{key} train {e:?}"));
        let projection = structural
            .projection()
            .unwrap_or_else(|e| panic!("{key} projection {e:?}"));
        let motion = structural
            .motion()
            .unwrap_or_else(|e| panic!("{key} motion {e:?}"));
        let construction = structural
            .construction()
            .unwrap_or_else(|e| panic!("{key} construction {e:?}"));
        let signals = structural
            .signals()
            .unwrap_or_else(|e| panic!("{key} signals {e:?}"));
        let geometry = structural
            .geometry()
            .unwrap_or_else(|e| panic!("{key} geometry {e:?}"));
        let ambient = super::super::model_references::ambient_defaults(&raw)
            .unwrap_or_else(|e| panic!("{key} ambient {e:?}"));
        let float = |a: u32| f32::from_bits(word(&bytes, oracle_offset(version, a)));
        for (v, a) in [
            (train.speed_scale, 0x525248),
            (train.step, 0x525b74),
            (train.zero, 0x525040),
            (train.max_distance, 0x525028),
            (projection.midpoint, 0x52502c),
            (projection.degrees, 0x525b70),
            (projection.heading_offset, 0x5251dc),
            (projection.slope_threshold, 0x52508c),
            (motion.unbounded, 0x525154),
            (motion.end_offset, 0x525b3c),
            (motion.lookahead, 0x525064),
            (motion.entry_space, 0x525b6c),
            (motion.spacing, 0x52502c),
            (motion.node_fraction, 0x525044),
            (motion.distance_scale, 0x525b68),
            (motion.maximum_speed, 0x525b64),
            (motion.response, 0x525150),
            (motion.acceleration, 0x525b60),
            (motion.minimum_speed, 0x525b5c),
            (construction.lane_offset, 0x525098),
            (construction.lane_end, 0x52516c),
            (construction.unit, 0x525034),
            (construction.node_fraction, 0x525044),
            (construction.connector_inner, 0x525b3c),
            (construction.connector_outer, 0x525958),
            (construction.ramp_end, 0x525110),
            (construction.ramp_lateral, 0x525030),
            (construction.ramp_longitudinal, 0x5250a4),
            (construction.ramp_control, 0x525094),
            (construction.ramp_drop, 0x525064),
            (construction.ramp_depth, 0x5250a0),
            (construction.gate_height, 0x525b40),
            (ambient.rope_length, 0x539d48),
        ] {
            assert!(
                v.to_bits() == float(a).to_bits(),
                "{key}: scalar source {a:#x} differs"
            );
        }
        assert!(ambient.sequence_tick == word(&bytes, oracle_offset(version, 0x539b7c)));
        for (pattern, a) in signals.patterns.iter().zip([0x539b80, 0x539ba4]) {
            let at = oracle_offset(version, a);
            assert!(
                pattern.as_slice() == &bytes[at..at + 32],
                "{key} signal source"
            );
        }
        for (table, a) in [geometry.masks, geometry.reservations]
            .iter()
            .zip([0x539bc8, 0x539c88])
        {
            let at = oracle_offset(version, a);
            assert!(
                table
                    .iter()
                    .flatten()
                    .enumerate()
                    .all(|(i, &v)| v == word(&bytes, at + i * 4)),
                "{key} geometry source"
            );
        }
        // Same-copy semantic normalization, never a native referent in dispatch.
        let registrations = super::super::model_references::select(
            &raw,
            super::super::model_references::Family::Transport,
        )
        .unwrap();
        for (i, role) in ambient.ships.iter().enumerate() {
            let slot = match role {
                ShipModel::Liner => 28,
                ShipModel::Cruise => 29,
                ShipModel::Cargo => 30,
                ShipModel::Tanker => 31,
            };
            assert!(
                word(&bytes, oracle_offset(version, 0x539d50) + i * 4)
                    == registrations[slot].handle
            );
        }
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let store = image.game_data().unwrap();
        assert!(store.get(TRAIN_MOTION).unwrap() == &train);
        assert!(store.get(ROAD_MOTION).unwrap() == &motion);
        assert!(store.get(ROAD_CONSTRUCTION).unwrap() == &construction);
        assert!(store.get(ROAD_PROJECTION).unwrap() == &projection);
        assert!(store.get(ROAD_SIGNALS).unwrap() == &signals);
        assert!(store.get(ROAD_GEOMETRY).unwrap() == &geometry);
        assert!(store.get(AMBIENT_DEFAULTS).unwrap() == &ambient);
    }
}

fn oracle_offset(version: usize, canonical: u32) -> usize {
    // Independently reviewed per-family source metadata, not a production delta.
    // Disc 1.0's lane-spacing and controller multiply operands both refer to
    // the following scalar slot. The old byte-context audit tracked the other
    // slot by equality; the decoder follows the actual semantic operands.
    if version == 0 && canonical == 0x525044 {
        return 0x11a048;
    }
    let numeric = canonical < 0x530000;
    let origin = match (version, numeric) {
        (0, true) => 0x11a000,
        (1, true) => 0x11b000,
        (2, true) => 0x123000,
        (3, true) => 0x125000,
        (0, false) => 0x129b28,
        (1, false) => 0x12ab48,
        (2, false) => 0x137b78,
        (3, false) => 0x139b80,
        _ => unreachable!(),
    };
    (origin as i64 + i64::from(canonical) - if numeric { 0x525000 } else { 0x539b80 }) as usize
}

#[test]
fn all_road_products_discover_independently_moved_sources() {
    for base in [0x710000, 0x950000] {
        let mut b = fixture(base, 0, 0x20);
        let mut pc = 0x280;
        let mut emit = |code: &[u8]| {
            b[pc..pc + code.len()].copy_from_slice(code);
            pc += code.len();
        };
        let mut groups = Vec::new();
        let motion = [
            (L, 0),
            (S, 1),
            (P, 2),
            (M, 3),
            (L, 0),
            (P, 4),
            (S, 5),
            (M, 6),
            (M, 7),
            (C, 8),
            (L, 8),
            (M, 9),
            (C, 10),
            (L, 10),
            (P, 5),
            (P, 8),
            (P, 11),
        ];
        let lanes = [
            (A, 0),
            (S, 1),
            (S, 0),
            (S, 1),
            (S, 0),
            (A, 1),
            (A, 0),
            (A, 1),
            (A, 1),
            (A, 0),
            (A, 1),
            (S, 0),
            (S, 1),
            (S, 0),
            (S, 1),
            (A, 0),
            (L, 2),
            (M, 3),
        ];
        let connectors = [
            (M, 0),
            (M, 0),
            (M, 0),
            (M, 0),
            (M, 1),
            (M, 1),
            (M, 1),
            (M, 1),
            (L, 2),
        ];
        let ramps = [
            (S, 0),
            (S, 1),
            (S, 2),
            (S, 1),
            (S, 1),
            (L, 3),
            (S, 4),
            (S, 5),
            (S, 5),
            (S, 6),
            (S, 6),
            (L, 3),
            (A, 0),
            (S, 1),
            (A, 1),
            (A, 2),
            (S, 1),
            (L, 3),
            (A, 4),
            (S, 5),
            (A, 6),
            (A, 5),
            (S, 6),
            (L, 3),
            (A, 7),
        ];
        let projection = [(M, 0), (M, 0), (M, 0), (M, 1), (A, 2), (P, 3), (M, 1)];
        for (group, grammar) in [
            &motion[..],
            &lanes[..],
            &connectors[..],
            &ramps[..],
            &projection[..],
        ]
        .into_iter()
        .enumerate()
        {
            let start = base + 0x9080 + group as u32 * 96;
            groups.push(start);
            for &(op, role) in grammar {
                let (opcode, modrm) = match op {
                    L => (0xd9, 5),
                    A => (0xd8, 5),
                    M => (0xd8, 13),
                    C => (0xd8, 21),
                    P => (0xd8, 29),
                    S => (0xd8, 37),
                };
                emit(&[opcode, modrm]);
                emit(&(start + role as u32 * 4).to_le_bytes());
                emit(&[0x90]);
            }
        }
        let signal_a = base + 0x9600;
        let signal_b = base + 0x9680;
        let register = if base == 0x710000 { 1 } else { 7 };
        emit(&[0x8a, 0x80 | (3 << 3) | register]);
        emit(&signal_a.to_le_bytes());
        for color in if base == 0x710000 {
            [0x33, 0x6b]
        } else {
            [0x19, 0x5c]
        } {
            emit(&[0x80, 0xb8 | register]);
            emit(&signal_b.to_le_bytes());
            emit(&[color]);
        }
        emit(&[0x90; 100]);
        for (address, opcode) in [(base + 0x9300, 0x23), (base + 0x9400, 0x03)] {
            for delta in [0, 4, 8, 12] {
                emit(&[0x8b, 0x90 | register]);
                emit(&(address + delta).to_le_bytes());
                emit(&[opcode, 0xd3]);
            }
            emit(&[0x90; 100]);
        }
        for (group, start) in groups.into_iter().enumerate() {
            for role in 0..12 {
                let value = if (group == 1 || group == 2) && role == 2 || group == 3 && role == 3 {
                    701.25f32
                } else {
                    800.5 + group as f32 * 20. + role as f32
                };
                put(
                    &mut b,
                    0xa00 + (start - base - 0x9000) as usize + role * 4,
                    value.to_bits(),
                );
            }
        }
        for (i, at) in [0x1000, 0x1080].into_iter().enumerate() {
            for j in 0..32 {
                b[at + j] = b'R' + ((i + j) % 7) as u8;
            }
        }
        for (i, at) in [0xd00, 0xe00].into_iter().enumerate() {
            for j in 0..48 {
                put(&mut b, at + j * 4, 900 + i as u32 * 100 + j as u32);
            }
        }
        let image = crate::pe::PeImage::parse(&b).unwrap();
        let store = image.game_data().unwrap();
        let v = store.get(ROAD_MOTION).unwrap();
        assert_eq!(v.entry_space, 803.5);
        assert_eq!(v.minimum_speed, 811.5);
        let c = store.get(ROAD_CONSTRUCTION).unwrap();
        assert_eq!(c.unit, 701.25);
        assert_eq!(c.connector_inner, 840.5);
        assert_eq!(c.gate_height, 867.5);
        let p = store.get(ROAD_PROJECTION).unwrap();
        assert_eq!(p.midpoint, 880.5);
        assert_eq!(p.slope_threshold, 883.5);
        let s = store.get(ROAD_SIGNALS).unwrap();
        assert_eq!(s.patterns[0], b[0x1000..0x1020]);
        assert_eq!(s.patterns[1], b[0x1080..0x10a0]);
        let g = store.get(ROAD_GEOMETRY).unwrap();
        assert_eq!(g.masks[11][3], 947);
        assert_eq!(g.reservations[11][3], 1047);
        assert!(crate::traffic::road::ControllerSettings::from_v14(&image).is_ok());
        assert!(crate::traffic::road::projection::ProjectionSettings::from_v14(&image).is_ok());
        assert!(crate::traffic::road::construction::ConstructionSettings::from_v14(&image).is_ok());
    }
}

#[test]
fn instruction_forms_wildcard_addresses_immediates_and_register_operands() {
    let cases: &[(&shapes::Shape, &[u8], &[u8])] = &[
        (
            &shapes::X87_ABSOLUTE,
            &[0xd8, 0x0d, 0x12, 0x63, 0xa7, 0x55],
            &[0xd9, 0x05, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::BYTE_INDEXED,
            &[0x8a, 0x89, 0x12, 0x63, 0xa7, 0x55],
            &[0x8a, 0xbf, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::BYTE_COMPARE,
            &[0x80, 0xb9, 0x12, 0x63, 0xa7, 0x55, 0x13],
            &[0x80, 0xbf, 0x31, 0x97, 0xc1, 0xab, 0x71],
        ),
        (
            &shapes::DWORD_INDEXED,
            &[0x8b, 0x99, 0x12, 0x63, 0xa7, 0x55],
            &[0x8b, 0xa7, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::DWORD_TABLE,
            &[0x8b, 0x14, 0x1d, 0x12, 0x63, 0xa7, 0x55],
            &[0x8b, 0x2c, 0xf5, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::DWORD_ABSOLUTE,
            &[0x8b, 0x1d, 0x12, 0x63, 0xa7, 0x55],
            &[0x8b, 0x35, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::ACCUMULATOR_LOAD,
            &[0xa1, 0x12, 0x63, 0xa7, 0x55],
            &[0xa1, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::FLOAT_DIVIDE,
            &[0xd8, 0x35, 0x12, 0x63, 0xa7, 0x55],
            &[0xd8, 0x35, 0x31, 0x97, 0xc1, 0xab],
        ),
        (
            &shapes::FLOAT_STORE,
            &[0xd9, 0x1d, 0x12, 0x63, 0xa7, 0x55],
            &[0xd9, 0x1d, 0x31, 0x97, 0xc1, 0xab],
        ),
    ];
    for (shape, first, second) in cases {
        assert!(shape.matches(first));
        assert!(shape.matches(second));
        assert!(!shape.matches(&first[..first.len() - 1]));
    }
    assert!(shapes::register_operation(&[0x03, 0xda], 0x03));
    assert!(shapes::register_operation(&[0x03, 0xe7], 0x03));
}
