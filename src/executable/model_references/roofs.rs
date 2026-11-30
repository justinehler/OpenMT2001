use super::{Family, RawPe, select};
use crate::game_data::{
    Absence, Requirement, SourceId, StoreBuilder,
    presentation::{ROOF_MODELS, RoofModels},
};

pub(in crate::executable) fn extract(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> Result<(), String> {
    builder.declare(
        ROOF_MODELS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Rooftop details")],
        vec![],
    )?;
    match select(raw, Family::Roofs) {
        Ok(records) => {
            let paths = std::array::from_fn(|i| records[i].path.clone());
            builder.insert(ROOF_MODELS, RoofModels { paths }, false)
        }
        Err(error) => builder.unavailable(
            ROOF_MODELS,
            if error.contains("ambiguous") {
                Absence::Ambiguous
            } else {
                Absence::Missing
            },
        ),
    }
}

#[cfg(test)]
mod tests;
