use super::*;

/// An authored routine of the original's shape: three rows, each column in a
/// different stack array, filled by the register and immediate forms.
fn routine() -> Vec<u8> {
    let mut code = vec![0x81, 0xec, 0x00, 0x01, 0x00, 0x00];
    let mut put = |bytes: &[u8]| code.extend_from_slice(bytes);
    let immediate = |slot: u8, value: i32| {
        let mut c = vec![0xc7, 0x44, 0x24, slot];
        c.extend(value.to_le_bytes());
        c
    };
    // push ebx; xor ebx, ebx; mov edx, 9001; mov esi, 0x1000
    put(&[0x53, 0x33, 0xdb, 0xba]);
    put(&9001u32.to_le_bytes());
    put(&[0xbe, 0x00, 0x10, 0x00, 0x00]);
    for row in 0..3u8 {
        put(&immediate(0x10 + row * 4, 60 + i32::from(row))); // category
        put(&immediate(0x20 + row * 4, 11 + i32::from(row))); // block
    }
    // z offsets: zero from a register, then two immediates.
    put(&[0x89, 0x5c, 0x24, 0x30]);
    put(&immediate(0x34, -17));
    put(&immediate(0x38, 23));
    // Records of three words: the first word of each is the variation.
    put(&[0x89, 0x54, 0x24, 0x40]);
    put(&immediate(0x4c, 9002));
    put(&immediate(0x58, 9003));
    // lea eax, [esp+0x40]; mov [esp+4], eax; xor edi, edi
    put(&[0x8d, 0x44, 0x24, 0x40, 0x89, 0x44, 0x24, 0x04, 0x33, 0xff]);
    // The loop: mov ebp, [esp+edi+0x10], then its tail.
    put(&[0x8b, 0x6c, 0x3c, 0x10, 0x90, 0x90]);
    // mov ecx, [esp+edi+0x28] with 8 argument bytes pushed
    put(&[0x8b, 0x4c, 0x3c, 0x28]);
    put(&[0x81, 0xc6, 0x40, 0x00, 0x00, 0x00]); // add esi, 0x40
    put(&[0x83, 0xc4, 0x08, 0x83, 0xc5, 0x0c]); // add esp, 8; add ebp, 12
    put(&[0x83, 0xc7, 0x04]); // add edi, 4
    put(&[0xdb, 0x44, 0x3c, 0x2c]); // fild [esp+edi+0x2c]
    put(&[0x81, 0xfe, 0xc0, 0x10, 0x00, 0x00]); // cmp esi, 0x10c0
    code
}

fn read(code: &[u8]) -> Option<Vec<FixedStructure>> {
    let at = code
        .windows(4)
        .position(|w| w == [0x8b, 0x6c, 0x3c, 0x10])?;
    let columns = placement_loop(&code[at..])?;
    table(&evaluate(&code[..at])?, &columns)
}

#[test]
fn authored_placement_routine_supplies_the_table() {
    let row = |block, category, z_offset, variation| FixedStructure {
        block,
        category,
        z_offset,
        variation,
    };
    assert_eq!(
        read(&routine()).unwrap(),
        [
            row(11, 60, 0, 9001),
            row(12, 61, -17, 9002),
            row(13, 62, 23, 9003),
        ]
    );
}

#[test]
fn a_setup_that_leaves_a_column_unwritten_is_rejected() {
    let mut code = routine();
    // Move the second row's block id away from its array.
    let at = code
        .windows(5)
        .position(|w| w == [0xc7, 0x44, 0x24, 0x24, 12])
        .unwrap();
    code[at + 3] = 0x70;
    assert_eq!(read(&code), None);
}

#[test]
#[ignore = "requires original executables 1.0, 1.2, 1.3 and 1.4"]
fn every_supported_executable_supplies_the_placement_table() {
    let mut tables = Vec::new();
    for name in ["EXE_10", "EXE_12", "EXE_13", "EXE"] {
        let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let Ok(found) = locate(&raw) else {
            panic!("{name}: no placement table");
        };
        tables.push(found);
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let item = image
            .game_data()
            .unwrap()
            .get(crate::game_data::presentation::FIXED_STRUCTURES)
            .unwrap();
        assert!(tables.last() == Some(item), "{name}");
    }
    // Check the columns against the 1.4 file's own words, independently of the
    // stack evaluation: each row's block id and category are immediates of the
    // routine at 004891f0.
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let code = raw.at(UserVa(0x4891f0), 0x122).unwrap();
    let immediates: Vec<u32> = code
        .windows(8)
        .filter(|w| w[..3] == [0xc7, 0x44, 0x24])
        .map(|w| word(w, 4).unwrap())
        .collect();
    let rows = &tables[3].rows;
    let (categories, rest) = immediates.split_at(rows.len());
    for (row, category) in rows.iter().zip(categories) {
        assert!(u32::from(row.category) == *category);
    }
    for (row, block) in rows.iter().zip(rest) {
        assert!(u32::from(row.block) == *block);
    }
    // A non-zero offset is stored as an immediate; every variation is loaded
    // into a register first.
    assert!(
        rows.iter()
            .all(|row| row.z_offset == 0 || rest.contains(&(row.z_offset as u32)))
    );
    for row in rows {
        let value = row.variation.to_le_bytes();
        assert!(
            code.windows(5)
                .any(|w| w[0] & 0xf8 == 0xb8 && w[1..] == value)
        );
    }
    assert!(tables.iter().all(|table| *table == tables[3]));
}
