//! Source-only projection into named products. Consumers never receive this
//! module's PE view, canonical schemas, native locations or provenance spans.
mod economy;

use crate::game_data::{
    Absence, GameDataStore, OFFER_RETRY, OfferRetry, Requirement, SourceId, StoreBuilder,
};

mod category;
mod commodities;
mod player_anchors;
mod players;

pub fn extract(
    image: &crate::pe::PeImage<'_>,
    report: super::notice::Report,
) -> Result<GameDataStore, String> {
    let mut builder = StoreBuilder::new(report.clone());
    // The retry gate is evaluated only when requested by AI; it is not an
    // executable-admission or whole-city startup requirement.
    builder.declare(
        OFFER_RETRY,
        SourceId(0),
        0,
        vec![Requirement::Optional("AI offer retry")],
        vec![],
    )?;
    match image.extract_auction_retry_cutoff() {
        Ok((loan_cash_cutoff, derived)) => {
            builder.insert(OFFER_RETRY, OfferRetry { loan_cash_cutoff }, derived)?
        }
        Err(error) => {
            use super::{resolver::ResolveError, schema::DependencyState};
            let reason = match error {
                ResolveError::Ambiguous(_) => Absence::Ambiguous,
                ResolveError::Unresolved(_) => Absence::Missing,
                ResolveError::Unavailable(value) => match value.state {
                    DependencyState::Missing => Absence::Missing,
                    DependencyState::Ambiguous => Absence::Ambiguous,
                    DependencyState::Malformed => Absence::Malformed,
                },
                _ => Absence::Malformed,
            };
            builder.unavailable(OFFER_RETRY, reason)?;
        }
    }
    use crate::game_data::players::{CHARACTER_NAMES, CharacterNameBindings};
    builder.declare(
        CHARACTER_NAMES,
        SourceId(0),
        0,
        vec![Requirement::Optional("Character names")],
        vec![],
    )?;
    match CharacterNameBindings::extract(image.raw()) {
        Ok(bindings) => builder.insert(CHARACTER_NAMES, bindings, false)?,
        Err(error) => {
            let reason = if error.contains("ambiguous") {
                Absence::Ambiguous
            } else if error.contains("bound exceeded") {
                Absence::Malformed
            } else {
                Absence::Missing
            };
            builder.unavailable(CHARACTER_NAMES, reason)?;
        }
    }
    super::text_fields::extract(image, &mut builder, &report)?;
    economy::extract(image, &mut builder)?;
    super::transport::extract(image.raw(), &mut builder)?;
    super::ai::register(image, &mut builder)?;
    script_numbers(image.raw(), &mut builder)?;
    players::extract(image.raw(), &mut builder)?;
    {
        use crate::game_data::scripts::COMMODITY_DEFAULTS;
        builder.declare(
            COMMODITY_DEFAULTS,
            SourceId(0),
            0,
            vec![Requirement::Optional("Commodity definitions")],
            vec![],
        )?;
        match commodities::extract(image.raw()) {
            Ok(value) => builder.insert(COMMODITY_DEFAULTS, value, false)?,
            Err(reason) => builder.unavailable(COMMODITY_DEFAULTS, reason)?,
        }
    }
    category::register(image, &mut builder)?;
    super::presentation::extract(image.raw(), &mut builder)?;
    builder.finish()
}

fn script_numbers(
    raw: &super::raw_pe::RawPe<'_>,
    builder: &mut StoreBuilder,
) -> Result<(), String> {
    use crate::game_data::scripts::*;
    for (key, symbols, feature) in [
        (CAMERA, CAMERA_SYMBOLS, "Script camera bindings"),
        (TUTORIAL, TUTORIAL_SYMBOLS, "Tutorial numeric bindings"),
        (OBJECTIVES, OBJECTIVE_SYMBOLS, "Objective numeric bindings"),
    ] {
        builder.declare(
            key,
            SourceId(0),
            0,
            vec![Requirement::Optional(feature)],
            vec![],
        )?;
        match super::registrations::script_numbers::discover(raw, symbols) {
            Ok(values) => builder.insert(key, NumericBindings { values }, false)?,
            Err(error) => builder.unavailable(
                key,
                if error.starts_with("ambiguous") {
                    Absence::Ambiguous
                } else if error.starts_with("missing") {
                    Absence::Missing
                } else {
                    Absence::Malformed
                },
            )?,
        }
    }
    Ok(())
}
