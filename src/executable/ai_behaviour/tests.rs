//! Authored executables: the shapes under test around invented operands and
//! values. Wildcarded bytes take a different filler in each layout.
use super::*;
use crate::executable::notice::Report;
use crate::game_data::{Availability, GameDataStore};

const BASE: u32 = 0x40_0000;
const TEXT_RVA: u32 = 0x1000;
const DATA_RVA: u32 = 0x2_0000;
const TEXT_SIZE: usize = 0x8000;
const DATA_SIZE: usize = 0x6000;

struct Fixture {
    code: Vec<u8>,
    data: Vec<u8>,
    filler: u8,
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

impl Fixture {
    fn new(filler: u8, shift: usize) -> Self {
        Self {
            code: vec![0xcc; shift],
            data: vec![0; shift * 4],
            filler,
        }
    }
    fn store(&mut self, bytes: &[u8]) -> u32 {
        let at = self.data.len();
        self.data.extend_from_slice(bytes);
        self.data.resize(self.data.len().next_multiple_of(8), 0);
        BASE + DATA_RVA + at as u32
    }
    /// One use of an input, naming `address`.
    fn emit(&mut self, pattern: &Pattern, operand: usize, address: u32) {
        for (index, step) in pattern.steps.iter().enumerate() {
            let start = self.code.len();
            for pair in step.as_bytes().as_chunks::<2>().0 {
                self.code.push(if pair == b".." {
                    self.filler
                } else {
                    nibble(pair[0]) << 4 | nibble(pair[1])
                });
            }
            if index == pattern.at {
                put(&mut self.code, start + operand, address);
            }
        }
        self.code.extend_from_slice(&[0xcc; 3]);
    }
    fn site(&mut self, site: &Site, address: u32) {
        self.emit(&site.primary[0], site.operand, address);
    }
    fn finish(&self) -> Vec<u8> {
        assert!(self.code.len() <= TEXT_SIZE && self.data.len() <= DATA_SIZE);
        let mut bytes = vec![0; 0x400 + TEXT_SIZE + DATA_SIZE];
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 60, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, BASE);
        let sections = [
            (TEXT_RVA, 0x400, TEXT_SIZE, 0x6000_0020),
            (DATA_RVA, 0x400 + TEXT_SIZE, DATA_SIZE, 0x4000_0040),
        ];
        for (i, (rva, offset, size, flags)) in sections.into_iter().enumerate() {
            let at = 0x178 + i * 40;
            put(&mut bytes, at + 8, size as u32);
            put(&mut bytes, at + 12, rva);
            put(&mut bytes, at + 16, size as u32);
            put(&mut bytes, at + 20, offset as u32);
            put(&mut bytes, at + 36, flags);
        }
        bytes[0x400..0x400 + self.code.len()].copy_from_slice(&self.code);
        bytes[0x400 + TEXT_SIZE..][..self.data.len()].copy_from_slice(&self.data);
        bytes
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Primary,
    Absent,
    /// A second use naming the same input.
    Repeated,
    /// A second use naming another input.
    Conflicting,
}

fn fixture(filler: u8, shift: usize, uses: impl Fn(Id) -> Use) -> Vec<u8> {
    let mut fixture = Fixture::new(filler, shift);
    for site in sites::ALL {
        let input = |fixture: &mut Fixture| match site.id {
            Id::IdleScript => fixture.store(b"AUTHORED_REST\0"),
            Id::ModeThreeScript => fixture.store(b"AUTHORED_THREE\0"),
            Id::ModeFourScript => fixture.store(b"AUTHORED_FOUR\0"),
            Id::PlanRecords => {
                let mut records = vec![0; 2 * RECORDS * RECORD];
                for (index, record) in records.as_chunks_mut::<RECORD>().0.iter_mut().enumerate() {
                    record[0] = b'a' + index as u8;
                    record[RECORD - 8] = index as u8;
                }
                fixture.store(&records) + RECORD as u32
            }
        };
        let address = input(&mut fixture);
        match uses(site.id) {
            Use::Absent => {}
            Use::Primary => fixture.site(site, address),
            Use::Repeated => {
                fixture.site(site, address);
                fixture.site(site, address);
            }
            Use::Conflicting => {
                fixture.site(site, address);
                let other = input(&mut fixture);
                fixture.site(site, other);
            }
        }
    }
    fixture.finish()
}

fn extract(bytes: &[u8]) -> GameDataStore {
    let raw = RawPe::parse(bytes).unwrap();
    let mut builder = StoreBuilder::new(Report::default());
    register(&raw, &mut builder).unwrap();
    builder.finish().unwrap()
}

fn absence<T: GameItem>(data: &GameDataStore, key: ItemKey<T>) -> Option<Absence> {
    data.get(key).err().map(|error| error.reason)
}

#[test]
fn extracts_scripts_and_records_from_moved_layouts_with_module_parameters() {
    for (filler, shift) in [(0x00, 0), (0x5a, 0x150)] {
        let data = extract(&fixture(filler, shift, |_| Use::Primary));
        assert_eq!(unavailable(&data), []);
        assert_eq!(
            *data.get(CONTROLLER_PARAMETERS).unwrap(),
            gameplay_values::ai::CONTROLLER_PARAMETERS
        );
        assert_eq!(
            *data.get(FINANCE_PARAMETERS).unwrap(),
            gameplay_values::ai::FINANCE_PARAMETERS
        );
        assert_eq!(
            *data.get(MAINTENANCE_PARAMETERS).unwrap(),
            gameplay_values::ai::MAINTENANCE_PARAMETERS
        );
        assert_eq!(
            *data.get(CONSTRUCTION_CHOICE).unwrap(),
            gameplay_values::ai::CONSTRUCTION_CHOICE
        );
        assert_eq!(
            *data.get(OFFER_PARAMETERS).unwrap(),
            gameplay_values::ai::OFFER_PARAMETERS
        );
        assert_eq!(
            *data.get(PROFILE_FACTORS).unwrap(),
            gameplay_values::ai::PROFILE_FACTORS
        );
        let scripts = data.get(STRATEGY_SCRIPTS).unwrap();
        assert_eq!(scripts.name(StrategyScript::Idle), "AUTHORED_REST");
        assert_eq!(scripts.name(StrategyScript::ModeFour), "AUTHORED_FOUR");
        let records = data.get(PLAN_RECORDS).unwrap();
        assert_eq!(records.strategy(u32::MAX).unwrap()[0], b'a');
        assert_eq!(records.strategy(0).unwrap()[0], b'b');
        assert_eq!(records.action(9).unwrap()[0], b'a' + 21);
        assert!(records.action(10).is_none());
        assert_eq!(
            data.info(&OFFER_PARAMETERS.id()).unwrap().availability,
            Availability::Resolved
        );
    }
}

fn unavailable(data: &GameDataStore) -> Vec<(&'static str, Availability)> {
    [
        CONTROLLER_PARAMETERS.id(),
        FINANCE_PARAMETERS.id(),
        MAINTENANCE_PARAMETERS.id(),
        CONSTRUCTION_CHOICE.id(),
        OFFER_PARAMETERS.id(),
        PROFILE_FACTORS.id(),
        STRATEGY_SCRIPTS.id(),
        PLAN_RECORDS.id(),
    ]
    .into_iter()
    .map(|id| (id.name, data.info(&id).unwrap().availability))
    .filter(|(_, availability)| *availability != Availability::Resolved)
    .collect()
}

#[test]
fn repeated_uses_agree_and_conflicting_uses_are_ambiguous() {
    let data = extract(&fixture(0x21, 8, |id| match id {
        Id::IdleScript => Use::Repeated,
        Id::ModeThreeScript => Use::Conflicting,
        Id::PlanRecords => Use::Absent,
        _ => Use::Primary,
    }));
    assert_eq!(absence(&data, STRATEGY_SCRIPTS), Some(Absence::Ambiguous));
    assert_eq!(absence(&data, PLAN_RECORDS), Some(Absence::Missing));
    assert!(data.get(OFFER_PARAMETERS).is_ok());
}

/// Every behaviour item as text; floats print their shortest exact form.
fn items(data: &GameDataStore) -> [String; 8] {
    fn item<T: GameItem + std::fmt::Debug>(data: &GameDataStore, key: ItemKey<T>) -> String {
        format!("{:?}", data.get(key).unwrap())
    }
    [
        item(data, CONTROLLER_PARAMETERS),
        item(data, FINANCE_PARAMETERS),
        item(data, MAINTENANCE_PARAMETERS),
        item(data, CONSTRUCTION_CHOICE),
        item(data, OFFER_PARAMETERS),
        item(data, PROFILE_FACTORS),
        item(data, STRATEGY_SCRIPTS),
        item(data, PLAN_RECORDS),
    ]
}

#[test]
#[ignore = "requires EXE 1.4"]
fn retail_items_equal_the_positions_they_replace() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let located = extract(&bytes);
    // The authored fixtures read each input at its 1.4 position.
    let positions = crate::game_data::testing::authored_ai(&bytes).unwrap();
    assert_eq!(items(&located), items(&positions));
    let records = located.get(PLAN_RECORDS).unwrap();
    let defaults = positions
        .get(crate::game_data::player::AI_RESET_TEMPLATES)
        .unwrap();
    assert_eq!(records.strategy(9), Some(&defaults.strategy));
    assert_eq!(records.action(9), Some(&defaults.finance));
}

/// See `VERSION_SETS` in the executable text-field tests.
#[test]
#[ignore = "requires VERSION_SETS"]
fn genuine_releases_hold_the_same_behaviour_items() {
    let Some(root) = crate::fixtures::optional("VERSION_SETS") else {
        eprintln!("skipped: private release sets not configured");
        return;
    };
    let read = |version: &str| std::fs::read(root.join(version).join("mc.exe")).unwrap();
    let retail = items(&extract(&read("v14")));
    for version in ["v10", "v12", "v13"] {
        let data = extract(&read(version));
        for (index, (item, expected)) in items(&data).iter().zip(&retail).enumerate() {
            assert!(
                item == expected,
                "{version} behaviour item {index} differs from 1.4"
            );
        }
    }
}
