//! Named requests for declared executable text fields. This is the replaceable
//! source seam: callers know semantic entries, never their executable addresses.
use crate::pe::PeImage;

#[derive(Clone, Copy, Debug)]
pub enum TextEntry<'a> {
    CategoryLabel(u32),
    BusinessName(u32),
    BusinessPlural(u32),
    CommodityName(u32),
    CommodityShortName(u32),
    EventBody(u32),
    EventNotice(u32),
    EventAffected(u32),
    LanguageConstant(&'a [u8]),
}

pub(crate) fn read(image: &PeImage<'_>, entry: TextEntry<'_>) -> Result<u32, String> {
    let field = |index: u32, count: u32, base: u32, stride: u32| {
        if index >= count {
            return Err("named text entry index outside table".to_owned());
        }
        image
            .at(base + index * stride, 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let native = match entry {
        // Original 4138b0/43e0a0: category row+0 and business full/plural.
        TextEntry::CategoryLabel(i) => field(i, 52, 0x5385a0, 88)?,
        TextEntry::BusinessName(i) => field(i, 45, 0x53a964, 116)?,
        TextEntry::BusinessPlural(i) => field(i, 45, 0x53a968, 116)?,
        // Original 4baa10 / strategic commodity poll labels.
        TextEntry::CommodityName(i) => field(i, 32, 0x53be9c, 28)?,
        TextEntry::CommodityShortName(i) => field(i, 32, 0x53bea0, 28)?,
        // Original 41b800/41bdf0: body and the following notice variants.
        TextEntry::EventBody(i) | TextEntry::EventNotice(i) | TextEntry::EventAffected(i) => {
            let row = crate::event_cards::lifecycle::card(image, i)?.body().0;
            if row > i32::MAX as u32 {
                return Ok(i32::MAX as u32);
            }
            row.checked_add(match entry {
                TextEntry::EventNotice(_) => 1,
                TextEntry::EventAffected(_) => 2,
                _ => 0,
            })
            .filter(|id| *id <= i32::MAX as u32)
            .ok_or("card text row overflow")?
        }
        TextEntry::LanguageConstant(name) => {
            image
                .language_bindings()?
                .iter()
                .find(|binding| binding.name == name)
                .ok_or("named language constant unavailable")?
                .native_id
        }
    };
    Ok(image.canonical_text_id(native))
}

#[cfg(test)]
mod tests;
