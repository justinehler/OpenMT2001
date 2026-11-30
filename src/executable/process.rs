//! Typed process loader preimages, separate from native section addresses.
//! Constructors remain engine-owned; this module never executes the user's code.
use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use super::{raw_pe::RawPe, schema::UserVa};
use crate::process_image::Cells;

mod construction;
mod contexts;
mod font_paths;
mod font_selector;
mod front_effects;
mod front_end;
mod interface;
mod property_reset;
mod warnings;

/// Canonical keys describe fields, not offsets from a relocated section base.
/// The ordinary constructors at 0x4b9140, 0x4c2b60 and 0x4bab70 supersede
/// some of these preimages. Located fields are checked against the loader;
/// unresolved startup fields use the same zero-initialization contract.
pub const ROOTS: &[(u32, u32)] = &[
    (0x8b23b9, 1),
    (0x8b23c5, 1),
    (0x8b23bc, 1),
    (0x8fca96, 1),
    (0x8fca98, 1),
    (0x93bbb9, 1),
    (0x920888, 1),
    (0x920889, 1),
    (0x92088a, 1),
    (0x920890, 1),
    (0x93442c, 1),
    (0x8b26cc, 4),
    (0x822d38, 4),
    (0x8fcaa4, 4),
    (0x8fcaa8, 4),
    (0x8af23a, 2),
    (0x8b23ba, 2),
    (0x8b22d0, 9),
    (0x8af401, 1),
    (0x8b2374, 1),
    (0x8b22dd, 1),
    (0x93c5c0, 594),
];

const WINDOW: usize = 192;
const PREFIX: u32 = 64;
const EXECUTE: u32 = 0x2000_0000;
const WRITE: u32 = 0x8000_0000;
// Bound scanning even for malicious images containing millions of relocations.
const MAX_REFERENCES: usize = 200_000;

struct KnownCode {
    start: u32,
    len: usize,
    digest: [u8; 32],
    fields: [u32; 22],
}

struct Anchor {
    root: usize,
    operand: u32,
    // An interior field can be addressed through its containing object. The
    // audio wrapper at 0x4ad610/0x4ad640 uses owner + 0x179, not a global byte.
    adjust: i32,
    digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessBinding {
    pub canonical: u32,
    pub native: UserVa,
    pub len: u32,
}

/// Only declared startup fields are materialized at canonical keys. This is
/// deliberately not a canonical copy of an older build's entire .data section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSchema {
    bindings: Vec<ProcessBinding>,
}

impl ProcessSchema {
    pub fn discover(raw: &RawPe<'_>) -> Result<Self, String> {
        if let Some(schema) = known_layout(raw, contexts::KNOWN_CODE)? {
            return Ok(schema);
        }
        Self::discover_references(raw)
    }

    /// Strict structural discovery without the known-code shortcut. Diagnostic
    /// callers can distinguish missing reference evidence from a resolved schema;
    /// production startup uses `startup_loader` to degrade unresolved fields.
    pub fn discover_references(raw: &RawPe<'_>) -> Result<Self, String> {
        if raw.relocations().is_empty() {
            return Err("executable process startup unavailable: no base relocations or recognized code layout".into());
        }
        discover(raw, contexts::ANCHORS)
    }

    /// Explicit bindings are useful to additional typed process decoders. Their
    /// extents are always revalidated against this supplied image at the boundary.
    pub fn from_bindings(raw: &RawPe<'_>, bindings: Vec<ProcessBinding>) -> Result<Self, String> {
        let schema = Self { bindings };
        let mut canonical = BTreeSet::new();
        for binding in &schema.bindings {
            if binding.len == 0 || !canonical.insert(binding.canonical) {
                return Err("invalid or duplicate process schema field".into());
            }
            if !writable(raw, binding.native, binding.len) {
                return Err(format!(
                    "process field {:08x} is outside writable loader storage",
                    binding.canonical
                ));
            }
        }
        // A schema is invertible: distinct logical fields cannot alias a native
        // byte or a canonical byte, even when the loader values happen to agree.
        for (index, binding) in schema.bindings.iter().enumerate() {
            for other in &schema.bindings[..index] {
                if overlaps(binding.native.0, binding.len, other.native.0, other.len)
                    || overlaps(binding.canonical, binding.len, other.canonical, other.len)
                {
                    return Err("ambiguous process schema fields".into());
                }
            }
        }
        Ok(schema)
    }

    pub fn bindings(&self) -> &[ProcessBinding] {
        &self.bindings
    }

    pub fn loader_cells(&self, raw: &RawPe<'_>) -> Result<Cells, String> {
        // Revalidate because a caller may have retained a schema from another file.
        Self::from_bindings(raw, self.bindings.clone())?;
        Cells::from_process_schema(raw, &self.bindings)
    }

    pub fn products(&self, raw: &RawPe<'_>) -> Result<LoaderProducts, String> {
        LoaderProducts::read(&self.loader_cells(raw)?)
    }
}

pub use crate::game_data::process::{FrontendLoader, LoaderProducts};

impl LoaderProducts {
    pub(crate) fn read(cells: &Cells) -> Result<Self, String> {
        for &(address, len) in ROOTS {
            if cells
                .read(address, len as usize)?
                .iter()
                .any(|&byte| byte != 0)
            {
                return Err(format!("unexpected process loader preimage {address:08x}"));
            }
        }
        Ok(Self {
            alternative: cells.byte(0x8fca96)?,
            media: cells.byte(0x8fca98)?,
            count: cells.word(0x822d38)?,
            quit: cells.byte(0x93442c)?,
            activity: [cells.word(0x8fcaa4)?, cells.word(0x8fcaa8)?],
            frontend: FrontendLoader {
                pause: cells
                    .read(0x8b22d0, 9)?
                    .try_into()
                    .map_err(|_| "pause loader size")?,
                disable_music: cells.byte(0x8af23b)?,
                suspended: cells.byte(0x8af401)?,
            },
        })
    }
}

/// A digest covers an entire initialized executable section (well over 64
/// bytes), never a scalar or a short object. Matching code pins its absolute
/// field references even when a distributor removes the relocation directory.
/// File headers and .reloc contents do not participate in this shortcut.
fn known_layout(raw: &RawPe<'_>, layouts: &[KnownCode]) -> Result<Option<ProcessSchema>, String> {
    for section in raw
        .sections()
        .iter()
        .filter(|section| section.characteristics & EXECUTE != 0)
    {
        for layout in layouts {
            if layout.len < 64
                || section.raw.len != layout.len
                || raw.base().0.checked_add(section.rva) != Some(layout.start)
            {
                continue;
            }
            let hash: [u8; 32] = Sha256::digest(raw.file_at(section.raw)?).into();
            if hash != layout.digest {
                continue;
            }
            let bindings = ROOTS
                .iter()
                .zip(layout.fields)
                .map(|(&(canonical, len), native)| ProcessBinding {
                    canonical,
                    native: UserVa(native),
                    len,
                })
                .collect();
            return ProcessSchema::from_bindings(raw, bindings).map(Some);
        }
    }
    Ok(None)
}

/// The supported startup preimages are all zero-initialized loader storage.
/// Missing reference evidence can therefore degrade without changing the
/// constructors. Located fields are still read and must satisfy that contract.
pub fn startup_loader(raw: &RawPe<'_>) -> Result<LoaderProducts, String> {
    startup_loader_status(raw).map(|(products, _)| products)
}

pub(crate) fn startup_loader_status(raw: &RawPe<'_>) -> Result<(LoaderProducts, bool), String> {
    startup_loader_with_status(raw, contexts::KNOWN_CODE, contexts::ANCHORS)
}

#[cfg(test)]
fn startup_loader_with(
    raw: &RawPe<'_>,
    layouts: &[KnownCode],
    anchors: &[Anchor],
) -> Result<LoaderProducts, String> {
    startup_loader_with_status(raw, layouts, anchors).map(|(products, _)| products)
}

fn startup_loader_with_status(
    raw: &RawPe<'_>,
    layouts: &[KnownCode],
    anchors: &[Anchor],
) -> Result<(LoaderProducts, bool), String> {
    if let Ok(Some(schema)) = known_layout(raw, layouts) {
        return schema.products(raw).map(|products| (products, false));
    }
    let candidates = reference_candidates(raw, ROOTS, anchors).unwrap_or_default();
    let mut cells = Cells::zeroed_loader(ROOTS)?;
    let mut found = Vec::new();
    for (&(canonical, len), candidates) in ROOTS.iter().zip(&candidates) {
        if candidates.len() != 1 {
            continue;
        }
        if let Some(&native) = candidates.first() {
            let binding = ProcessBinding {
                canonical,
                native: UserVa(native),
                len,
            };
            let source = Cells::from_process_schema(raw, std::slice::from_ref(&binding))?;
            let bytes = source.read(canonical, len as usize)?;
            if bytes.iter().any(|&byte| byte != 0) {
                return Err(format!(
                    "unexpected process loader preimage {canonical:08x}"
                ));
            }
            cells.write(canonical, bytes)?;
            found.push(binding);
        }
    }
    let aliases = found.iter().enumerate().any(|(index, binding)| {
        found[..index]
            .iter()
            .any(|other| overlaps(binding.native.0, binding.len, other.native.0, other.len))
    });
    if found.len() != ROOTS.len() || aliases {
        crate::content_notice::once(
            crate::content_notice::Feature::ProcessStartup,
            "Executable startup fields could not all be located; continuing with zero-initialized process loader storage.",
        );
    }
    LoaderProducts::read(&cells).map(|products| (products, found.len() != ROOTS.len() || aliases))
}

/// Register coherent startup products in the shared store. The fallback is
/// the existing loader-zero contract, recorded as derived rather than resolved.
pub(crate) fn extract_named(
    image: &crate::pe::PeImage<'_>,
    builder: &mut crate::game_data::StoreBuilder,
) -> Result<(), String> {
    use crate::game_data::{
        Absence, Requirement, SourceId,
        process::{FONT_SELECTOR, STARTUP},
    };
    builder.declare(
        STARTUP,
        SourceId(0),
        0,
        vec![Requirement::Optional("Process startup")],
        vec![],
    )?;
    match startup_loader_status(image.raw()) {
        Ok((value, derived)) => builder.insert(STARTUP, value, derived)?,
        Err(_) => builder.unavailable(STARTUP, Absence::Malformed)?,
    }
    builder.declare(
        FONT_SELECTOR,
        SourceId(0),
        0,
        vec![Requirement::Optional("Font selector")],
        vec![],
    )?;
    match font_selector::extract(image.raw()) {
        Ok(value) => builder.insert(FONT_SELECTOR, value, false)?,
        Err(reason) => builder.unavailable(FONT_SELECTOR, reason)?,
    }
    font_paths::extract_named(image.raw(), builder)?;
    interface::extract_named(image.raw(), builder)?;
    front_effects::extract_named(image.raw(), builder)?;
    crate::executable::model_references::extract_scaffolds(image.raw(), builder)?;
    construction::extract_named(image, builder)?;
    property_reset::extract_named(image.raw(), builder)?;
    front_end::extract_named(image, builder)?;
    warnings::extract_named(image.raw(), builder)?;
    Ok(())
}

fn reference_candidates(
    raw: &RawPe<'_>,
    fields: &[(u32, u32)],
    anchors: &[Anchor],
) -> Result<Vec<BTreeSet<u32>>, String> {
    reference_fields(
        raw,
        fields,
        anchors,
        Storage::Writable,
        Evidence::Corroborate,
    )
}

#[derive(Clone, Copy)]
enum Storage {
    Writable,
    Text,
}
#[derive(Clone, Copy)]
enum Evidence {
    Corroborate,
    Alternatives,
}

fn reference_fields(
    raw: &RawPe<'_>,
    fields: &[(u32, u32)],
    anchors: &[Anchor],
    storage: Storage,
    evidence: Evidence,
) -> Result<Vec<BTreeSet<u32>>, String> {
    if raw.relocations().len() > MAX_REFERENCES {
        return Err("process discovery exceeds relocation work bound".into());
    }
    let mut references: Vec<_> = raw.relocations().iter().map(|r| r.address.0).collect();
    references.sort_unstable();
    references.dedup();
    let mut by_digest: BTreeMap<[u8; 32], Vec<u32>> = BTreeMap::new();
    for &operand in &references {
        if let Some(hash) = context(raw, &references, operand) {
            by_digest.entry(hash).or_default().push(operand);
        }
    }
    let mut results = Vec::with_capacity(fields.len());
    for (root, &(_, len)) in fields.iter().enumerate() {
        let mut candidates: Option<BTreeSet<u32>> = None;
        for anchor in anchors.iter().filter(|anchor| anchor.root == root) {
            // Known addresses merely prioritize a validated candidate; all
            // matches still participate so a duplicate cannot hide ambiguity.
            let mut operands = by_digest.get(&anchor.digest).cloned().unwrap_or_default();
            operands.sort_by_key(|&operand| operand != anchor.operand);
            let mut matches = BTreeSet::new();
            for operand in operands {
                let bytes = raw.at(UserVa(operand), 4)?;
                let target = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if let Some(target) = target.checked_add_signed(anchor.adjust)
                    && match storage {
                        Storage::Writable => writable(raw, UserVa(target), len),
                        Storage::Text => raw.sections().iter().any(|section| {
                            section.characteristics & EXECUTE == 0
                                && target
                                    .checked_sub(raw.base().0)
                                    .and_then(|rva| rva.checked_sub(section.rva))
                                    .is_some_and(|offset| {
                                        u64::from(offset) + u64::from(len) <= section.raw.len as u64
                                    })
                        }),
                    }
                {
                    matches.insert(target);
                }
            }
            candidates = Some(match candidates {
                None => matches,
                Some(previous) => match evidence {
                    Evidence::Corroborate => previous.intersection(&matches).copied().collect(),
                    Evidence::Alternatives => previous.union(&matches).copied().collect(),
                },
            });
        }
        results.push(candidates.unwrap_or_default());
    }
    Ok(results)
}

fn discover(raw: &RawPe<'_>, anchors: &[Anchor]) -> Result<ProcessSchema, String> {
    let fields = reference_candidates(raw, ROOTS, anchors)?;
    let mut bindings = Vec::with_capacity(ROOTS.len());
    for (&(canonical, len), candidates) in ROOTS.iter().zip(fields) {
        if candidates.len() != 1 {
            let reason = if candidates.is_empty() {
                "missing"
            } else {
                "ambiguous"
            };
            return Err(format!(
                "{reason} executable process startup field {canonical:08x}"
            ));
        }
        if let Some(native) = candidates.first() {
            bindings.push(ProcessBinding {
                canonical,
                native: UserVa(*native),
                len,
            });
        }
    }
    ProcessSchema::from_bindings(raw, bindings)
}

fn writable(raw: &RawPe<'_>, address: UserVa, len: u32) -> bool {
    raw.sections().iter().any(|section| {
        section.characteristics & WRITE != 0
            && address
                .0
                .checked_sub(raw.base().0)
                .and_then(|rva| rva.checked_sub(section.rva))
                .is_some_and(|offset| u64::from(offset) + u64::from(len) <= section.mapped_len())
    })
}

fn overlaps(start: u32, len: u32, other: u32, other_len: u32) -> bool {
    u64::from(start) < u64::from(other) + u64::from(other_len)
        && u64::from(other) < u64::from(start) + u64::from(len)
}

/// Hash a long context and its mask together. These masks are deliberately
/// conservative byte-pattern masks, not an instruction decoder: they may hide
/// extra bytes but cannot manufacture a match without the remaining context.
/// Both the mask and at least 64 unmasked, non-padding bytes must agree. The
/// referent is checked as a typed writable field; no integer sweep rewrites it.
fn context(raw: &RawPe<'_>, references: &[u32], operand: u32) -> Option<[u8; 32]> {
    let start = operand.checked_sub(PREFIX)?;
    let end = start.checked_add(WINDOW as u32)?;
    if !raw.sections().iter().any(|section| {
        section.characteristics & EXECUTE != 0
            && start
                .checked_sub(raw.base().0)
                .and_then(|rva| rva.checked_sub(section.rva))
                .is_some_and(|offset| u64::from(offset) + WINDOW as u64 <= section.raw.len as u64)
    }) {
        return None;
    }
    let mut bytes: [u8; WINDOW] = raw.at(UserVa(start), WINDOW).ok()?.try_into().ok()?;
    let mut mask = [0u8; WINDOW];
    let first = references.partition_point(|&address| u64::from(address) + 4 <= u64::from(start));
    for &address in &references[first..] {
        if address >= end {
            break;
        }
        let from = address.saturating_sub(start) as usize;
        let to = (u64::from(address) + 4 - u64::from(start)).min(WINDOW as u64) as usize;
        bytes[from..to].fill(0);
        mask[from..to].fill(1);
    }
    let mut i = 0;
    while i < WINDOW {
        let mut count = match bytes[i] {
            0xe8 | 0xe9 => 4,
            0xeb | 0x70..=0x7f => 1,
            _ => 0,
        };
        if bytes[i] == 0x0f && i + 1 < WINDOW && (0x80..=0x8f).contains(&bytes[i + 1]) {
            i += 1;
            count = 4;
        }
        if count != 0 {
            let end = (i + 1 + count).min(WINDOW);
            bytes[i + 1..end].fill(0);
            mask[i + 1..end].fill(2);
            i += count;
        }
        i += 1;
    }
    // Conservatively exclude common alignment-fill values even when one could
    // also be an instruction or operand. Padding cannot extend the effective
    // context used to satisfy the minimum length.
    if bytes
        .iter()
        .zip(&mask)
        .filter(|&(byte, masked)| *masked == 0 && !matches!(*byte, 0x00 | 0x90 | 0xcc))
        .count()
        < 64
    {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.update(mask);
    Some(hash.finalize().into())
}

#[cfg(test)]
mod tests;
