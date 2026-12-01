//! Event card category-admission flags.
use crate::{
    game_data::{Requirement, SourceId, StoreBuilder, cards::CATEGORY_SELECTION},
    gameplay_values,
    pe::PeImage,
};

pub(crate) fn register(_image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        CATEGORY_SELECTION,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card targeting")],
        vec![],
    )?;
    builder.insert(
        CATEGORY_SELECTION,
        gameplay_values::cards::CATEGORY_SELECTION,
        false,
    )
}

#[cfg(test)]
pub(super) mod tests;
