//! Named requests for declared executable text fields. This is the replaceable
//! source seam: callers know semantic entries, never their executable addresses.
use crate::pe::PeImage;

mod catalogs;
pub(crate) use catalogs::extract;

#[derive(Clone, Copy, Debug)]
pub enum TextEntry<'a> {
    CategoryLabel(u32),
    BusinessName(u32),
    BusinessPlural(u32),
    CommodityName(u32),
    CommodityShortName(u32),
    EventBody(u32),
    LanguageConstant(&'a [u8]),
}

pub(crate) fn read(image: &PeImage<'_>, entry: TextEntry<'_>) -> Result<u32, String> {
    use crate::game_data::{BUSINESS_LABELS, COMMODITY_LABELS};
    let catalog = match entry {
        TextEntry::BusinessName(i) => Some((BUSINESS_LABELS, i, 0, 45)),
        TextEntry::BusinessPlural(i) => Some((BUSINESS_LABELS, i, 1, 45)),
        TextEntry::CommodityName(i) => Some((COMMODITY_LABELS, i, 0, 32)),
        TextEntry::CommodityShortName(i) => Some((COMMODITY_LABELS, i, 1, 32)),
        _ => None,
    };
    if let Some((key, index, field, count)) = catalog {
        if index >= count {
            return Err("named text entry index outside table".into());
        }
        // Optional labels never prevent catalogue mechanics/city startup.
        // The store reports absence once; PackedLanguage renders neutral text.
        return Ok(image
            .game_data()?
            .get(key)
            .ok()
            .and_then(|labels| labels.rows.get(index as usize))
            .map_or(i32::MAX as u32, |row| row[field].0));
    }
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
        // Original 4baa10 / strategic commodity poll labels.
        TextEntry::BusinessName(_)
        | TextEntry::BusinessPlural(_)
        | TextEntry::CommodityName(_)
        | TextEntry::CommodityShortName(_) => unreachable!(),
        // Original 41b800/41bdf0: body and the following notice variants.
        TextEntry::EventBody(i) => field(i, 83, 0x53420c, 20)?,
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
