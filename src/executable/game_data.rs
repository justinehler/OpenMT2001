//! Source-only projection into named products. Consumers never receive this
//! module's PE view, canonical schemas, native locations or provenance spans.
use crate::game_data::{
    Absence, GameDataStore, OFFER_RETRY, OfferRetry, Requirement, SourceId, StoreBuilder,
};

pub fn extract(
    image: &crate::pe::PeImage<'_>,
    report: super::notice::Report,
) -> Result<GameDataStore, String> {
    let mut builder = StoreBuilder::new(report);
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
    use crate::game_data::cards::{AMOUNTS, RECORDS};
    builder.declare(
        RECORDS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event cards")],
        vec![],
    )?;
    builder.declare(
        AMOUNTS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event cards")],
        vec![RECORDS.id()],
    )?;
    match super::cards::records(image.raw(), true) {
        Ok((records, position)) => {
            builder.insert(RECORDS, records, false)?;
            match super::cards::amounts(image.raw(), position) {
                Ok(amounts) => builder.insert(AMOUNTS, amounts, false)?,
                Err(reason) => builder.unavailable(AMOUNTS, reason)?,
            }
        }
        Err(reason) => {
            builder.unavailable(RECORDS, reason)?;
            builder.unavailable(AMOUNTS, Absence::DependencyMissing)?;
        }
    }
    use crate::game_data::audio::AUCTION_VOICES;
    builder.declare(
        AUCTION_VOICES,
        SourceId(0),
        0,
        vec![Requirement::Optional("Auction voices")],
        vec![],
    )?;
    match super::audio::auction_voices(image.raw(), true) {
        Ok((voices, _)) => builder.insert(AUCTION_VOICES, voices, false)?,
        Err(reason) => builder.unavailable(AUCTION_VOICES, reason)?,
    }
    builder.finish()
}
