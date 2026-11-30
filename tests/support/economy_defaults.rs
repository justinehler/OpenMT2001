/// Add invented property names and source relationships to old blank fixtures.
/// Existing numeric table cells retain the values the test authored.
pub fn complete_defaults(bytes: &mut Vec<u8>) {
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let table = pe + 24 + optional;
    let base = u32::from_le_bytes(bytes[pe + 52..pe + 56].try_into().unwrap());
    let rva = u32::from_le_bytes(bytes[table + 12..table + 16].try_into().unwrap());
    let raw = u32::from_le_bytes(bytes[table + 20..table + 24].try_into().unwrap());
    let start = (0x5365d0 - base - rva + raw) as usize;
    for (row, name) in [b"FIR".as_slice(), b"ELM", b"ASH"].into_iter().enumerate() {
        let at = start + row * 46;
        bytes[at..at + 32].fill(0);
        bytes[at..at + name.len()].copy_from_slice(name);
    }
    // Authored semantic row identities let the shared label extractor locate
    // these otherwise blank catalogues without assuming a native address.
    for (address, count, stride) in [(0x53a960u32, 45, 116), (0x53be98, 32, 28)] {
        let table = (address - base - rva + raw) as usize;
        for row in 0..count {
            bytes[table + row * stride..table + row * stride + 4]
                .copy_from_slice(&(row as u32).to_le_bytes());
        }
    }
    append(bytes, true, true);
}
