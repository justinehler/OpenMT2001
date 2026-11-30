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
    EventNotice(u32),
    EventAffected(u32),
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
        let labels = match image.game_data()?.get(key) {
            Ok(labels) => labels,
            Err(error) => {
                use crate::game_data::Absence;
                if matches!(
                    error.reason,
                    Absence::Uncatalogued | Absence::UnsupportedSchema
                ) {
                    return Err(error.to_string());
                }
                return Ok(i32::MAX as u32);
            }
        };
        return labels
            .rows
            .get(index as usize)
            .map(|row| row[field].0)
            .ok_or_else(|| format!("Malformed named label catalogue {}", key.id()));
    }
    let native = match entry {
        // Original 4138b0/43e0a0: category row+0. The named catalogue holds the
        // rows of this installation's own table, wherever its version puts it.
        TextEntry::CategoryLabel(i) => {
            image
                .game_data()?
                .get(crate::game_data::world::CATEGORY_CATALOG)
                .map_err(|e| e.to_string())?
                .rows
                .get(i as usize)
                .ok_or("named text entry index outside table")?
                .label
                .0
        }
        TextEntry::BusinessName(_)
        | TextEntry::BusinessPlural(_)
        | TextEntry::CommodityName(_)
        | TextEntry::CommodityShortName(_) => unreachable!(),
        // Original 41b800/41bdf0: body and the following notice variants.
        TextEntry::EventBody(i) | TextEntry::EventNotice(i) | TextEntry::EventAffected(i) => {
            let labels = image
                .game_data()?
                .get(crate::game_data::cards::TEXT)
                .map_err(|e| e.to_string())?
                .rows
                .get(i as usize)
                .ok_or("named card text index outside table")?;
            // These keys were normalized once at extraction. A later source
            // view must neither remap them again nor add to a canonical key.
            return Ok(match entry {
                TextEntry::EventNotice(_) => labels.notice,
                TextEntry::EventAffected(_) => labels.affected,
                _ => labels.body,
            }
            .map_or(i32::MAX as u32, |key| key.0));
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
