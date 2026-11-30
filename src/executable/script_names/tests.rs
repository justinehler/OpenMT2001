use super::*;
use crate::{
    executable::{
        ExecutableData,
        resolver::{Binding, BindingSource, Resolution},
        schema::*,
    },
    pe::PeImage,
    resident::MovementSettings,
};

const BASE: u32 = 0x700000;
const CODE: u32 = BASE + 0x1000;
const DATA: u32 = BASE + 0x5000;
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture() -> Vec<u8> {
    let mut bytes = vec![0; 0xb00];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, BASE);
    for (i, (rva, offset, flags)) in [(0x1000, 0x300, EXECUTE), (0x5000, 0x700, 0x8000_0000)]
        .into_iter()
        .enumerate()
    {
        let at = 0x178 + i * 40;
        for (n, value) in [
            (8, 0x400),
            (12, rva),
            (16, 0x400),
            (20, offset),
            (36, flags),
        ] {
            put(&mut bytes, at + n, value);
        }
    }
    // Invented switch/table/case positions and identifiers, deliberately
    // unrelated to the canonical keys and original physical ordering.
    bytes[0x310..0x313].copy_from_slice(&[0xff, 0x24, 0x85]);
    put(&mut bytes, 0x313, DATA);
    for (i, target) in [
        CODE + 0x200,
        CODE + 0x200,
        CODE + 0x210,
        CODE + 0x80,
        CODE + 0x40,
        CODE + 0xc0,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, 0x700 + i * 4, target);
    }
    for (role, start) in [0x340, 0x380, 0x3c0].into_iter().enumerate() {
        let name = format!("invented_callback_{role}");
        let name_offset = 0x760 + role * 0x40;
        bytes[name_offset..name_offset + name.len()].copy_from_slice(name.as_bytes());
        // Load a register from the character field, push it, push an authored
        // delay and then the symbol. Register and delay vary per role.
        let (register, delay) = [(2u8, 5u8), (1, 17), (0, 99)][role];
        bytes[start] = 0x8b;
        bytes[start + 1] = 0x86 | (register << 3);
        put(&mut bytes, start + 2, 0x150);
        bytes[start + 6] = 0x50 | register;
        bytes[start + 7] = 0x6a;
        bytes[start + 8] = delay;
        bytes[start + 9] = 0x68;
        put(&mut bytes, start + 10, DATA + (name_offset - 0x700) as u32);
        bytes[start + 14] = 0xe9;
        put(
            &mut bytes,
            start + 15,
            (0x460u32).wrapping_sub((start + 19) as u32),
        );
    }
    bytes[0x460] = 0xb9;
    put(&mut bytes, 0x461, DATA + 0x300);
    bytes[0x465] = 0xe8;
    put(&mut bytes, 0x466, (CODE + 0x250).wrapping_sub(CODE + 0x16a));
    bytes
}
fn owner(bytes: Vec<u8>, bindings: Vec<Binding>) -> ExecutableData {
    ExecutableData::resolve(bytes, Resolution::new(bindings, vec![]).unwrap()).unwrap()
}

#[test]
fn relocated_callback_roles_bind_without_canonical_text_or_hashes() {
    let bytes = fixture();
    let resolved = owner(bytes.clone(), vec![]);
    let direct = PeImage::parse(&bytes).unwrap();
    for image in [&direct, &resolved.view()] {
        for (role, key) in KEYS.into_iter().enumerate() {
            assert_eq!(
                image.script_callback_name(key).unwrap(),
                format!("invented_callback_{role}")
            );
        }
        assert!(image.script_callback_name(0x1234).is_err());
        assert!(image.at(KEYS[0], 128).is_err());
    }
}

#[test]
fn malformed_ambiguous_and_conflicting_callback_graphs_are_unavailable() {
    for mutation in 0..7 {
        let mut bytes = fixture();
        match mutation {
            0 => put(&mut bytes, 0x348, 0xffffffff), // malformed push/operand
            1 => put(&mut bytes, 0x343, 0x900),      // wrong field relationship
            2 => put(&mut bytes, 0x461, 0xfffffff0), // missing receiver
            3 => bytes[0x760..0x7e0].fill(b'x'),     // unbounded identifier
            4 => {
                // second switch referencing the same graph is ambiguous
                let switch = bytes[0x310..0x317].to_vec();
                bytes[0x320..0x327].copy_from_slice(&switch);
            }
            5 => put(&mut bytes, 0x3ce, 0x1000), // lost common scheduler
            6 => put(&mut bytes, 0x384 + 6, DATA + 0x60), // duplicate symbols
            _ => unreachable!(),
        }
        assert!(
            owner(bytes, vec![])
                .view()
                .script_callback_name(KEYS[0])
                .is_err(),
            "mutation {mutation}"
        );
    }
}

fn parameters(omitted: Option<usize>) -> String {
    [
        "child",
        "teenager",
        "adult",
        "oap",
        "tourist",
        "displacement",
    ]
    .into_iter()
    .enumerate()
    .filter(|(i, _)| Some(*i) != omitted)
    .map(|(i, name)| format!("PeopleSpeed {name} {}\n", 11 + i))
    .collect()
}
fn default_binding(index: usize) -> Binding {
    Binding {
        schema: Schema {
            id: SchemaId(1),
            span: CanonicalSpan {
                start: CanonicalVa(0x53a5c0 + index as u32 * 4),
                len: 4,
            },
            kind: SchemaKind::Scalar(ScalarEncoding::F32),
        },
        source: BindingSource::Raw(SourceSpan {
            offset: FileOffset(0x900),
            len: 4,
        }),
    }
}
#[test]
fn complete_parameters_need_no_executable_defaults_and_keep_last_override() {
    let data = owner(fixture(), vec![]);
    let movement = MovementSettings::from_parameters(
        &(parameters(None) + "peoplespeed ADULT 27 // override\n"),
        &data.view(),
    )
    .unwrap();
    assert_eq!(movement.speed_by_age, [11., 12., 27., 14., 15.]);
    assert_eq!(movement.variation, 16.);
    for value in ["invalid", "NaN", "1e400"] {
        assert!(
            MovementSettings::from_parameters(
                &(parameters(None) + &format!("PeopleSpeed adult {value}\n")),
                &data.view()
            )
            .is_err()
        );
    }
}
#[test]
fn each_missing_parameter_reads_only_its_own_default_or_names_dependency() {
    for index in 0..6 {
        let mut bytes = fixture();
        put(&mut bytes, 0x900, 37.5f32.to_bits());
        let data = owner(bytes.clone(), vec![default_binding(index)]);
        let movement =
            MovementSettings::from_parameters(&parameters(Some(index)), &data.view()).unwrap();
        let mut actual = movement.speed_by_age.to_vec();
        actual.push(movement.variation);
        assert_eq!(actual[index], 37.5);
        let missing = owner(bytes, vec![]);
        let error = MovementSettings::from_parameters(&parameters(Some(index)), &missing.view())
            .err()
            .unwrap();
        assert!(error.contains(&format!("slot {index}")));
        assert!(error.contains(&format!("{:08x}", 0x53a5c0 + index as u32 * 4)));
    }
}

#[test]
#[ignore = "requires supplied disc/1.4 executables and parameters"]
fn original_disc_and_v14_parameters_and_callback_roles() {
    let reference = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let legacy = PeImage::parse(&reference).unwrap();
    let parameters = std::fs::read_to_string(crate::fixtures::path("PARAMETERS")).unwrap();
    let expected = MovementSettings::from_parameters(&parameters, &legacy).unwrap();
    for fixture in ["EXE_10", "EXE"] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let data = owner(bytes, vec![]);
        let image = data.view();
        let movement = MovementSettings::from_parameters(&parameters, &image).unwrap();
        assert!(movement.speed_by_age == expected.speed_by_age);
        assert!(movement.variation == expected.variation);
        for key in KEYS {
            // The independent 1.4 oracle uses the existing canonical symbol
            // addresses; no original symbol contents are published or printed.
            let name = symbol(legacy.raw(), UserVa(key)).unwrap();
            assert!(image.script_callback_name(key).unwrap() == name);
        }
    }
}
