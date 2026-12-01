//! Event card effect parameters and notice dialog portrait textures.
use crate::{
    game_data::{
        Requirement, SourceId, StoreBuilder,
        cards::{EFFECT_PARAMETERS, NOTICE_PORTRAITS},
    },
    gameplay_values,
    pe::PeImage,
};

pub(crate) fn register(_image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        EFFECT_PARAMETERS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card effects")],
        vec![],
    )?;
    builder.insert(
        EFFECT_PARAMETERS,
        gameplay_values::cards::EFFECT_PARAMETERS,
        false,
    )?;
    builder.declare(
        NOTICE_PORTRAITS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Message portraits")],
        vec![],
    )?;
    builder.insert(
        NOTICE_PORTRAITS,
        gameplay_values::cards::NOTICE_PORTRAITS,
        false,
    )
}

#[cfg(test)]
mod tests;
