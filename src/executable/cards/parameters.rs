//! Event card target-selection and acceptance scalars.
use crate::{
    game_data::{Requirement, SourceId, StoreBuilder, cards::SELECTION_PARAMETERS},
    gameplay_values,
    pe::PeImage,
};

pub(crate) fn register(_image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        SELECTION_PARAMETERS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card targeting")],
        vec![],
    )?;
    builder.insert(
        SELECTION_PARAMETERS,
        gameplay_values::cards::SELECTION_PARAMETERS,
        false,
    )
}

#[cfg(test)]
mod tests;
