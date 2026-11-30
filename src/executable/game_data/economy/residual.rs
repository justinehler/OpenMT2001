//! Shared report, valuation and AI-reset inputs (4066e0, 445180, 47a540).
use super::*;
fn finite_f32(source: &Source<'_, '_>, at: u32) -> Result<f32, Absence> {
    let value = source.f32(at)?;
    value.is_finite().then_some(value).ok_or(Absence::Malformed)
}
fn finite_f64(source: &Source<'_, '_>, at: u32) -> Result<f64, Absence> {
    let value = source.f64(at)?;
    value.is_finite().then_some(value).ok_or(Absence::Malformed)
}
pub(super) fn extract(source: &Source<'_, '_>, builder: &mut StoreBuilder) -> Result<(), String> {
    add(
        builder,
        BUSINESS_VALUATION,
        "business valuation",
        (|| {
            Ok(BusinessValuation {
                profit_factor: finite_f64(source, 0x5250e8)?,
                sale_scale: finite_f32(source, 0x525c50)?,
                prestige_scale: finite_f32(source, 0x52502c)?,
                prestige_offset: finite_f32(source, 0x525034)?,
                age_scale: finite_f32(source, 0x5250e0)?,
                monopoly_scale: finite_f32(source, 0x525af4)?,
                empty_value: finite_f32(source, 0x525040)?,
                liquidation_cash_goal: finite_f32(source, 0x525058)?,
            })
        })(),
    )?;
    add(
        builder,
        REPORT_GRAPH_PARAMETERS,
        "business report graph",
        (|| {
            Ok(ReportGraphParameters {
                left: finite_f32(source, 0x525020)?,
                top: finite_f32(source, 0x525088)?,
                width_inset: finite_f32(source, 0x525084)?,
                plot_left: finite_f32(source, 0x525080)?,
                plot_inset: finite_f32(source, 0x52507c)?,
                padding: finite_f32(source, 0x525048)?,
            })
        })(),
    )?;
    add(
        builder,
        PROPERTY_VOLUME,
        "property volume",
        finite_f32(source, 0x52508c).map(|scale| PropertyVolume { scale }),
    )?;
    add(
        builder,
        PROPERTY_RELEASE,
        "property release",
        (|| {
            Ok(PropertyRelease {
                sale_scale: finite_f32(source, 0x52502c)?,
                city_price: finite_f32(source, 0x525040)?,
            })
        })(),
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
