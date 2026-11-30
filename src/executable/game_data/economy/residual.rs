//! Shared report, valuation and AI-reset inputs (4066e0, 445180, 47a540).
use super::*;
pub(super) fn extract(source: &Source<'_, '_>, builder: &mut StoreBuilder) -> Result<(), String> {
    add(
        builder,
        BUSINESS_VALUATION,
        "business valuation",
        (|| {
            Ok(BusinessValuation {
                profit_factor: source.f64(0x5250e8)?,
                sale_scale: source.f32(0x525c50)?,
                prestige_scale: source.f32(0x52502c)?,
                prestige_offset: source.f32(0x525034)?,
                age_scale: source.f32(0x5250e0)?,
                monopoly_scale: source.f32(0x525af4)?,
                empty_value: source.f32(0x525040)?,
                liquidation_cash_goal: source.f32(0x525058)?,
            })
        })(),
    )?;
    add(
        builder,
        REPORT_GRAPH_PARAMETERS,
        "business report graph",
        (|| {
            Ok(ReportGraphParameters {
                left: source.f32(0x525020)?,
                top: source.f32(0x525088)?,
                width_inset: source.f32(0x525084)?,
                plot_left: source.f32(0x525080)?,
                plot_inset: source.f32(0x52507c)?,
                padding: source.f32(0x525048)?,
            })
        })(),
    )?;
    add(
        builder,
        PROPERTY_VOLUME,
        "property volume",
        source.f32(0x52508c).map(|scale| PropertyVolume { scale }),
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
