//! Structural AI extraction. Instruction operands are read as data, never run.
use super::{raw_pe::RawPe, schema::UserVa};
use crate::{
    game_data::{Absence, ai::*},
    gameplay_values,
    pe::PeImage,
};

mod scoring;

type Result<T> = std::result::Result<T, Absence>;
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
            .ok_or(Absence::Malformed)?;
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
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
fn unique<T>(candidates: Vec<T>) -> Result<T> {
    if candidates.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    candidates.into_iter().next().ok_or(Absence::Missing)
}
// Each shape describes one instruction. Zero mask bits wildcard every
// encoded register, SIB operand, displacement, immediate and address.
type MaskByte = (u8, u8);
const ANY: MaskByte = (0, 0);
const CALL: &[MaskByte] = &[(0xe8, 0xff), ANY, ANY, ANY, ANY];
const LOAD_ACCUMULATOR: &[MaskByte] = &[(0xa1, 0xff), ANY, ANY, ANY, ANY];
const LOAD_REGISTER: &[MaskByte] = &[(0x8b, 0xff), (0x05, 0xc7), ANY, ANY, ANY, ANY];
const MOVE_IMMEDIATE: &[MaskByte] = &[(0xb8, 0xf8), ANY, ANY, ANY, ANY];
const PUSH_REGISTER: &[MaskByte] = &[(0x50, 0xf8)];
const PUSH_BYTE: &[MaskByte] = &[(0x6a, 0xff), ANY];
const PUSH_WORD: &[MaskByte] = &[(0x68, 0xff), ANY, ANY, ANY, ANY];
fn shape(bytes: &[u8], at: usize, pattern: &[MaskByte]) -> bool {
    bytes.get(at..at + pattern.len()).is_some_and(|input| {
        input
            .iter()
            .zip(pattern)
            .all(|(byte, (value, mask))| byte & mask == *value)
    })
}
fn relative(bytes: &[u8], at: usize, address: u32) -> Option<u32> {
    shape(bytes, at, CALL)
        .then(|| {
            Some(
                address
                    .wrapping_add(at as u32 + CALL.len() as u32)
                    .wrapping_add(word(bytes, at + 1)?),
            )
        })
        .flatten()
}
fn identifier(raw: &RawPe<'_>, at: u32) -> Result<String> {
    let mut bytes = Vec::new();
    for i in 0..32 {
        let address = at.checked_add(i).ok_or(Absence::Malformed)?;
        let byte = raw.at(UserVa(address), 1).map_err(|_| Absence::Malformed)?[0];
        if byte == 0 {
            if bytes.is_empty() {
                return Err(Absence::Malformed);
            }
            return String::from_utf8(bytes).map_err(|_| Absence::Malformed);
        }
        if !(byte.is_ascii_alphanumeric() || byte == b'_') {
            return Err(Absence::Malformed);
        }
        bytes.push(byte);
    }
    Err(Absence::Malformed)
}
/// 47f4b0's three script calls share manager and callee. Argument producers
/// distinguish hour, new day and era; names are never matching signatures.
pub(crate) fn script_callbacks(raw: &RawPe<'_>) -> Result<ScriptCallbacks> {
    let mut candidates = Vec::new();
    for (base, bytes) in code(raw)? {
        for (i, body) in bytes.windows(21).enumerate() {
            if !shape(body, 0, LOAD_ACCUMULATOR)
                || !shape(body, 5, MOVE_IMMEDIATE)
                || !shape(body, 10, PUSH_REGISTER)
                || !shape(body, 11, PUSH_WORD)
            {
                continue;
            }
            let Some(target) = relative(body, 16, base + i as u32) else {
                continue;
            };
            let manager = word(body, 6);
            let mut day = Vec::new();
            let mut era = Vec::new();
            let end = (i + 512).min(bytes.len());
            for j in i + 21..end {
                if let Some(call) = bytes.get(j..j + 17)
                    && shape(call, 0, PUSH_BYTE)
                    && shape(call, 2, PUSH_WORD)
                    && shape(call, 7, MOVE_IMMEDIATE)
                    && word(call, 8) == manager
                    && relative(call, 12, base + j as u32) == Some(target)
                {
                    day.push(word(call, 3).ok_or(Absence::Malformed)?);
                }
                if let Some(call) = bytes.get(j..j + 22)
                    && shape(call, 0, LOAD_REGISTER)
                    && shape(call, 6, PUSH_REGISTER)
                    && shape(call, 7, PUSH_WORD)
                    && shape(call, 12, MOVE_IMMEDIATE)
                    && word(call, 13) == manager
                    && relative(call, 17, base + j as u32) == Some(target)
                {
                    era.push(word(call, 8).ok_or(Absence::Malformed)?);
                }
            }
            if !day.is_empty() && !era.is_empty() && (day.len() > 1 || era.len() > 1) {
                return Err(Absence::Ambiguous);
            }
            if day.len() == 1 && era.len() == 1 {
                candidates.push([word(body, 12).ok_or(Absence::Malformed)?, day[0], era[0]]);
            }
        }
    }
    let addresses = unique(candidates)?;
    Ok(ScriptCallbacks {
        hourly: [
            identifier(raw, addresses[0])?,
            identifier(raw, addresses[1])?,
            identifier(raw, addresses[2])?,
        ],
    })
}

// Whole-file identities select only the already-verified raw-family metadata.
// Unknown copies always use structural discovery; no short-region digest exists.
fn known_callbacks(raw: &RawPe<'_>) -> Option<Result<ScriptCallbacks>> {
    use super::schema::{CanonicalSpan, CanonicalVa, FileOffset, SourceSpan};
    use sha2::{Digest, Sha256};
    let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
    let older = hash == super::known::V13.sha256;
    if !older
        && format!("{:x}", Sha256::digest(raw.file_bytes()))
            != "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b"
    {
        return None;
    }
    let read = |address, len| -> Result<&[u8]> {
        if !older {
            return raw.at(UserVa(address), len).map_err(|_| Absence::Malformed);
        }
        let key = CanonicalSpan {
            start: CanonicalVa(address),
            len: len as u32,
        };
        let family = super::known::V13
            .families
            .iter()
            .find(|family| family.schema.span.contains(key))
            .ok_or(Absence::Missing)?;
        let source = SourceSpan {
            offset: FileOffset(
                family.source.offset.0 + (address - family.schema.span.start.0) as usize,
            ),
            len,
        };
        raw.file_at(source).map_err(|_| Absence::Malformed)
    };
    let callbacks = || {
        let mut names = Vec::new();
        for at in [0x5414fc, 0x5414f0, 0x5414e4] {
            // Read only through the first terminator, avoiding adjacent content.
            let mut bytes = Vec::new();
            for i in 0..32 {
                let byte = read(at + i, 1)?[0];
                if byte == 0 {
                    break;
                }
                bytes.push(byte);
            }
            if bytes.is_empty()
                || bytes.len() == 32
                || !bytes
                    .iter()
                    .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                return Err(Absence::Malformed);
            }
            names.push(String::from_utf8(bytes).map_err(|_| Absence::Malformed)?);
        }
        Ok(ScriptCallbacks {
            hourly: names.try_into().map_err(|_| Absence::Malformed)?,
        })
    };
    Some(callbacks())
}

pub(crate) fn register(
    image: &PeImage<'_>,
    builder: &mut crate::game_data::StoreBuilder,
) -> std::result::Result<(), String> {
    use crate::game_data::{GameItem, ItemKey, Requirement, SourceId};
    fn add<T: GameItem>(
        builder: &mut crate::game_data::StoreBuilder,
        key: ItemKey<T>,
        feature: &'static str,
        result: Result<T>,
    ) -> std::result::Result<(), String> {
        builder.declare(
            key,
            SourceId(0),
            0,
            vec![Requirement::Optional(feature)],
            vec![],
        )?;
        match result {
            Ok(value) => builder.insert(key, value, false),
            Err(reason) => builder.unavailable(key, reason),
        }
    }
    let raw = image.raw();
    let callbacks = match known_callbacks(raw) {
        Some(callbacks) => callbacks.or_else(|_| script_callbacks(raw)),
        None => script_callbacks(raw),
    };
    add(
        builder,
        OFFER_VALUATION,
        "AI offer valuation",
        Ok(gameplay_values::ai::OFFER_VALUATION),
    )?;
    add(
        builder,
        NEIGHBOR_PARAMETERS,
        "AI neighbor selection",
        Ok(gameplay_values::ai::NEIGHBOR_PARAMETERS),
    )?;
    add(
        builder,
        SCRIPT_CALLBACKS,
        "Hourly script callbacks",
        callbacks,
    )?;
    let valuation = "AI property valuation";
    add(
        builder,
        VALUATION_CLASSES,
        valuation,
        Ok(gameplay_values::ai::VALUATION_CLASSES),
    )?;
    add(
        builder,
        VALUATION_LIMITS,
        valuation,
        Ok(gameplay_values::ai::VALUATION_LIMITS),
    )?;
    add(
        builder,
        VALUATION_SCORES,
        valuation,
        Ok(gameplay_values::ai::VALUATION_SCORES),
    )?;
    let candidates = "AI candidate selection";
    add(
        builder,
        TARGET_PARAMETERS,
        candidates,
        Ok(gameplay_values::ai::TARGET_PARAMETERS),
    )?;
    add(
        builder,
        CANDIDATE_PARAMETERS,
        candidates,
        Ok(gameplay_values::ai::CANDIDATE_PARAMETERS),
    )?;
    add(
        builder,
        STRATEGY_TEMPLATES,
        "AI strategy stages",
        scoring::templates(raw),
    )?;
    use crate::game_data::world::*;
    let reason = |error: String| {
        if error.contains("ambiguous") {
            Absence::Ambiguous
        } else {
            Absence::Missing
        }
    };
    // Category extraction belongs to the shared world registration. Group
    // queries also need the sentinel predicate used by utility classification.
    let membership = super::world::category_catalog(raw)
        .map_err(reason)
        .and_then(|catalog| {
            if catalog.sentinel_is_utility.is_none() {
                Err(Absence::Missing)
            } else {
                super::world::group_membership(raw).map_err(reason)
            }
        });
    builder.declare(
        GROUP_MEMBERSHIP,
        SourceId(0),
        0,
        vec![Requirement::Optional("AI group queries")],
        vec![CATEGORY_CATALOG.id()],
    )?;
    match membership {
        Ok(product) => builder.insert(GROUP_MEMBERSHIP, product, false)?,
        Err(reason) => builder.unavailable(GROUP_MEMBERSHIP, reason)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests;
