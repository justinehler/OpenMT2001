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
    // Legacy extractor notices must join this input's retained report even
    // when a utility calls extraction outside an application report scope.
    let _scope = report.enter();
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
    category::register(image, &mut builder)?;
    super::text_fields::extract(image, &mut builder, &report)?;
    economy::extract(image, &mut builder)?;
    super::transport::extract(image.raw(), &mut builder)?;
    super::ai::register(image, &mut builder)?;
    super::presentation::extract(image.raw(), &mut builder)?;
    super::residents::extract(image.raw(), &mut builder)?;
    super::process::extract_named(image, &mut builder)?;
    builder.finish()
}
