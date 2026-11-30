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
        let pattern = &site.primary[0];
        let start = self.code.len();
        self.emit(pattern, site.operand, address);
        // The removed business's two multiplies are two instructions apart,
        // so one stretch of code serves both.
        if site.id == Id::RemovedProfit {
            let value = self.store(&scalar(Id::RemovedValue).to_le_bytes());
            let before: usize = pattern.steps[..pattern.at + 2]
                .iter()
                .map(|step| step.len() / 2)
                .sum();
            put(&mut self.code, start + before + site.operand, value);
        }
    }
    /// A profile routine returning `fallback` or one value per character.
    fn switch(&mut self, fallback: f32, values: [f32; CHARACTERS]) {
        let fallback = self.store(&fallback.to_le_bytes());
        let values: Vec<_> = values
            .iter()
            .map(|value| self.store(&value.to_le_bytes()))
            .collect();
        let start = self.code.len();
        let address = |at: usize| BASE + TEXT_RVA + at as u32;
        self.code
            .extend_from_slice(&[0x8b, 0x44, 0x24, 0x04, 0xd9, 0x05]);
        self.code.extend_from_slice(&fallback.to_le_bytes());
        self.code
            .extend_from_slice(&[0x83, 0xf8, CHARACTERS as u8 - 1, 0x77, self.filler]);
        self.code.extend_from_slice(&[0xff, 0x24, 0x85]);
        let table = start + 22;
        self.code.extend_from_slice(&address(table).to_le_bytes());
        let cases = table + CHARACTERS * 4;
        for index in 0..CHARACTERS {
            self.code
                .extend_from_slice(&address(cases + index * 9).to_le_bytes());
        }
        for value in values {
            self.code.extend_from_slice(&[0xdd, 0xd8, 0xd9, 0x05]);
            self.code.extend_from_slice(&value.to_le_bytes());
            self.code.push(0xc3);
        }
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
    Fallback,
    Absent,
    /// A second use naming the same input.
    Repeated,
    /// A second use naming another input.
    Conflicting,
}

/// Every site's authored float is its position in `sites::ALL`, offset.
fn scalar(id: Id) -> f32 {
    10.25 + sites::ALL.iter().position(|site| site.id == id).unwrap() as f32
}

fn fixture(filler: u8, shift: usize, uses: impl Fn(Id) -> Use, switches: usize) -> Vec<u8> {
    let mut fixture = Fixture::new(filler, shift);
    for site in sites::ALL {
        let input = |fixture: &mut Fixture, offset: u32| match site.id {
            Id::RemovedProfit => fixture.store(&(f64::from(scalar(site.id)) + 0.5).to_le_bytes()),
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
            Id::Railroads | Id::Utilities => {
                let first = if site.id == Id::Railroads { 7 } else { 30 };
                let mut words = [0; 16];
                for index in 0..4 {
                    put(&mut words, 12 - index * 4, first + index as u32);
                }
                fixture.store(&words) + 12
            }
            _ => fixture.store(&(scalar(site.id) + offset as f32).to_le_bytes()),
        };
        let address = input(&mut fixture, 0);
        match uses(site.id) {
            Use::Absent => {}
            // Emitted with the profit multiply.
            Use::Primary if site.id == Id::RemovedValue => {}
            Use::Primary => fixture.site(site, address),
            // The auction gate's other use is the controller's own comparison,
            // already emitted for it.
            Use::Fallback if site.id == Id::AuctionCash => {}
            Use::Fallback => fixture.emit(&site.fallback[0], site.operand, address),
            Use::Repeated => {
                fixture.site(site, address);
                fixture.site(site, address);
            }
            Use::Conflicting => {
                fixture.site(site, address);
                let other = input(&mut fixture, 100);
                fixture.site(site, other);
            }
        }
    }
    for routine in 0..switches {
        let first = 100.0 * routine as f32;
        fixture.switch(first + 50.0, std::array::from_fn(|i| first + i as f32));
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
fn extracts_every_behaviour_input_from_moved_layouts() {
    for (filler, shift) in [(0x00, 0), (0x5a, 0x150)] {
        let data = extract(&fixture(filler, shift, |_| Use::Primary, SWITCHES));
        assert_eq!(unavailable(&data), []);
        let controller = data.get(CONTROLLER_PARAMETERS).unwrap();
        assert_eq!(controller.recovered_cash, scalar(Id::RecoveredCash));
        assert_eq!(controller.viable_cash, scalar(Id::ViableCash));
        assert_eq!(controller.card_cash, scalar(Id::CardCash));
        let finance = data.get(FINANCE_PARAMETERS).unwrap();
        assert_eq!(finance.utility_share, scalar(Id::UtilityShare));
        assert_eq!(finance.recovery_income_scale, scalar(Id::RecoveryIncome));
        let maintenance = data.get(MAINTENANCE_PARAMETERS).unwrap();
        assert_eq!(maintenance.removed_value_scale, scalar(Id::RemovedValue));
        assert_eq!(
            maintenance.removed_profit_factor,
            f64::from(scalar(Id::RemovedProfit)) + 0.5
        );
        let choice = data.get(CONSTRUCTION_CHOICE).unwrap();
        assert_eq!(
            choice.footprint_factors,
            [
                Id::Footprint0,
                Id::Footprint1,
                Id::Footprint2,
                Id::Footprint3
            ]
            .map(scalar)
        );
        assert_eq!(
            choice.floor_factors,
            [Id::Floor0, Id::Floor1, Id::Floor2, Id::Floor3].map(scalar)
        );
        let offers = data.get(OFFER_PARAMETERS).unwrap();
        assert_eq!(offers.auction_cash, scalar(Id::AuctionCash));
        assert_eq!(offers.takeover_cash, scalar(Id::TakeoverCash));
        let profiles = data.get(PROFILE_FACTORS).unwrap();
        // The seventh engine routine is the eighth switch.
        assert_eq!(profiles.factor(ProfileFactor::F47d360, 3), 703.0);
        assert_eq!(profiles.factor(ProfileFactor::F47ce90, 99), 50.0);
        let scripts = data.get(STRATEGY_SCRIPTS).unwrap();
        assert_eq!(scripts.name(StrategyScript::Idle), "AUTHORED_REST");
        assert_eq!(scripts.name(StrategyScript::ModeFour), "AUTHORED_FOUR");
        let records = data.get(PLAN_RECORDS).unwrap();
        assert_eq!(records.strategy(u32::MAX).unwrap()[0], b'a');
        assert_eq!(records.strategy(0).unwrap()[0], b'b');
        assert_eq!(records.action(9).unwrap()[0], b'a' + 21);
        assert!(records.action(10).is_none());
        let utilities = data.get(UTILITY_PROPERTIES).unwrap();
        assert_eq!(utilities.railroads, [7, 8, 9, 10]);
        assert_eq!(utilities.utilities, [30, 31, 32, 33]);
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
        UTILITY_PROPERTIES.id(),
    ]
    .into_iter()
    .map(|id| (id.name, data.info(&id).unwrap().availability))
    .filter(|(_, availability)| *availability != Availability::Resolved)
    .collect()
}

#[test]
fn repeated_uses_agree_and_conflicting_uses_are_ambiguous() {
    let data = extract(&fixture(
        0x21,
        8,
        |id| match id {
            Id::ViableCash => Use::Repeated,
            Id::SaleChance => Use::Conflicting,
            Id::DemandDivisor => Use::Absent,
            _ => Use::Primary,
        },
        SWITCHES,
    ));
    assert!(data.get(CONTROLLER_PARAMETERS).is_ok());
    assert_eq!(
        absence(&data, MAINTENANCE_PARAMETERS),
        Some(Absence::Ambiguous)
    );
    assert_eq!(absence(&data, CONSTRUCTION_CHOICE), Some(Absence::Missing));
    assert!(data.get(OFFER_PARAMETERS).is_ok());
}

#[test]
fn builds_without_a_use_take_the_constant_from_its_other_use() {
    let data = extract(&fixture(
        0x44,
        16,
        |id| match id {
            Id::AuctionCash | Id::RetryChance | Id::RetryPremium => Use::Fallback,
            _ => Use::Primary,
        },
        SWITCHES,
    ));
    let offers = data.get(OFFER_PARAMETERS).unwrap();
    assert_eq!(offers.auction_cash, scalar(Id::RecoveredCash));
    assert_eq!(offers.retry_chance_scale, scalar(Id::RetryChance));
    assert_eq!(offers.retry_premium_scale, scalar(Id::RetryPremium));
    assert_eq!(
        data.info(&OFFER_PARAMETERS.id()).unwrap().availability,
        Availability::Derived
    );
    assert_eq!(
        data.info(&FINANCE_PARAMETERS.id()).unwrap().availability,
        Availability::Resolved
    );
}

#[test]
fn profile_routines_must_all_be_present() {
    for (switches, reason) in [
        (SWITCHES - 1, Absence::Missing),
        (SWITCHES + 1, Absence::Ambiguous),
    ] {
        let data = extract(&fixture(0, 0, |_| Use::Primary, switches));
        assert_eq!(absence(&data, PROFILE_FACTORS), Some(reason));
        assert!(data.get(CONTROLLER_PARAMETERS).is_ok());
    }
}

/// Every behaviour item as text; floats print their shortest exact form.
fn items(data: &GameDataStore) -> [String; 9] {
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
        item(data, UTILITY_PROPERTIES),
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
            assert!(item == expected, "{version}: item {index} differs from 1.4");
        }
        println!("{version}: nine items equal to 1.4's");
    }
}
