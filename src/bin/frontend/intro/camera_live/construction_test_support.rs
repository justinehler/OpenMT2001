//! Test oracle: reads the supplied 1.4 executable at its own positions, so
//! construction results are checked independently of the named items.
use openmt2001::pe::PeImage;

pub(super) fn word(pe: &PeImage<'_>, at: u32) -> Result<u32, String> {
    Ok(u32::from_le_bytes(pe.at(at, 4)?.try_into().unwrap()))
}
pub(super) fn float(pe: &PeImage<'_>, at: u32) -> Result<f32, String> {
    word(pe, at).map(f32::from_bits)
}
pub(super) fn ntbs(pe: &PeImage<'_>, at: u32) -> Result<Vec<u8>, String> {
    let bytes = pe.at(at, 256)?;
    let length = bytes
        .iter()
        .position(|&byte| byte == 0)
        .ok_or("unterminated test literal")?;
    Ok(bytes[..length].to_vec())
}
