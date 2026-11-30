//! Scene data: located through instruction roles, or the engine's own values.
use super::{instruction_shape::matches, raw_pe::RawPe, schema::UserVa};
use crate::game_data::{Absence, Requirement, SourceId, StoreBuilder};
use crate::gameplay_values;
use std::collections::{BTreeMap, BTreeSet};
mod camera;
mod captions;
mod colors;
mod selectors;
mod strategic;

pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    use crate::game_data::presentation::STRATEGIC_GEOMETRY;
    use crate::game_data::presentation::STRATEGIC_SELECTORS;
    use crate::game_data::presentation::{CAMERA_PATHS, CHARACTER_ART};
    use crate::game_data::presentation::{MARKER_COLORS, OWNER_COLORS};
    use crate::game_data::presentation::{PICKING_BOX_FACES, PickingBoxFaces};
    builder.declare(
        STRATEGIC_SELECTORS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Strategic selectors")],
        vec![],
    )?;
    match selectors::locate(raw) {
        Ok(value) => builder.insert(STRATEGIC_SELECTORS, value, false)?,
        Err(reason) => builder.unavailable(STRATEGIC_SELECTORS, reason)?,
    }
    builder.declare(
        STRATEGIC_GEOMETRY,
        SourceId(0),
        0,
        vec![Requirement::Optional("Strategic map and open ground")],
        vec![],
    )?;
    match strategic::geometry(raw) {
        Ok(value) => builder.insert(STRATEGIC_GEOMETRY, value, false)?,
        Err(reason) => builder.unavailable(STRATEGIC_GEOMETRY, reason)?,
    }
    builder.declare(
        OWNER_COLORS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Character colours")],
        vec![],
    )?;
    match colors::owners(raw) {
        Ok(value) => builder.insert(OWNER_COLORS, value, false)?,
        Err(reason) => builder.unavailable(OWNER_COLORS, reason)?,
    }
    builder.declare(
        CHARACTER_ART,
        SourceId(0),
        0,
        vec![Requirement::Optional("Character badges and portraits")],
        vec![],
    )?;
    match colors::art(raw) {
        Ok(value) => builder.insert(CHARACTER_ART, value, false)?,
        Err(reason) => builder.unavailable(CHARACTER_ART, reason)?,
    }
    builder.declare(
        CAMERA_PATHS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Initial camera paths")],
        vec![],
    )?;
    match camera::paths(raw) {
        Ok(value) => builder.insert(CAMERA_PATHS, value, false)?,
        Err(reason) => builder.unavailable(CAMERA_PATHS, reason)?,
    }
    builder.declare(
        MARKER_COLORS,
        SourceId(0),
        0,
        vec![Requirement::Optional("People markers")],
        vec![OWNER_COLORS.id()],
    )?;
    match colors::markers(raw) {
        Ok(value) => builder.insert(MARKER_COLORS, value, false)?,
        Err(reason) => builder.unavailable(MARKER_COLORS, reason)?,
    }
    builder.declare(
        PICKING_BOX_FACES,
        SourceId(0),
        0,
        vec![Requirement::Optional("Mouse picking")],
        vec![],
    )?;
    match PickingBoxFaces::new(gameplay_values::render::PICKING_BOX_FACES) {
        Some(value) => builder.insert(PICKING_BOX_FACES, value, false)?,
        None => builder.unavailable(PICKING_BOX_FACES, Absence::Malformed)?,
    }
    captions::register(raw, builder)?;
    Ok(())
}
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests;
