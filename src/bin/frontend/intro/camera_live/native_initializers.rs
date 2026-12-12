//! Finite native first writers. These functions never execute original code.
//! Operations named *_scalars project exactly consumed scalar stores; the
//! text/resource owner required by an enclosing constructor remains separate.
use super::process_image::Cells;
pub fn node43e700(c: &mut Cells, p: u32) -> Result<(), String> {
    for o in [4, 8, 12, 16, 0x20, 0x28, 0x2c, 0x30, 0x34] {
        c.set_word(p + o, 0)?;
    }
    c.set_word(p + 0x14, 0x3f000000)?;
    c.set_word(p + 0x18, 1)?;
    c.set_byte(p + 0x1c, 1)?;
    c.set_byte(p + 0x1d, 0)?;
    c.set_byte(p + 0x38, 0)?;
    c.write(p + 0x39, &[0; 255])?;
    c.set_word(p, 0x52597c)
    // +24, padding1e/1f deliberately untouched, not zeroed heap state.
}
///401000 entire containing function has no callees. Static object560820 is
///allocated by the PE loader;+24/report is not initialized by this constructor.
pub fn property401000(c: &mut Cells, p: u32) -> Result<(), String> {
    for o in [0, 4, 0x14, 0x18] {
        c.set_word(p + o, u32::MAX)?;
    }
    for o in [0x20, 0x28, 0x70] {
        c.set_word(p + o, 0)?;
    }
    for o in [0xc0, 0x1c, 0x11, 0x12] {
        c.set_byte(p + o, 0)?;
    }
    for start in [0x4c, 0x94] {
        for i in 0..6 {
            c.set_word(p + start + i * 4, 0)?;
        }
    }
    Ok(())
}
#[cfg(test)]
pub fn panel43b380_scalars(c: &mut Cells, p: u32) -> Result<(), String> {
    panel43b380_prefix(c, p)?;
    panel43b380_suffix(c, p)
}
/// Common containing constructor calls caption440160 BETWEEN these halves.
pub fn panel43b380_prefix(c: &mut Cells, p: u32) -> Result<(), String> {
    node43e700(c, p)?;
    for start in [0x13c, 0x150, 0x164] {
        for i in 0..4 {
            c.set_word(p + start + i * 4, 0)?;
        }
        c.set_word(p + start + 16, 0x3f000000)?;
    }
    Ok(())
}
pub fn panel43b380_suffix(c: &mut Cells, p: u32) -> Result<(), String> {
    //440160 caption at+188 must already have completed for a full constructor.
    c.set_word(p, 0x52553c)?;
    for o in [
        0x345, 0x344, 0x349, 0x346, 0x34c, 0x34e, 0x34d, 0x347, 0x184,
    ] {
        c.set_byte(p + o, 0)?;
    }
    c.set_byte(p + 0x348, 1)?;
    c.set_word(p + 0x350, 2)?;
    for o in [
        0x384, 0x380, 0x354, 0x17c, 0x180, 0x36c, 0x368, 0x364, 0x138,
    ] {
        c.set_word(p + o, 0)?;
    }
    Ok(())
}
///Actual F layout43d010 writes click-enabled+15e0=0. UpperF's source finding:
///43d130 hover prelude is gated by inherited node+1d, NOT this byte.
pub fn navigator43d010_scalar(c: &mut Cells, p: u32) -> Result<(), String> {
    c.set_byte(p + 0x15e0, 0)
}

///409dd0 only clears the first eight words and parent+20. State+24,
///list+28 and tail+2c..37 retain their genuine static preimage until layout.
pub fn five409dd0(c: &mut Cells, p: u32) -> Result<(), String> {
    c.set_word(p + 0x20, 0)?;
    for o in (0..0x20).step_by(4) {
        c.set_word(p + o, 0)?;
    }
    Ok(())
}
///409f00 is solely this store; no list, Text, row or selector reset.
#[cfg(test)]
pub fn five409f00(c: &mut Cells, p: u32) -> Result<(), String> {
    c.set_word(p + 0x24, 0)
}
