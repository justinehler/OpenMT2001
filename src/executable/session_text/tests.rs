//! Authored operands, names and positions; nothing from any supplied game.
//! Only each instruction's opcode and register form follows the locator's
//! shape, so every immediate and displacement below is invented.
use super::*;

const CODE: u32 = 0x401000;
struct Fixture {
    code: Vec<u8>,
    data: Vec<u8>,
    data_va: u32,
}
impl Fixture {
    fn string(&mut self, value: &str) -> u32 {
        let at = self.data_va + self.data.len() as u32;
        self.data.extend_from_slice(value.as_bytes());
        self.data.push(0);
        at
    }
    fn emit(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }
    fn word(&mut self, value: u32) {
        self.emit(&value.to_le_bytes());
    }
    fn call(&mut self, target: u32) {
        self.emit(&[0xe8]);
        let next = CODE + self.code.len() as u32 + 4;
        self.word(target.wrapping_sub(next));
    }
    fn push(&mut self, value: u32) {
        if value < 128 {
            self.emit(&[0x6a, value as u8]);
        } else {
            self.emit(&[0x68]);
            self.word(value);
        }
    }
    fn introduction(&mut self, decade: u8, name: &str, near: bool) {
        let name = self.string(name);
        // The music call: two arguments, the object, then the call.
        self.push(0x41);
        self.push(u32::from(decade));
        self.emit(&[0xb9]);
        self.word(0x1234);
        self.call(CODE + 0x40);
        // The guarded skip, in either of its encodings.
        self.emit(&[0x84, 0xdb]);
        if near {
            self.emit(&[0x0f, 0x84]);
            self.word(0x2b);
        } else {
            self.emit(&[0x74, 0x2b]);
        }
        // The script call: argument, delay, name, the object, then the call.
        self.push(0x42);
        self.push(0x2222);
        self.push(name);
        self.emit(&[0xb9]);
        self.word(0x5678);
        self.call(CODE + 0x80);
        self.emit(&[0xc3]);
    }
    /// A record call with the heading pushed last, as the original does.
    fn record(&mut self, heading: u32, names: &[u32]) {
        for slot in (0..5).rev() {
            match names.get(slot) {
                Some(&name) => self.push(name),
                // Absent names alternate between the two push encodings.
                None if slot % 2 == 0 => self.push(0),
                None => {
                    self.emit(&[0x68]);
                    self.word(0);
                }
            }
        }
        self.push(heading);
        self.call(CODE + 0xc0);
    }
    fn credits(&mut self) {
        let programmers: Vec<_> = (0..11)
            .map(|i| self.string(&format!("Invented {i}")))
            .collect();
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let table = self.data_va + self.data.len() as u32;
        for pointer in programmers {
            self.data.extend_from_slice(&pointer.to_le_bytes());
        }
        // The opening record; the locator reads only its heading.
        for argument in [0x51, 0x52, 0x53, 0x54, 0x55] {
            self.push(argument);
        }
        self.push(900);
        self.call(CODE + 0xc0);
        self.emit(&[0x90; 8]);
        // The programmer loop: load the position, three arguments, load the
        // name, two more arguments around it, then the record call.
        self.emit(&[0x8b, 0x06]);
        for argument in [0x31, 0x32, 0x33] {
            self.push(argument);
        }
        self.emit(&[0x8b, 0x0c, 0x85]);
        self.word(table);
        self.push(0x34);
        self.emit(&[0x51]);
        self.push(0x35);
        self.call(CODE + 0xc0);
        // Release the arguments, advance by one table entry and repeat.
        self.emit(&[0x83, 0xc4, 0x2c]);
        self.emit(&[0x83, 0xc6, 0x04]);
        self.emit(&[0x4f]);
        self.emit(&[0x75, 0x5d]);
        for i in 0..20u32 {
            let names: Vec<_> = (0..i % 6)
                .map(|slot| self.string(&format!("Person {i}.{slot}")))
                .collect();
            self.record(if i < 2 { 0 } else { 700 + i }, &names);
            if i % 3 == 2 {
                self.emit(&[0x83, 0xc4, 0x34]);
            }
        }
        self.emit(&[0x5f, 0xc3]);
    }
    fn image(&self) -> Vec<u8> {
        let mut bytes = vec![0; 0x2200];
        let put = |bytes: &mut Vec<u8>, at: usize, value: u32| {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes())
        };
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, 0x400000);
        for (header, rva, raw, flags) in [
            (0x178, 0x1000, 0x200, 0x6000_0020),
            (0x1a0, self.data_va - 0x400000, 0x1200, 0xc000_0040),
        ] {
            for (at, value) in [(8, 0x1000), (12, rva), (16, 0x1000), (20, raw), (36, flags)] {
                put(&mut bytes, header + at, value);
            }
        }
        bytes[0x200..0x200 + self.code.len()].copy_from_slice(&self.code);
        bytes[0x1200..0x1200 + self.data.len()].copy_from_slice(&self.data);
        bytes
    }
}
fn fixture(shift: u32) -> Fixture {
    let mut fixture = Fixture {
        code: vec![0x90; shift as usize],
        data: vec![0; shift as usize],
        data_va: 0x402000 + shift * 0x10,
    };
    for decade in 1..=5 {
        fixture.introduction(decade, &format!("Opening_{decade}"), decade < 4);
    }
    fixture.credits();
    fixture
}

#[test]
fn moved_layouts_give_the_same_named_products() {
    for shift in [0x100, 0x180] {
        let bytes = fixture(shift).image();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let events = data.get(ERA_INTRODUCTIONS).unwrap();
        assert_eq!(
            events.names,
            std::array::from_fn(|i| format!("Opening_{}", i + 1))
        );
        let credits = data.get(CREDITS).unwrap();
        assert_eq!(credits.opening, TextKey(900));
        assert_eq!(credits.programmers[10], b"Invented 10");
        assert_eq!(credits.records[1].heading, None);
        assert_eq!(credits.records[5].heading, Some(TextKey(705)));
        assert_eq!(credits.records[5].names.len(), 5);
        assert_eq!(credits.records[5].names[4], b"Person 5.4");
        assert!(credits.records[6].names.is_empty());

        let mut state = 7;
        let lines = crate::session::result::credit_lines(&image, &mut state).unwrap();
        assert_eq!(lines.len(), 32);
        assert_eq!(lines[0].heading_id, Some(900));
        assert!(lines[0].names.is_empty());
        assert!(lines[1..12].iter().all(|line| line.heading_id.is_none()));
        assert_eq!(lines[17].heading_id, Some(705));
        assert_eq!(lines[17].names[4][0], b'P' - 32);
    }
}

#[test]
fn incomplete_or_repeated_sites_leave_the_item_unavailable() {
    let mut missing = Fixture {
        code: Vec::new(),
        data: Vec::new(),
        data_va: 0x402000,
    };
    for decade in 1..=4 {
        missing.introduction(decade, "Only_four", false);
    }
    let mut repeated = fixture(0x100);
    repeated.introduction(3, "Again", false);
    repeated.credits();
    for fixture in [missing, repeated] {
        let bytes = fixture.image();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        assert!(data.get(ERA_INTRODUCTIONS).is_err());
        assert!(data.get(CREDITS).is_err());
    }
}
