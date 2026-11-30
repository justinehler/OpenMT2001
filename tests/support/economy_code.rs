// Invented instruction relationships for data-only test PEs. No source payload.
// Each encoder emits one instruction shape, with operands supplied separately.
pub fn append(bytes: &mut Vec<u8>, construction: bool, business: bool) {
    fn put(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn operand(code: &mut Vec<u8>, opcode: u8, operation: u8, address: u32) {
        code.extend([opcode, (operation << 3) | 5]);
        code.extend(address.to_le_bytes());
    }
    fn displacement(code: &mut Vec<u8>, opcode: u8, modrm: u8, sib: Option<u8>, offset: u8) {
        code.extend([opcode, modrm]);
        if let Some(sib) = sib {
            code.push(sib);
        }
        code.push(offset);
    }
    fn call(code: &mut Vec<u8>, relative: i32) {
        code.push(0xe8);
        code.extend(relative.to_le_bytes());
    }
    fn add_stride(code: &mut Vec<u8>, register: u8, stride: u8) {
        code.extend([0x83, 0xc0 | register]);
        code.push(stride);
    }
    let mut code = Vec::new();
    if construction {
        for (op, kind, address) in [
            (0xdc, 1, 0x525b08),
            (0xdc, 0, 0x525b00),
            (0xd8, 1, 0x52502c),
            (0xd8, 0, 0x525034),
            (0xd9, 0, 0x5251e8),
            (0xd9, 0, 0x525b10),
            (0xd9, 0, 0x525034),
        ] {
            operand(&mut code, op, kind, address);
        }
        for address in [0x5365f2u32, 0x5365f0] {
            code.extend([0x66, 0x8b, 0x86]);
            code.extend(address.to_le_bytes());
        }
        code.extend([0xd9, 0xfa]);
        operand(&mut code, 0xdc, 7, 0x525c40);
        operand(&mut code, 0xdc, 5, 0x525c40);
        operand(&mut code, 0xd9, 0, 0x525034);
        for (kind, address) in [
            (4, 0x525098),
            (4, 0x525098),
            (1, 0x5250a0),
            (1, 0x5250a0),
            (1, 0x52502c),
            (1, 0x5250a0),
            (1, 0x5250a0),
            (1, 0x52502c),
        ] {
            operand(&mut code, 0xd8, kind, address);
        }
    }
    if construction {
        operand(&mut code, 0xd9, 0, 0x525214);
        operand(&mut code, 0xd9, 0, 0x525084);
        for field in [0x1dcu32, 0x204] {
            code.extend([0xd9, 0x9e]);
            code.extend(field.to_le_bytes());
        }
        code.extend([0xd9, 0x87]);
        code.extend(0x53beacu32.to_le_bytes());
        code.extend([0xd8, 0x8f]);
        code.extend(0x53beb0u32.to_le_bytes());
        operand(&mut code, 0xdc, 0, 0x525c38);
        operand(&mut code, 0xd8, 1, 0x5250a0);
        call(&mut code, 0);
        operand(&mut code, 0xd8, 1, 0x52524c);
        call(&mut code, 0);
        operand(&mut code, 0xdc, 1, 0x5267e0);
        displacement(&mut code, 0xd9, 0x5c, Some(0x24), 0x18);
        displacement(&mut code, 0x8a, 0x56, None, 0x4c);
        operand(&mut code, 0xdb, 0, 0x541c7c);
        displacement(&mut code, 0xd8, 0x41, None, 4);
        displacement(&mut code, 0xd8, 0x5c, Some(0x24), 4);
        let random = code.len();
        operand(&mut code, 0xd8, 1, 0x52aef0);
        code.push(0xc3);
        code.extend([0x90; 64]);
        for (index, op, address) in [
            (0, 4, 0x52502c),
            (1, 1, 0x52508c),
            (2, 1, 0x525b60),
            (3, 0, 0x525b60),
            (4, 4, 0x52502c),
            (5, 1, 0x52508c),
        ] {
            if matches!(index, 0 | 2 | 4) {
                let relative = random as i32 - code.len() as i32 - 5;
                call(&mut code, relative);
            }
            operand(&mut code, 0xd8, op, address);
        }
        displacement(&mut code, 0xdb, 0x44, Some(0x24), 0x18);
        operand(&mut code, 0xd8, 1, 0x525210);
        code.extend([0xd9, 0xe0]); // Operand-free FCHS shape.
        add_stride(&mut code, 3, 20);
        add_stride(&mut code, 7, 12);
    }
    if business {
        for (opcode, address) in [
            (0x8b, 0x53a96cu32),
            (0x8a, 0x53a9bc),
            (0x8a, 0x53a9bd),
            (0x8b, 0x53a9d0),
        ] {
            code.extend([opcode, 0x90]);
            code.extend(address.to_le_bytes());
        }
    }
    // Authored report/valuation instruction relationships. Each immediate is
    // a source address, field offset, layout count, or arbitrary operand.
    code.extend([0x90; 32]);
    displacement(&mut code, 0xd9, 0x42, None, 0x20);
    operand(&mut code, 0xdc, 1, 0x5250e8);
    code.extend([0xde, 0xc1]);
    operand(&mut code, 0xd8, 1, 0x525c50);
    code.push(0xc3);
    code.extend([0x90; 32]);
    displacement(&mut code, 0xd9, 0x43, None, 4);
    operand(&mut code, 0xd8, 5, 0x525058);
    code.extend([0x52, 0x53]);
    for offset in [0x30, 0x34, 0x38] {
        displacement(&mut code, 0x89, 0x4c, Some(0x24), offset);
    }
    call(&mut code, 17);
    code.extend([0x90; 32]);
    operand(&mut code, 0xd9, 0, 0x525040);
    operand(&mut code, 0xd8, 1, 0x52502c);
    operand(&mut code, 0xd8, 0, 0x525034);
    displacement(&mut code, 0xd9, 0x5c, Some(0x24), 0x30);
    call(&mut code, 19);
    operand(&mut code, 0xd8, 1, 0x5250e0);
    displacement(&mut code, 0xd9, 0x5c, Some(0x24), 0x34);
    call(&mut code, 23);
    displacement(&mut code, 0xd9, 0x44, Some(0x24), 0x38);
    operand(&mut code, 0xd8, 1, 0x525af4);
    code.extend([0x90; 32]);
    for (kind, address) in [(0, 0x525020), (0, 0x525088), (4, 0x525084)] {
        operand(&mut code, 0xd8, kind, address);
        call(&mut code, 29);
    }
    displacement(&mut code, 0xd9, 0x44, Some(0x24), 0x30);
    operand(&mut code, 0xd8, 0, 0x525080);
    displacement(&mut code, 0xd9, 0x44, Some(0x24), 0x34);
    operand(&mut code, 0xd8, 4, 0x52507c);
    code.extend([0x90; 32]);
    displacement(&mut code, 0xd9, 0x44, Some(0x24), 0x38);
    operand(&mut code, 0xd8, 1, 0x525048);
    displacement(&mut code, 0xd9, 0x54, Some(0x24), 0x3c);
    displacement(&mut code, 0xd9, 0x42, None, 0x60);
    displacement(&mut code, 0xd8, 0x5a, None, 0x58);
    code.extend([0x90; 32]);
    let reset = code.len();
    code.resize(reset + 80, 0x90);
    code[reset] = 0xbf;
    put(&mut code, reset + 1, 0x53edb8);
    code[reset + 5..reset + 8].copy_from_slice(&[0x83, 0xc9, 0xe7]);
    code[reset + 8..reset + 10].copy_from_slice(&[0x33, 0xc0]);
    code[reset + 10..reset + 12].copy_from_slice(&[0xf2, 0xae]);
    for (offset, field, source) in [(34, 0x104, 0x53fa18), (52, 0x20c, 0x540570)] {
        code[reset + offset..reset + offset + 2].copy_from_slice(&[0x8d, 0xba]);
        put(&mut code, reset + offset + 2, field);
        code[reset + offset + 6] = 0xb9;
        put(&mut code, reset + offset + 7, 66);
        code[reset + offset + 11] = 0xbe;
        put(&mut code, reset + offset + 12, source);
        code[reset + offset + 16..reset + offset + 18].copy_from_slice(&[0xf3, 0xa5]);
    }
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(bytes[pe + 6..pe + 8].try_into().unwrap());
    let sections = pe + 24 + optional;
    // Preserve fixtures that already separate code from writable VM data.
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let rva = (0..usize::from(count))
        .map(|i| {
            let row = sections + i * 40;
            word(row + 12) + word(row + 8).max(word(row + 16))
        })
        .max()
        .unwrap()
        // Legacy fixtures enlarge their data section after this writer runs.
        // Retain their reserved code RVA while supporting additional sections.
        .max(0x200000)
        .next_multiple_of(0x1000);
    let table = sections + usize::from(count) * 40;
    let first_raw = (0..usize::from(count))
        .map(|i| word(sections + i * 40 + 20) as usize)
        .min()
        .unwrap();
    assert!(table + 40 <= first_raw);
    let raw = bytes.len();
    bytes[pe + 6..pe + 8].copy_from_slice(&(count + 1).to_le_bytes());
    put(bytes, table + 8, code.len() as u32);
    put(bytes, table + 12, rva);
    put(bytes, table + 16, code.len() as u32);
    put(bytes, table + 20, raw as u32);
    put(bytes, table + 36, 0x60000020);
    bytes.extend(code);
}
