//! Authored instruction encoder for moved category-admission fixtures.
use crate::executable::raw_pe::RawPe;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
/// Append an executable section of `len` bytes (a multiple of 512) and
/// return its file offset and virtual address.
fn append_code(bytes: &mut Vec<u8>, len: usize) -> (usize, u32) {
    let raw = RawPe::parse(bytes).unwrap();
    let base = raw.base().0;
    let rva = raw
        .sections()
        .iter()
        .map(|s| s.rva + s.mapped_len() as u32)
        .max()
        .unwrap()
        .next_multiple_of(4096);
    let count = raw.sections().len();
    let first = raw.sections().iter().map(|s| s.raw.offset.0).min().unwrap();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let entry = pe + 24 + optional + count * 40;
    assert!(entry + 40 <= first);
    let code = bytes.len().next_multiple_of(512);
    bytes.resize(code + len, 0);
    bytes[pe + 6..pe + 8].copy_from_slice(&((count + 1) as u16).to_le_bytes());
    bytes[entry..entry + 40].fill(0);
    for (field, value) in [
        (8, len as u32),
        (12, rva),
        (16, len as u32),
        (20, code as u32),
        (36, 0x60000020),
    ] {
        put(bytes, entry + field, value);
    }
    (code, base + rva)
}
/// Append invented card-effect and portrait sites with their referents.
/// `shift` moves every site and value; the registers, stack and field
/// displacements and branch targets are authored.
pub fn seed_card_effects(
    bytes: &mut Vec<u8>,
    values: &super::EffectParameters,
    portraits: &super::NoticePortraits,
    shift: usize,
) -> CardEffectSites {
    assert!(shift < 0x40);
    let (code, address) = append_code(bytes, 0x800);
    let c = &mut bytes[code..code + 0x800];
    let data = |at: usize| address + (0x500 + shift + at) as u32;
    let sites = CardEffectSites {
        lowest: code + shift,
        highest: code + 0x80 + shift,
        buyout: code + 0x100 + shift,
        counts: [code + 0x180 + shift, code + 0x1c0 + shift],
        counters: [code + 0x200 + shift, code + 0x260 + shift],
        portrait: code + 0x2c0 + shift,
        values: code + 0x500 + shift,
    };
    let at = |offset: usize| offset - code;
    fn emit(c: &mut [u8], at: &mut usize, instruction: &[u8], operand: Option<u32>) {
        c[*at..*at + instruction.len()].copy_from_slice(instruction);
        *at += instruction.len();
        if let Some(operand) = operand {
            put(c, *at, operand);
            *at += 4;
        }
    }
    for (site, referent, branch) in [(sites.lowest, 0, 0x74), (sites.highest, 4, 0x75)] {
        let i = &mut at(site);
        emit(c, i, &[0xd9, 0x05], Some(data(referent)));
        emit(c, i, &[0x85, 0xc9], None);
        emit(c, i, &[0x7e, 0x21], None);
        emit(c, i, &[0xbe], Some(0x4100));
        emit(c, i, &[0x8b, 0xf9], None);
        emit(c, i, &[0x8b, 0x06], None);
        emit(c, i, &[0x8a, 0x58, 0x24], None);
        emit(c, i, &[0x84, 0xdb], None);
        emit(c, i, &[0x74, 0x11], None);
        emit(c, i, &[0xd9, 0x40, 0x18], None);
        emit(c, i, &[0xd8, 0xd9], None);
        emit(c, i, &[0xdf, 0xe0], None);
        emit(c, i, &[0xf6, 0xc4, 0x21], None);
        emit(c, i, &[branch, 0x09], None);
        emit(c, i, &[0xdd, 0xd8], None);
        emit(c, i, &[0xd9, 0x40, 0x18], None);
        emit(c, i, &[0x8b, 0xe8], None);
        emit(c, i, &[0x83, 0xc6, 0x04], None);
        emit(c, i, &[0x4f], None);
        emit(c, i, &[0x75, 0xe0], None);
        emit(c, i, &[0x3b, 0xee], None);
        emit(c, i, &[0xdd, 0xd8], None);
        emit(c, i, &[0x0f, 0x85], Some(0x231));
    }
    let i = &mut at(sites.buyout);
    emit(c, i, &[0xdc, 0x0d], Some(data(8)));
    emit(c, i, &[0x85, 0xf6], None);
    emit(c, i, &[0xd9, 0x5c, 0x24, 0x2c], None);
    emit(c, i, &[0x74, 0x13], None);
    emit(c, i, &[0x8b, 0x44, 0x24, 0x2c], None);
    emit(c, i, &[0x6a, 0x21], None);
    emit(c, i, &[0x50], None);
    emit(c, i, &[0x8b, 0xce], None);
    emit(c, i, &[0xe8], Some(0x1357));
    emit(c, i, &[0xd9, 0x44, 0x24, 0x2c], None);
    emit(c, i, &[0x6a, 0x05], None);
    emit(c, i, &[0x52], None);
    emit(c, i, &[0xd9, 0xe0], None);
    emit(c, i, &[0xd9, 0x1c, 0x24], None);
    for (site, counter) in sites.counts.into_iter().zip(sites.counters) {
        let i = &mut at(site);
        emit(c, i, &[0x52], None);
        let displacement = (at(counter) as u32).wrapping_sub(*i as u32 + 5);
        emit(c, i, &[0xe8], Some(displacement));
        emit(c, i, &[0x83, 0xc4, 0x04], None);
        emit(c, i, &[0x89, 0x44, 0x24, 0x20], None);
        emit(c, i, &[0x85, 0xc0], None);
        emit(c, i, &[0x0f, 0x84], Some(0x345));
        emit(c, i, &[0xdb, 0x44, 0x24, 0x20], None);
        emit(c, i, &[0x6a, 0x31], None);
        emit(c, i, &[0xe9], Some(0x456));
    }
    for (counter, list) in sites.counters.into_iter().zip([0x10, 0x20]) {
        let i = &mut at(counter);
        emit(c, i, &[0x8b, 0x54, 0x24, 0x04], None);
        emit(c, i, &[0x53], None);
        emit(c, i, &[0x55], None);
        emit(c, i, &[0x33, 0xdb], None);
        emit(c, i, &[0x8d, 0x6a, 0x01], None);
        emit(c, i, &[0xbe], Some(data(list + 12)));
        emit(c, i, &[0x8b, 0x16], None);
        emit(c, i, &[0x8d, 0x3c, 0x52], None);
        emit(c, i, &[0xc1, 0xe7, 0x03], None);
        emit(c, i, &[0x2b, 0xfa], None);
        emit(c, i, &[0x0f, 0xbe, 0x0c, 0xbd], Some(0x00a1_0000));
        emit(c, i, &[0x3b, 0xcd], None);
        emit(c, i, &[0x75, 0x01], None);
        emit(c, i, &[0x43], None);
        emit(c, i, &[0x8b, 0xce], None);
        emit(c, i, &[0x83, 0xee, 0x04], None);
        emit(c, i, &[0x81, 0xf9], Some(data(list)));
        emit(c, i, &[0x75, 0xe0], None);
        emit(c, i, &[0xc3], None);
    }
    let i = &mut at(sites.portrait);
    emit(c, i, &[0x8b, 0x85], Some(0x2a4));
    emit(c, i, &[0x8d, 0x0c, 0x89], None);
    emit(c, i, &[0x8b, 0x14, 0xcd], Some(data(0x40)));
    emit(c, i, &[0x52], None);
    emit(c, i, &[0x8b, 0x0d], Some(0x00b2_0000));
    emit(c, i, &[0xe8], Some(0x567));
    emit(c, i, &[0x8b, 0x0d], Some(0x00b2_0000));
    emit(c, i, &[0x6a, 0x01], None);
    emit(c, i, &[0x68], Some(0x77));
    emit(c, i, &[0x6a, 0x02], None);
    emit(c, i, &[0xe8], Some(0x678));

    let v = at(sites.values);
    put(c, v, values.lowest_cash_start.to_bits());
    put(c, v + 4, values.highest_cash_start.to_bits());
    c[v + 8..v + 16].copy_from_slice(&values.buyout_factor.to_le_bytes());
    for (list, ids) in [
        (0x10, values.transport_categories),
        (0x20, values.utility_categories),
    ] {
        // The counter walks from the head down, so the first id sits last.
        for (index, id) in ids.into_iter().enumerate() {
            put(c, v + list + 12 - index * 4, id);
        }
    }
    for (index, texture) in portraits.textures.into_iter().enumerate() {
        put(c, v + 0x40 + index * 40, texture);
    }
    sites
}

/// File offsets of the sites [`seed_card_effects`] wrote.
pub struct CardEffectSites {
    pub lowest: usize,
    pub highest: usize,
    pub buyout: usize,
    pub counts: [usize; 2],
    pub counters: [usize; 2],
    pub portrait: usize,
    pub values: usize,
}
