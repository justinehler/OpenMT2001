use super::*;
fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
pub(crate) fn fixture() -> Vec<u8> {
    let mut b = super::super::tests::fixture();
    b.resize(0x12000, 0);
    put(&mut b, 0x180, 0x11e00);
    put(&mut b, 0x188, 0x11e00);
    put(&mut b, 0x19c, 0x20000000);
    let cells = &mut b[0x6003..0x6003 + 7910];
    for row in cells.as_chunks_mut::<113>().0 {
        row[..109].fill(b' ');
    }
    cells[114..117].copy_from_slice(b".+*");
    for (i, f) in [17f32, -29., 83., -101.].into_iter().enumerate() {
        put(&mut b, 0x8501 + i * 4, f.to_bits());
    }
    let va = |file: u32| 0x709000 + file - 0x200;
    let c = &mut b[0x3001..0x4001];
    c[0] = 0xbb;
    c[5] = 0xbf;
    put(c, 6, 0x1731a52b);
    c[10..12].copy_from_slice(&[0x33, 0xd2]);
    c[12..14].copy_from_slice(&[0x2b, 0xfb]);
    put(c, 1, va(0x6003));
    let c = &mut c[0x100..];
    for (at, op) in [
        (0, [0xd9, 5]),
        (6, [0xd8, 0xd]),
        (14, [0xd8, 0x25]),
        (20, [0xd9, 0x1d]),
        (26, [0xd9, 5]),
        (32, [0xd8, 0xd]),
        (38, [0xd8, 0x2d]),
        (44, [0xd9, 0x1d]),
    ] {
        c[at..at + 2].copy_from_slice(&op);
    }
    c[12..14].copy_from_slice(&[0x6a, 37]);
    for (at, v) in [
        (2, 0x900001),
        (28, 0x900005),
        (8, 0x900011),
        (34, 0x900011),
        (16, va(0x850d)),
        (40, va(0x8509)),
    ] {
        put(c, at, v);
    }
    let c = &mut c[0x100..];
    for (at, instruction) in [
        (0, &[0xd9, 0x47, 0xf1][..]),
        (3, &[0xd8, 0x25][..]),
        (9, &[0x83, 0xc7, 61][..]),
        (12, &[0x4a][..]),
        (13, &[0xd9, 0x5f, 0xe1][..]),
        (16, &[0xd9, 0x47, 0xe5][..]),
        (19, &[0xd8, 0x25][..]),
        (25, &[0xd9, 0x5f, 0xe5][..]),
        (28, &[0x75, (-27i8) as u8][..]),
    ] {
        c[at..at + instruction.len()].copy_from_slice(instruction);
    }
    put(c, 5, va(0x8505));
    put(c, 21, va(0x8501));
    b
}
#[test]
fn moved_topology_follows_code_references_and_preserves_coordinates() {
    let b = fixture();
    let raw = RawPe::parse(&b).unwrap();
    let t = extract(&raw).unwrap();
    assert_eq!(t.cells, b[0x6003..0x6003 + 7910]);
    assert_eq!(t.origin, [-101., 83.]);
    assert_eq!(t.shift, [-29., 17.]);
    // Change register operands, a MOV immediate, a PUSH argument and loop
    // displacements. These authored operands must never become signatures.
    let mut changed = b.clone();
    changed[0x3001] = 0xba;
    changed[0x3001 + 5] = 0xbe;
    changed[0x3001 + 11] = 0xc0;
    changed[0x3001 + 13] = 0xf2;
    put(&mut changed, 0x3001 + 6, 0x25394761);
    changed[0x3101 + 13] = 53;
    for (offset, value) in [
        (1, 0x42),
        (2, 0xf3),
        (10, 0xc2),
        (11, 59),
        (12, 0x49),
        (14, 0x5a),
        (15, 0xe3),
        (17, 0x42),
        (18, 0xe7),
        (26, 0x5a),
        (27, 0xe7),
        (29, 7),
    ] {
        changed[0x3201 + offset] = value;
    }
    assert_eq!(extract(&RawPe::parse(&changed).unwrap()).unwrap(), t);
}
#[test]
fn duplicate_or_malformed_topology_is_a_named_dependency_error() {
    let mut b = fixture();
    b.copy_within(0x3001..0x4001, 0x9501);
    assert!(
        extract(&RawPe::parse(&b).unwrap())
            .unwrap_err()
            .contains("ambiguous")
    );
    b[0x9501] = 0;
    b[0x6003 + 112] = b'X';
    assert!(
        extract(&RawPe::parse(&b).unwrap())
            .unwrap_err()
            .contains(TOPOLOGY)
    );
}
#[test]
#[ignore = "requires supplied executable; compares structural topology with source oracle"]
fn original_topology_matches_own_offset_oracle() {
    let b = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&b).unwrap();
    let hash = format!("{:x}", Sha256::digest(&b));
    let i = KNOWN.iter().position(|(known, _)| *known == hash).unwrap();
    let t = extract(&raw).unwrap();
    assert_eq!(t, discover(&raw).unwrap());
    assert_eq!(t.cells, b[OFFSETS[i][0]..OFFSETS[i][0] + 7910]);
    let (origin, shift) = frame(&b[OFFSETS[i][1]..OFFSETS[i][1] + 16]).unwrap();
    assert_eq!(t.origin.map(f32::to_bits), origin.map(f32::to_bits));
    assert_eq!(t.shift.map(f32::to_bits), shift.map(f32::to_bits));
}
