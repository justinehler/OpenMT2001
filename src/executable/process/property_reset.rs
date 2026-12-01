//! The transform a property descriptor is reset to, supplied by
//! [`crate::gameplay_values::process::PROPERTY_RESET`].
use crate::{
    executable::raw_pe::RawPe,
    game_data::{Requirement, SourceId, StoreBuilder, interface::PROPERTY_RESET},
    gameplay_values,
};

pub(super) fn extract_named(_raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        PROPERTY_RESET,
        SourceId(0),
        0,
        vec![Requirement::Optional("Property descriptor reset")],
        vec![],
    )?;
    builder.insert(
        PROPERTY_RESET,
        gameplay_values::process::PROPERTY_RESET,
        false,
    )
}
#[cfg(test)]
mod tests;
