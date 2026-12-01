//! Structural extraction of AI behaviour script and plan inputs. Numeric
//! behaviour parameters come from `gameplay_values::ai`.
use super::{raw_pe::RawPe, schema::UserVa};
use crate::game_data::{
    Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, ai_behaviour::*,
};
use crate::gameplay_values;
use std::collections::BTreeSet;

mod sites;
use sites::Id;

/// Consecutive instructions, one step each: fixed leading bytes in hex, then
/// `..` for every wildcarded byte. `at` is the instruction naming the input.
struct Pattern {
    at: usize,
    steps: &'static [&'static str],
}
/// One use of an input.
struct Site {
    id: Id,
    /// Offset of the absolute address within the `at` instruction.
    operand: usize,
    primary: &'static [Pattern],
}

type Result<T> = std::result::Result<T, Absence>;

const CODE_LIMIT: usize = 32 * 1024 * 1024;
/// Records 47b240 can index: selectors -1 through 9, then actions -1 through 9.
const RECORDS: usize = 11;
const RECORD: usize = 264;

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
        for pair in step.as_bytes().as_chunks::<2>().0 {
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
}
impl Scan {
    fn new(code: &[(u32, &[u8])]) -> Self {
        let mut compiled = Vec::new();
        for (index, site) in sites::ALL.iter().enumerate() {
            for pattern in site.primary {
                compiled.push((index, compile(pattern, site.operand)));
            }
        }
        let mut first: [Vec<usize>; 256] = std::array::from_fn(|_| Vec::new());
        for (index, (_, pattern)) in compiled.iter().enumerate() {
            first[usize::from(pattern.first)].push(index);
        }
        let mut scan = Self {
            primary: vec![BTreeSet::new(); sites::ALL.len()],
        };
        for (_, bytes) in code {
            for (at, byte) in bytes.iter().enumerate() {
                for &index in &first[usize::from(*byte)] {
                    let (site, pattern) = &compiled[index];
                    let Some(address) = pattern.operand_at(bytes, at) else {
                        continue;
                    };
                    let found = &mut scan.primary[*site];
                    // Two addresses already make the site ambiguous.
                    if found.len() < 2 {
                        found.insert(address);
                    }
                }
            }
        }
        scan
    }
    fn address(&self, id: Id) -> Result<u32> {
        let index = sites::ALL
            .iter()
            .position(|site| site.id == id)
            .ok_or(Absence::Missing)?;
        let found = &self.primary[index];
        match found.len() {
            0 => Err(Absence::Missing),
            1 => found.first().copied().ok_or(Absence::Missing),
            _ => Err(Absence::Ambiguous),
        }
    }
}

struct Reader<'a, 'b> {
    raw: &'a RawPe<'b>,
    scan: &'a Scan,
}
impl<'a> Reader<'a, '_> {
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
    /// A script name, read only through its terminator.
    fn name(&self, id: Id) -> Result<String> {
        let address = self.scan.address(id)?;
        let mut name = String::new();
        for offset in 0..64 {
            let at = address.checked_add(offset).ok_or(Absence::Malformed)?;
            match self.data(at, 1)?[0] {
                0 if !name.is_empty() => return Ok(name),
                byte if byte.is_ascii_alphanumeric() || byte == b'_' => name.push(char::from(byte)),
                _ => break,
            }
        }
        Err(Absence::Malformed)
    }
    /// The records around selector zero of 47b240's strategy table; the action
    /// table follows it directly.
    fn records(&self) -> Result<PlanRecords> {
        let zero = self.scan.address(Id::PlanRecords)?;
        let first = zero.checked_sub(RECORD as u32).ok_or(Absence::Malformed)?;
        let bytes = self.data(first, 2 * RECORDS * RECORD)?;
        let mut strategies = [[0; RECORD]; RECORDS];
        let mut actions = [[0; RECORD]; RECORDS];
        for (record, source) in strategies
            .iter_mut()
            .chain(&mut actions)
            .zip(bytes.as_chunks::<RECORD>().0)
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

fn add<T: GameItem>(
    builder: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    value: Result<T>,
) -> std::result::Result<(), String> {
    builder.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    match value {
        Ok(value) => builder.insert(key, value, false),
        Err(reason) => builder.unavailable(key, reason),
    }
}

pub(crate) fn register(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> std::result::Result<(), String> {
    let code = code(raw);
    // An unreadable code section leaves every extracted input absent.
    let code = code.as_deref().unwrap_or(&[]);
    let scan = Scan::new(code);
    let reader = Reader { raw, scan: &scan };
    add(
        builder,
        CONTROLLER_PARAMETERS,
        "AI controller",
        Ok(gameplay_values::ai::CONTROLLER_PARAMETERS),
    )?;
    add(
        builder,
        FINANCE_PARAMETERS,
        "AI finance",
        Ok(gameplay_values::ai::FINANCE_PARAMETERS),
    )?;
    add(
        builder,
        MAINTENANCE_PARAMETERS,
        "AI maintenance",
        Ok(gameplay_values::ai::MAINTENANCE_PARAMETERS),
    )?;
    add(
        builder,
        CONSTRUCTION_CHOICE,
        "AI construction choices",
        Ok(gameplay_values::ai::CONSTRUCTION_CHOICE),
    )?;
    add(
        builder,
        OFFER_PARAMETERS,
        "AI offers",
        Ok(gameplay_values::ai::OFFER_PARAMETERS),
    )?;
    add(
        builder,
        PROFILE_FACTORS,
        "AI profiles",
        Ok(gameplay_values::ai::PROFILE_FACTORS),
    )?;
    add(
        builder,
        STRATEGY_SCRIPTS,
        "AI strategy scripts",
        (|| {
            Ok(StrategyScripts {
                names: [
                    reader.name(Id::IdleScript)?,
                    reader.name(Id::ModeThreeScript)?,
                    reader.name(Id::ModeFourScript)?,
                ],
            })
        })(),
    )?;
    add(
        builder,
        PLAN_RECORDS,
        "AI strategy selection",
        reader.records(),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
