//! Structural extraction of AI behaviour inputs. Each input is found by the
//! instructions around its use, so it follows the code of whichever build is
//! supplied. Operands are read as data; nothing is executed.
use super::{raw_pe::RawPe, schema::UserVa};
use crate::game_data::{
    Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, ai_behaviour::*,
};
use std::collections::{BTreeMap, BTreeSet};

mod sites;
use sites::Id;

/// Consecutive instructions, one step each: fixed leading bytes in hex, then
/// `..` for every wildcarded byte. `at` is the instruction naming the input.
struct Pattern {
    at: usize,
    steps: &'static [&'static str],
}
/// One use of an input. `fallback` shapes are other uses of the same constant,
/// tried only in builds that have no use at all matching `primary`.
struct Site {
    id: Id,
    /// Offset of the absolute address within the `at` instruction.
    operand: usize,
    primary: &'static [Pattern],
    fallback: &'static [Pattern],
}

type Result<T> = std::result::Result<T, Absence>;

const CODE_LIMIT: usize = 32 * 1024 * 1024;
/// Records 47b240 can index: selectors -1 through 9, then actions -1 through 9.
const RECORDS: usize = 11;
const RECORD: usize = 264;
/// The profile switches, in address order. The engine uses seven of them.
const SWITCHES: usize = 9;
const USED_SWITCHES: [usize; 7] = [0, 1, 2, 3, 4, 5, 7];
const CHARACTERS: usize = 10;

struct Compiled {
    first: u8,
    head: Vec<(usize, u8)>,
    len: usize,
    operand: usize,
}
fn nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        _ => byte - b'a' + 10,
    }
}
fn compile(pattern: &Pattern, operand: usize) -> Compiled {
    let mut head = Vec::new();
    let mut len = 0;
    let mut at = 0;
    for (index, step) in pattern.steps.iter().enumerate() {
        if index == pattern.at {
            at = len + operand;
        }
        for pair in step.as_bytes().chunks_exact(2) {
            if pair != b".." {
                head.push((len, nibble(pair[0]) << 4 | nibble(pair[1])));
            }
            len += 1;
        }
    }
    Compiled {
        first: head[0].1,
        head,
        len,
        operand: at,
    }
}
impl Compiled {
    fn operand_at(&self, code: &[u8], at: usize) -> Option<u32> {
        let body = code.get(at..at.checked_add(self.len)?)?;
        if !self.head.iter().all(|&(i, byte)| body[i] == byte) {
            return None;
        }
        word(body, self.operand)
    }
}
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn code<'a>(raw: &'a RawPe<'_>) -> Result<Vec<(u32, &'a [u8])>> {
    let mut result = Vec::new();
    let mut total = 0usize;
    for section in raw.sections() {
        if section.characteristics & 0x2000_0000 == 0 || section.characteristics & 0x8000_0000 != 0
        {
            continue;
        }
        total = total
            .checked_add(section.raw.len)
            .filter(|&total| total <= CODE_LIMIT)
            .ok_or(Absence::Malformed)?;
        let address = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or(Absence::Malformed)?;
        result.push((
            address,
            raw.file_at(section.raw).map_err(|_| Absence::Malformed)?,
        ));
    }
    Ok(result)
}

/// Every operand each site's shapes name, found in one pass over the code.
struct Scan {
    primary: Vec<BTreeSet<u32>>,
    fallback: Vec<BTreeSet<u32>>,
}
impl Scan {
    fn new(code: &[(u32, &[u8])]) -> Self {
        let mut compiled = Vec::new();
        for (index, site) in sites::ALL.iter().enumerate() {
            for (fallback, patterns) in [(false, site.primary), (true, site.fallback)] {
                for pattern in patterns {
                    compiled.push((index, fallback, compile(pattern, site.operand)));
                }
            }
        }
        let mut first: [Vec<usize>; 256] = std::array::from_fn(|_| Vec::new());
        for (index, (_, _, pattern)) in compiled.iter().enumerate() {
            first[usize::from(pattern.first)].push(index);
        }
        let mut scan = Self {
            primary: vec![BTreeSet::new(); sites::ALL.len()],
            fallback: vec![BTreeSet::new(); sites::ALL.len()],
        };
        for (_, bytes) in code {
            for (at, byte) in bytes.iter().enumerate() {
                for &index in &first[usize::from(*byte)] {
                    let (site, fallback, pattern) = &compiled[index];
                    let Some(address) = pattern.operand_at(bytes, at) else {
                        continue;
                    };
                    let found = if *fallback {
                        &mut scan.fallback[*site]
                    } else {
                        &mut scan.primary[*site]
                    };
                    // Two addresses already make the site ambiguous.
                    if found.len() < 2 {
                        found.insert(address);
                    }
                }
            }
        }
        scan
    }
    /// The address a site names, and whether it took a fallback shape.
    fn address(&self, id: Id) -> Result<(u32, bool)> {
        let index = sites::ALL
            .iter()
            .position(|site| site.id == id)
            .ok_or(Absence::Missing)?;
        let (found, derived) = if self.primary[index].is_empty() {
            (&self.fallback[index], true)
        } else {
            (&self.primary[index], false)
        };
        match found.len() {
            0 => Err(Absence::Missing),
            1 => found
                .first()
                .map(|&address| (address, derived))
                .ok_or(Absence::Missing),
            _ => Err(Absence::Ambiguous),
        }
    }
}

/// Reads one item's inputs and remembers whether any used a fallback shape.
struct Reader<'a, 'b> {
    raw: &'a RawPe<'b>,
    scan: &'a Scan,
    derived: bool,
}
impl<'a> Reader<'a, '_> {
    fn address(&mut self, id: Id) -> Result<u32> {
        let (address, derived) = self.scan.address(id)?;
        self.derived |= derived;
        Ok(address)
    }
    fn data(&self, address: u32, len: usize) -> Result<&'a [u8]> {
        let end = u64::from(address) + len as u64;
        let inside = self.raw.sections().iter().any(|section| {
            let start = u64::from(self.raw.base().0) + u64::from(section.rva);
            section.characteristics & 0x2000_0000 == 0
                && start <= u64::from(address)
                && end <= start + section.raw.len as u64
        });
        if !inside {
            return Err(Absence::Malformed);
        }
        self.raw
            .at(UserVa(address), len)
            .map_err(|_| Absence::Malformed)
    }
    fn float_at(&self, address: u32) -> Result<f32> {
        let value = f32::from_le_bytes(
            self.data(address, 4)?
                .try_into()
                .map_err(|_| Absence::Malformed)?,
        );
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    }
    fn float(&mut self, id: Id) -> Result<f32> {
        let address = self.address(id)?;
        self.float_at(address)
    }
    fn floats<const N: usize>(&mut self, ids: [Id; N]) -> Result<[f32; N]> {
        let mut values = [0.0; N];
        for (value, id) in values.iter_mut().zip(ids) {
            *value = self.float(id)?;
        }
        Ok(values)
    }
    fn double(&mut self, id: Id) -> Result<f64> {
        let address = self.address(id)?;
        let value = f64::from_le_bytes(
            self.data(address, 8)?
                .try_into()
                .map_err(|_| Absence::Malformed)?,
        );
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    }
    /// A script name, read only through its terminator.
    fn name(&mut self, id: Id) -> Result<String> {
        let address = self.address(id)?;
        let mut name = String::new();
        for offset in 0..64 {
            let at = address.checked_add(offset).ok_or(Absence::Malformed)?;
            match self.data(at, 1)?[0] {
                0 if !name.is_empty() => return Ok(name),
                byte if byte.is_ascii_alphanumeric() || byte == b'_' => {
                    name.push(char::from(byte))
                }
                _ => break,
            }
        }
        Err(Absence::Malformed)
    }
    /// Four category identities stored downwards from the named word.
    fn categories(&mut self, id: Id) -> Result<[u32; 4]> {
        let top = self.address(id)?;
        let mut categories = [0; 4];
        for (index, category) in (0u32..).zip(categories.iter_mut()) {
            let at = top.checked_sub(index * 4).ok_or(Absence::Malformed)?;
            *category = word(self.data(at, 4)?, 0)
                .filter(|&category| category < 52)
                .ok_or(Absence::Malformed)?;
        }
        Ok(categories)
    }
    /// The records around selector zero of 47b240's strategy table; the action
    /// table follows it directly.
    fn records(&mut self) -> Result<PlanRecords> {
        let zero = self.address(Id::PlanRecords)?;
        let first = zero.checked_sub(RECORD as u32).ok_or(Absence::Malformed)?;
        let bytes = self.data(first, 2 * RECORDS * RECORD)?;
        let mut strategies = [[0; RECORD]; RECORDS];
        let mut actions = [[0; RECORD]; RECORDS];
        for (record, source) in strategies
            .iter_mut()
            .chain(&mut actions)
            .zip(bytes.chunks_exact(RECORD))
        {
            // The name must end before the record's two trailing words.
            if !source[..RECORD - 8].contains(&0) {
                return Err(Absence::Malformed);
            }
            record.copy_from_slice(source);
        }
        Ok(PlanRecords {
            strategies,
            actions,
        })
    }
}

/// A profile routine: load the fallback constant, bound the character, jump
/// through a table, and in each case replace the loaded constant.
fn switch(reader: &Reader<'_, '_>, body: &[u8]) -> Option<Result<FactorRow>> {
    // mov eax,[esp+4]; fld m32; cmp eax,CHARACTERS-1; ja; jmp [eax*4+table]
    if body[..4] != [0x8b, 0x44, 0x24, 0x04]
        || body[4..6] != [0xd9, 0x05]
        || body[10..12] != [0x83, 0xf8]
        || usize::from(body[12]) != CHARACTERS - 1
        || body[13] != 0x77
        || body[15..18] != [0xff, 0x24, 0x85]
    {
        return None;
    }
    let row = || {
        let fallback = reader.float_at(word(body, 6).ok_or(Absence::Malformed)?)?;
        let table = word(body, 18).ok_or(Absence::Malformed)?;
        let mut characters = [0.0; CHARACTERS];
        for (index, value) in (0u32..).zip(characters.iter_mut()) {
            let entry = table.checked_add(index * 4).ok_or(Absence::Malformed)?;
            let case = reader
                .raw
                .at(UserVa(entry), 4)
                .ok()
                .and_then(|bytes| word(bytes, 0))
                .ok_or(Absence::Malformed)?;
            // fstp st(0); fld m32
            let case = reader
                .raw
                .at(UserVa(case), 8)
                .map_err(|_| Absence::Malformed)?;
            if case[..4] != [0xdd, 0xd8, 0xd9, 0x05] {
                return Err(Absence::Malformed);
            }
            *value = reader.float_at(word(case, 4).ok_or(Absence::Malformed)?)?;
        }
        Ok(FactorRow {
            fallback,
            characters,
        })
    };
    Some(row())
}
fn profile_factors(reader: &Reader<'_, '_>, code: &[(u32, &[u8])]) -> Result<ProfileFactors> {
    let mut switches = BTreeMap::new();
    for (base, bytes) in code {
        for (at, body) in (0u32..).zip(bytes.windows(22)) {
            if let Some(row) = switch(reader, body) {
                switches.insert(base.wrapping_add(at), row);
                if switches.len() > SWITCHES {
                    return Err(Absence::Ambiguous);
                }
            }
        }
    }
    if switches.len() != SWITCHES {
        return Err(Absence::Missing);
    }
    let switches: Vec<_> = switches.into_values().collect();
    let mut rows = [FactorRow {
        fallback: 0.0,
        characters: [0.0; CHARACTERS],
    }; 7];
    for (row, index) in rows.iter_mut().zip(USED_SWITCHES) {
        *row = switches[index]?;
    }
    Ok(ProfileFactors { rows })
}

fn add<T: GameItem>(
    builder: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    reader: &mut Reader<'_, '_>,
    build: impl FnOnce(&mut Reader<'_, '_>) -> Result<T>,
) -> std::result::Result<(), String> {
    builder.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    reader.derived = false;
    match build(reader) {
        Ok(value) => builder.insert(key, value, reader.derived),
        Err(reason) => builder.unavailable(key, reason),
    }
}

pub(crate) fn register(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> std::result::Result<(), String> {
    let code = code(raw);
    // An unreadable code section leaves every input absent.
    let code = code.as_deref().unwrap_or(&[]);
    let scan = Scan::new(code);
    let reader = &mut Reader {
        raw,
        scan: &scan,
        derived: false,
    };
    add(
        builder,
        CONTROLLER_PARAMETERS,
        "AI controller",
        reader,
        |r| {
            Ok(ControllerParameters {
                recovered_cash: r.float(Id::RecoveredCash)?,
                viable_cash: r.float(Id::ViableCash)?,
                card_cash: r.float(Id::CardCash)?,
            })
        },
    )?;
    add(builder, FINANCE_PARAMETERS, "AI finance", reader, |r| {
        Ok(FinanceParameters {
            utility_share: r.float(Id::UtilityShare)?,
            liquidation_income_scale: r.float(Id::LiquidationIncome)?,
            recovery_income_scale: r.float(Id::RecoveryIncome)?,
            liquidation_trim: r.float(Id::LiquidationTrim)?,
            performance_margin: r.float(Id::PerformanceMargin)?,
        })
    })?;
    add(
        builder,
        MAINTENANCE_PARAMETERS,
        "AI maintenance",
        reader,
        |r| {
            Ok(MaintenanceParameters {
                portfolio_land_scale: r.float(Id::PortfolioLand)?,
                sale_chance_scale: r.float(Id::SaleChance)?,
                removed_profit_factor: r.double(Id::RemovedProfit)?,
                removed_value_scale: r.float(Id::RemovedValue)?,
            })
        },
    )?;
    add(
        builder,
        CONSTRUCTION_CHOICE,
        "AI construction choices",
        reader,
        |r| {
            Ok(ConstructionChoice {
                demand_divisor: r.float(Id::DemandDivisor)?,
                cash_reserve: r.float(Id::CashReserve)?,
                demolition_margin: r.float(Id::DemolitionMargin)?,
                housing_cash: r.float(Id::HousingCash)?,
                housing_budget_share: r.float(Id::HousingShare)?,
                housing_budget_floor: r.float(Id::HousingFloor)?,
                footprint_factors: r.floats([
                    Id::Footprint0,
                    Id::Footprint1,
                    Id::Footprint2,
                    Id::Footprint3,
                ])?,
                floor_factors: r.floats([Id::Floor0, Id::Floor1, Id::Floor2, Id::Floor3])?,
            })
        },
    )?;
    add(builder, OFFER_PARAMETERS, "AI offers", reader, |r| {
        Ok(OfferParameters {
            auction_cash: r.float(Id::AuctionCash)?,
            auction_margin: r.float(Id::AuctionMargin)?,
            retry_chance_scale: r.float(Id::RetryChance)?,
            retry_premium_scale: r.float(Id::RetryPremium)?,
            evaluation_scale: r.float(Id::EvaluationScale)?,
            takeover_cash: r.float(Id::TakeoverCash)?,
        })
    })?;
    add(builder, PROFILE_FACTORS, "AI profiles", reader, |r| {
        profile_factors(r, code)
    })?;
    add(
        builder,
        STRATEGY_SCRIPTS,
        "AI strategy scripts",
        reader,
        |r| {
            Ok(StrategyScripts {
                names: [
                    r.name(Id::IdleScript)?,
                    r.name(Id::ModeThreeScript)?,
                    r.name(Id::ModeFourScript)?,
                ],
            })
        },
    )?;
    add(builder, PLAN_RECORDS, "AI strategy selection", reader, |r| {
        r.records()
    })?;
    add(
        builder,
        UTILITY_PROPERTIES,
        "AI utility income",
        reader,
        |r| {
            Ok(UtilityProperties {
                railroads: r.categories(Id::Railroads)?,
                utilities: r.categories(Id::Utilities)?,
            })
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
