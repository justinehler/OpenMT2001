use super::*;
use crate::pe::PeImage;

mod names;

const BASE: u32 = 0x700000;
const CODE: u32 = BASE + 0x1000;
const DATA: u32 = BASE + 0x5000;
const RECEIVER: u32 = BASE + 0x9000;
const BINDER: u32 = CODE + 0x3f00;

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Invented instruction operands, section layouts and names. No game bytes.
struct Fixture {
    bytes: Vec<u8>,
    code: usize,
    name: usize,
}
impl Fixture {
    fn new() -> Self {
        let mut bytes = vec![0; 0x5300];
        bytes[..2].copy_from_slice(b"MZ");
        put32(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut bytes, 0x84, 0x14c);
        put16(&mut bytes, 0x86, 2);
        put16(&mut bytes, 0x94, 224);
        put16(&mut bytes, 0x98, 0x10b);
        put32(&mut bytes, 0xb4, BASE);
        for (i, (rva, virtual_size, size, offset, flags)) in [
            (0x1000, 0x4000, 0x4000, 0x300, EXECUTE | 0x4000_0000),
            (0x5000, 0x5000, 0x1000, 0x4300, WRITE | 0x4000_0000),
        ]
        .into_iter()
        .enumerate()
        {
            let at = 0x178 + i * 40;
            put32(&mut bytes, at + 8, virtual_size);
            put32(&mut bytes, at + 12, rva);
            put32(&mut bytes, at + 16, size);
            put32(&mut bytes, at + 20, offset);
            put32(&mut bytes, at + 36, flags);
        }
        let mut fixture = Self {
            bytes,
            code: 0x4200,
            name: 0x4300,
        };
        // Invented equivalent numeric bridge using EDI, with different
        // ordering and helper locations from the supplied executables.
        fixture.byte(0x57); // save EDI
        fixture.byte(0x8b);
        fixture.byte(0xf9); // EDI <- ECX
        fixture.byte(0xd9);
        fixture.byte(0x44);
        fixture.byte(0x24);
        fixture.byte(8);
        fixture.byte(0x83);
        fixture.byte(0xec);
        fixture.byte(8);
        fixture.byte(0xdd);
        fixture.byte(0x1c);
        fixture.byte(0x24);
        fixture.byte(0x8b);
        fixture.byte(0x07); // load VM through receiver
        fixture.byte(0x50);
        fixture.helper(CODE + 0x3ff0);
        fixture.byte(0x8b);
        fixture.byte(0x07);
        fixture.byte(0x52);
        fixture.byte(0x50);
        fixture.helper(CODE + 0x3ff8);
        fixture.byte(0x83);
        fixture.byte(0xc4);
        fixture.byte(20);
        fixture.byte(0x5f);
        fixture.byte(0xc2);
        fixture.byte(8);
        fixture.byte(0);
        fixture.code = 0x300;
        fixture
    }
    fn byte(&mut self, value: u8) {
        self.bytes[self.code] = value;
        self.code += 1;
    }
    fn word(&mut self, value: u32) {
        put32(&mut self.bytes, self.code, value);
        self.code += 4;
    }
    fn helper(&mut self, target: u32) {
        self.byte(0xe8);
        let end = CODE + (self.code - 0x300 + 4) as u32;
        self.word(target.wrapping_sub(end));
    }
    fn call(&mut self, name: &str, ordinal: u32, receiver: u32, binder: u32) -> usize {
        let start = self.code;
        let address = DATA + (self.name - 0x4300) as u32;
        self.bytes[self.name..self.name + name.len()].copy_from_slice(name.as_bytes());
        self.name += name.len() + 1;
        self.byte(0x68);
        self.word(address);
        let bits = (ordinal as f32).to_bits();
        if ordinal == 0 {
            self.byte(0x6a);
            self.byte(0);
        } else {
            self.byte(0x68);
            self.word(bits);
        }
        self.byte(0xb9);
        self.word(receiver);
        self.byte(0xe8);
        let end = CODE + (self.code - 0x300 + 4) as u32;
        self.word(binder.wrapping_sub(end));
        start
    }
    fn family(&mut self, prefix: &str, count: u32, reversed: bool) -> Vec<usize> {
        let mut ordinals: Vec<_> = (0..count).collect();
        if reversed {
            ordinals.reverse();
        }
        let rows = ordinals
            .into_iter()
            .map(|id| self.call(&format!("{prefix}{id}"), id, RECEIVER, BINDER))
            .collect();
        self.byte(0xc3);
        rows
    }
    fn pair(&mut self, reversed: bool) -> (Vec<usize>, Vec<usize>) {
        let blocks = self.family("slot_", 52, reversed);
        let businesses = self.family("shop_", 45, reversed);
        (blocks, businesses)
    }
}

#[test]
fn moved_roles_shuffled_families_and_distractors() {
    for reverse in [false, true] {
        let mut f = Fixture::new();
        if reverse {
            f.family("noise_", 7, false);
        }
        // Include adjacent prefix/suffix constants as in the real call sites.
        for id in 0..5 {
            f.call(&format!("prefix_{id}"), id, RECEIVER, BINDER);
        }
        for id in 0..52 {
            f.call(&format!("slot_{id}"), id, RECEIVER, BINDER);
        }
        f.byte(0xc3);
        f.family("shop_", 45, reverse);
        if !reverse {
            f.family("noise_", 7, true);
        }
        let raw = RawPe::parse(&f.bytes).unwrap();
        let products = Registrations::discover(&raw).unwrap();
        assert_eq!(
            products.graph,
            BindingGraph {
                receiver: UserVa(RECEIVER),
                binder: UserVa(BINDER)
            }
        );
        assert_eq!(products.blocks.len(), 52);
        assert_eq!(products.businesses.len(), 45);
        assert_eq!(products.blocks[17].name, b"slot_17");
        assert_eq!(products.businesses[22].name, b"shop_22");
        assert_eq!(products.businesses[22].binder.role, PointerRole::Binder);
        // Verify the actual consumers and canonical owner take the typed path.
        let image = PeImage::parse(&f.bytes).unwrap();
        assert_eq!(
            crate::shopping::business_names(&image).unwrap()["shop_22"],
            22
        );
        let owner = super::super::ExecutableData::resolve(
            f.bytes.clone(),
            super::super::resolver::Resolution::new(vec![], vec![]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            owner
                .view()
                .registrations(RegistrationFamily::Blocks)
                .unwrap()[17]
                .name,
            b"slot_17"
        );
        #[cfg(feature = "lua4")]
        {
            let mut runtime = crate::lua4::Runtime::new().unwrap();
            crate::initial_conditions::Bindings::register_block_constants(&mut runtime, &image)
                .unwrap();
            assert_eq!(runtime.number("slot_17").unwrap(), Some(17.));
        }
    }
}

#[test]
fn shuffled_ordinals_remain_typed_and_ordered() {
    let mut f = Fixture::new();
    f.pair(true);
    let raw = RawPe::parse(&f.bytes).unwrap();
    let products = Registrations::discover(&raw).unwrap();
    assert_eq!(products.blocks[51].name, b"slot_51");
}

#[test]
fn adjacent_unrelated_values_do_not_hide_a_complete_family() {
    let mut f = Fixture::new();
    f.family("slot_", 52, true);
    f.call("unrelated_before", 700, RECEIVER, BINDER);
    for id in (0..45).rev() {
        f.call(&format!("shop_{id}"), id, RECEIVER, BINDER);
    }
    f.call("unrelated_after", 900, RECEIVER, BINDER);
    let raw = RawPe::parse(&f.bytes).unwrap();
    let products = Registrations::discover(&raw).unwrap();
    assert_eq!(products.businesses[44].name, b"shop_44");
}

#[test]
fn trailing_constant_families_do_not_rotate_business_bindings() {
    let mut f = Fixture::new();
    f.family("slot_", 52, false);
    for id in 0..45 {
        f.call(&format!("shop_{id}"), id, RECEIVER, BINDER);
    }
    for id in 0..3 {
        f.call(&format!("class_{id}"), id, RECEIVER, BINDER);
    }
    let raw = RawPe::parse(&f.bytes).unwrap();
    let products = Registrations::discover(&raw).unwrap();
    assert_eq!(products.businesses.len(), 45);
    for (id, entry) in products.businesses.iter().enumerate() {
        assert_eq!(entry.name, format!("shop_{id}").as_bytes());
        assert_eq!(entry.ordinal, id as u32);
    }
}

#[test]
fn general_ordinal_decoder_retains_arbitrary_ordering() {
    let mut f = Fixture::new();
    for id in [4, 0, 7, 2, 6, 1, 5, 3] {
        f.call(&format!("entry_{id}"), id, RECEIVER, BINDER);
    }
    let raw = RawPe::parse(&f.bytes).unwrap();
    let spec = NumericSpec {
        count: 8,
        values: NumericValues::Ordinals,
    };
    let products = discover_numeric(&raw, spec).unwrap();
    assert_eq!(
        products
            .entries
            .iter()
            .map(|entry| entry.value)
            .collect::<Vec<_>>(),
        vec![4, 0, 7, 2, 6, 1, 5, 3]
    );
    assert!(
        discover_numeric(
            &raw,
            NumericSpec {
                values: NumericValues::ConsecutiveOrdinals,
                ..spec
            }
        )
        .is_err()
    );
}

#[test]
fn rejects_duplicate_incorrect_ordinals_names_and_targets() {
    for mutation in 0..10 {
        let mut f = Fixture::new();
        let (blocks, businesses) = f.pair(false);
        let row = blocks[13];
        match mutation {
            0 => put32(&mut f.bytes, row + 6, 12f32.to_bits()),
            1 => put32(&mut f.bytes, row + 6, 80f32.to_bits()),
            2 => {
                let name =
                    u32::from_le_bytes(f.bytes[blocks[12] + 1..blocks[12] + 5].try_into().unwrap());
                put32(&mut f.bytes, row + 1, name);
            }
            3 => put32(&mut f.bytes, row + 11, RECEIVER + 4),
            4 => put32(&mut f.bytes, row + 16, 0),
            5 => {
                for row in businesses {
                    let shift = if f.bytes[row + 5] == 0x6a { 3 } else { 0 };
                    put32(&mut f.bytes, row + 16 - shift, 0);
                }
            }
            6 => put32(&mut f.bytes, row + 11, CODE),
            7 => put32(&mut f.bytes, row + 6, f32::NAN.to_bits()),
            8 => {
                f.bytes[0x4200] = 0xc3;
            }
            9 => {
                f.bytes[0x4200 + 4] = 0x90;
            }
            _ => unreachable!(),
        }
        assert!(
            Registrations::discover(&RawPe::parse(&f.bytes).unwrap()).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn rejects_ambiguous_families() {
    let mut f = Fixture::new();
    f.pair(false);
    f.family("other_", 52, true);
    assert!(Registrations::discover(&RawPe::parse(&f.bytes).unwrap()).is_err());
}

#[test]
fn bounded_instruction_decoder_and_name_clients() {
    assert_eq!(
        decode_instruction(&[0x6a, 0xff], UserVa(0)),
        Some((Instruction::Push(u32::MAX), 2))
    );
    assert!(decode_instruction(&[0x68, 1, 2], UserVa(0)).is_none());
    let mut f = Fixture::new();
    for id in 0..3 {
        f.call(&format!("label_{id}"), 700 + id, RECEIVER, BINDER);
    }
    f.byte(0xc3);
    let raw = RawPe::parse(&f.bytes).unwrap();
    let numeric = discover_numeric(
        &raw,
        NumericSpec {
            count: 3,
            values: NumericValues::Integers,
        },
    )
    .unwrap();
    assert_eq!(numeric.entries[1].value, 701);
    assert!(
        discover_numeric(
            &raw,
            NumericSpec {
                count: MAX_RECORDS + 1,
                values: NumericValues::Integers
            }
        )
        .is_err()
    );
    let stub = CODE + (f.code - 0x300) as u32;
    f.byte(0xb8);
    f.word(DATA);
    f.byte(0xc3);
    put32(&mut f.bytes, 0x52fc, stub);
    let raw = RawPe::parse(&f.bytes).unwrap();
    assert_eq!(
        name_table(&raw, UserVa(DATA + 0xffc), 1).unwrap(),
        vec![b"label_0".as_slice()]
    );
    f.bytes[f.code - 1] = 0x90;
    assert!(name_table(&RawPe::parse(&f.bytes).unwrap(), UserVa(DATA + 0xffc), 1).is_err());
}

#[test]
fn located_integer_families_reuse_decoder_and_reject_conflicting_names() {
    let spec = NumericSpec {
        count: 3,
        values: NumericValues::Integers,
    };
    let mut f = Fixture::new();
    let first = f.call("label_a", 700, RECEIVER, BINDER);
    let second = f.call("label_b", 900, RECEIVER, BINDER);
    f.call("label_c", 600, RECEIVER, BINDER);
    f.call("unrelated_label", 800, RECEIVER, BINDER);
    let raw = RawPe::parse(&f.bytes).unwrap();
    assert!(discover_numeric(&raw, spec).is_err()); // no arbitrary first match
    let located = numeric_at(&raw, UserVa(CODE), spec).unwrap();
    assert_eq!(
        located
            .entries
            .iter()
            .map(|entry| entry.value)
            .collect::<Vec<_>>(),
        vec![700, 900, 600]
    );
    let pointer = u32::from_le_bytes(f.bytes[first + 1..first + 5].try_into().unwrap());
    put32(&mut f.bytes, second + 1, pointer);
    assert!(numeric_at(&RawPe::parse(&f.bytes).unwrap(), UserVa(CODE), spec).is_err());
}

#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_registrations_match_legacy_v14_and_genuine_v13() {
    let v14 = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let v13 = std::fs::read(crate::fixtures::path("EXE_13")).unwrap();
    let legacy = legacy_v14(&v14);
    for bytes in [&v14, &v13] {
        let raw = RawPe::parse(bytes).unwrap();
        let products = Registrations::discover(&raw).unwrap();
        assert_eq!(products.blocks.len(), 52);
        assert_eq!(products.businesses.len(), 45);
        assert_eq!(products.blocks, legacy.0);
        assert_eq!(products.businesses, legacy.1);
        let image = PeImage::parse(bytes).unwrap();
        assert_eq!(crate::shopping::business_names(&image).unwrap().len(), 45);
        #[cfg(feature = "lua4")]
        {
            let mut runtime = crate::lua4::Runtime::new().unwrap();
            crate::initial_conditions::Bindings::register_block_constants(&mut runtime, &image)
                .unwrap();
            // Compare every supplied symbol/ordinal through the VM, without
            // embedding or printing any original name in the public test.
            for entry in &legacy.0 {
                assert_eq!(
                    runtime
                        .number(std::str::from_utf8(&entry.name).unwrap())
                        .unwrap(),
                    Some(f64::from(entry.ordinal))
                );
            }
        }
    }
}

// Independent pre-adapter extraction: read the old 1.4 sites and instruction
// operands, so the oracle contains no stored names or proprietary byte arrays.
fn legacy_v14(bytes: &[u8]) -> (Vec<Registration>, Vec<Registration>) {
    let image = PeImage::parse(bytes).unwrap();
    let read = |mut address: u32, count: u32| {
        (0..count)
            .map(|ordinal| {
                let code = image.at(address, 20).unwrap();
                let pointer = u32::from_le_bytes(code[1..5].try_into().unwrap());
                let raw_name = image.at(pointer, 64).unwrap();
                let name = raw_name[..raw_name.iter().position(|&b| b == 0).unwrap()].to_vec();
                let len = if code[5] == 0x6a { 17 } else { 20 };
                let bits = if len == 17 {
                    u32::from(code[6])
                } else {
                    u32::from_le_bytes(code[6..10].try_into().unwrap())
                };
                assert_eq!(f32::from_bits(bits), ordinal as f32);
                address += len;
                Registration {
                    name,
                    ordinal,
                    receiver: CanonicalIdentity {
                        address: CanonicalVa(0x93aab0),
                        role: PointerRole::VmReceiver,
                    },
                    binder: CanonicalIdentity {
                        address: CanonicalVa(0x4d64a0),
                        role: PointerRole::Binder,
                    },
                }
            })
            .collect()
    };
    (read(0x4d8254, 52), read(0x4d90a2, 45))
}

mod script_numbers;
