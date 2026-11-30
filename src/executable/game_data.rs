//! Source-only projection into named products. Consumers never receive this
//! module's PE view, canonical schemas, native locations or provenance spans.
mod economy;

use crate::game_data::{
    Absence, GameDataStore, OFFER_RETRY, OfferRetry, Requirement, SourceId, StoreBuilder,
};

mod category;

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
    category::register(image, &mut builder)?;
    super::ai::register(image, &mut builder)?;
    builder.finish()
}
