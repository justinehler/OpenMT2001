//! Invented zero-valued inputs for tests whose subject is session behavior,
//! rather than executable discovery. Preserve other authored source families.
use super::*;
use super::{players::*, scripts::*};
pub fn session_defaults() -> GameDataStore {
    defaults(None)
}
pub fn session_defaults_for_image(image: &crate::pe::PeImage<'_>) -> GameDataStore {
    defaults(Some(image))
}
fn defaults(image: Option<&crate::pe::PeImage<'_>>) -> GameDataStore {
    fn insert<T: GameItem>(builder: &mut StoreBuilder, key: ItemKey<T>, value: T) {
        builder.store.entries.remove(&key.id());
        builder
            .declare(key, SourceId(0), 0, vec![], vec![])
            .unwrap();
        builder.insert(key, value, false).unwrap();
    }
    let mut builder = match image {
        Some(image) => StoreBuilder {
            store: super::testing::authored_ai(image.raw().file_bytes()).unwrap(),
        },
        None => StoreBuilder::new(crate::executable::notice::Report::default()),
    };
    builder.store.capabilities = crate::executable::notice::Report::default();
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
    if image.is_none() {
        builder
            .declare(world::CATEGORY_CATALOG, SourceId(0), 0, vec![], vec![])
            .unwrap();
        builder
            .unavailable(world::CATEGORY_CATALOG, Absence::Missing)
            .unwrap();
    }
    builder.finish().unwrap()
}

/// Parse a synthetic session fixture and retain its explicit invented inputs.
pub fn session_image(bytes: &[u8]) -> Result<crate::pe::PeImage<'_>, String> {
    let image = crate::pe::PeImage::parse(bytes)?;
    let data = session_defaults_for_image(&image);
    crate::pe::PeImage::with_test_game_data(bytes, data)
}
