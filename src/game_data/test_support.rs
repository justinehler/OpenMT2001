//! Invented zero-valued inputs for tests whose subject is session behavior,
//! rather than executable discovery. No source file or native offset is used.
use super::*;
use super::{players::*, scripts::*};
pub fn session_defaults() -> GameDataStore {
    defaults(None)
}
pub fn session_defaults_for_image(image: &crate::pe::PeImage<'_>) -> GameDataStore {
    // Compose explicitly authored session and AI inputs with the other
    // families provided by this synthetic PE. This is a test-only substitute.
    let mut data = crate::executable::game_data::extract(image, Report::default()).unwrap();
    let mut session = defaults(Some(image));
    data.entries.append(&mut session.entries);
    if let Ok(mut ai) = super::testing::authored_ai(image.raw().file_bytes()) {
        // The AI helper also retains source declarations. Replace only the
        // inputs that helper explicitly authors, preserving session defaults.
        use super::ai_behaviour::*;
        let keys = [
            CONTROLLER_PARAMETERS.id(),
            FINANCE_PARAMETERS.id(),
            MAINTENANCE_PARAMETERS.id(),
            CONSTRUCTION_CHOICE.id(),
            OFFER_PARAMETERS.id(),
            PROFILE_FACTORS.id(),
            STRATEGY_SCRIPTS.id(),
            PLAN_RECORDS.id(),
            super::player::AI_RESET_TEMPLATES.id(),
            super::ai::OFFER_VALUATION.id(),
            super::economy::BUSINESS_VALUATION.id(),
            super::ai::NEIGHBOR_PARAMETERS.id(),
            super::ai::SCRIPT_CALLBACKS.id(),
            super::ai::VALUATION_CLASSES.id(),
            super::ai::VALUATION_LIMITS.id(),
            super::ai::VALUATION_SCORES.id(),
            super::ai::TARGET_PARAMETERS.id(),
            super::ai::CANDIDATE_PARAMETERS.id(),
            super::ai::STRATEGY_TEMPLATES.id(),
            super::world::CATEGORY_CATALOG.id(),
            super::world::GROUP_MEMBERSHIP.id(),
            OFFER_RETRY.id(),
        ];
        ai.entries.retain(|key, _| keys.contains(key));
        data.entries.append(&mut ai.entries);
    }
    data.rebuild_fast_index();
    data
}
fn defaults(image: Option<&crate::pe::PeImage<'_>>) -> GameDataStore {
    fn insert<T: GameItem>(builder: &mut StoreBuilder, key: ItemKey<T>, value: T) {
        builder
            .declare(key, SourceId(0), 0, vec![], vec![])
            .unwrap();
        builder.insert(key, value, false).unwrap();
    }
    let mut builder = StoreBuilder::new(crate::executable::notice::Report::current());
    insert(&mut builder, INITIAL_CASH, InitialCash { amount: 0. });
    insert(&mut builder, DEFAULT_NAME, DefaultName { bytes: vec![] });
    insert(&mut builder, NOTIFICATION, Notification { threshold: 0. });
    insert(&mut builder, APPEARANCE, Appearance { selectors: [0; 6] });
    insert(
        &mut builder,
        SAVE_COMPATIBILITY,
        SaveCompatibility { words: [0; 10] },
    );
    insert(
        &mut builder,
        OFFER_RETRY,
        OfferRetry {
            loan_cash_cutoff: 0.,
        },
    );
    for (key, symbols) in [
        (CAMERA, CAMERA_SYMBOLS),
        (TUTORIAL, TUTORIAL_SYMBOLS),
        (OBJECTIVES, OBJECTIVE_SYMBOLS),
    ] {
        insert(
            &mut builder,
            key,
            NumericBindings {
                values: vec![0.; symbols.len()],
            },
        );
    }
    builder
        .declare(world::CATEGORY_CATALOG, SourceId(0), 0, vec![], vec![])
        .unwrap();
    match image
        .map(|image| image.world_category_catalog())
        .transpose()
    {
        Ok(Some(catalog)) => builder
            .insert(world::CATEGORY_CATALOG, catalog, false)
            .unwrap(),
        _ => builder
            .unavailable(world::CATEGORY_CATALOG, Absence::Missing)
            .unwrap(),
    }
    builder.finish().unwrap()
}

/// Replace one item of a fixture store with an authored value.
pub fn author<T: GameItem>(data: &mut GameDataStore, key: ItemKey<T>, value: T) {
    let mut builder = StoreBuilder::new(Report::default());
    builder
        .declare(key, SourceId(0), 0, vec![], vec![])
        .unwrap();
    builder.insert(key, value, false).unwrap();
    data.entries.append(&mut builder.finish().unwrap().entries);
    data.rebuild_fast_index();
}

/// Parse a synthetic session fixture and retain its explicit invented inputs.
pub fn session_image(bytes: &[u8]) -> Result<crate::pe::PeImage<'_>, String> {
    let image = crate::pe::PeImage::parse(bytes)?;
    let data = session_defaults_for_image(&image);
    crate::pe::PeImage::with_test_game_data(bytes, data)
}
