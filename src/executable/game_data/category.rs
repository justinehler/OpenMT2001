//! Register the shared world catalog independently of any AI consumers.
use crate::{
    game_data::{Absence, Requirement, SourceId, StoreBuilder, world::CATEGORY_CATALOG},
    pe::PeImage,
};

pub(super) fn register(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        CATEGORY_CATALOG,
        SourceId(0),
        0,
        vec![Requirement::Optional("World category identities")],
        vec![],
    )?;
    match crate::executable::world::category_catalog(image.raw()) {
        Ok(catalog) => builder.insert(CATEGORY_CATALOG, catalog, false),
        Err(error) => builder.unavailable(
            CATEGORY_CATALOG,
            if error.contains("ambiguous") {
                Absence::Ambiguous
            } else {
                Absence::Missing
            },
        ),
    }
}
