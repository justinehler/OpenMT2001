//! Shared report, valuation and AI-reset inputs (4066e0, 445180, 47a540).
use super::*;

pub(super) fn extract(source: &Source<'_, '_>, builder: &mut StoreBuilder) -> Result<(), String> {
    add(
        builder,
        BUSINESS_VALUATION,
        "business valuation",
        Ok(gameplay_values::economy::BUSINESS_VALUATION),
    )?;
    add(
        builder,
        REPORT_GRAPH_PARAMETERS,
        "business report graph",
        Ok(gameplay_values::economy::REPORT_GRAPH_PARAMETERS),
    )?;
    add(
        builder,
        PROPERTY_VOLUME,
        "property volume",
        Ok(gameplay_values::economy::PROPERTY_VOLUME),
    )?;
    add(
        builder,
        PROPERTY_RELEASE,
        "property release",
        Ok(gameplay_values::economy::PROPERTY_RELEASE),
    )?;
    use crate::game_data::player::*;
    add(
        builder,
        AI_RESET_TEMPLATES,
        "AI player reset",
        (|| {
            let bytes = source.bytes(0x53edb8, 260)?;
            let end = bytes
                .iter()
                .position(|b| *b == 0)
                .ok_or(Absence::Malformed)?;
            Ok(AiResetTemplates {
                name: bytes[..=end].to_vec(),
                strategy: source
                    .bytes(0x53fa18, 264)?
                    .try_into()
                    .map_err(|_| Absence::Malformed)?,
                finance: source
                    .bytes(0x540570, 264)?
                    .try_into()
                    .map_err(|_| Absence::Malformed)?,
            })
        })(),
    )?;
    Ok(())
}
