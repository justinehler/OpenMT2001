//! Named source operands for the camera/tutorial VM interface.
use crate::{
    game_data::{
        ItemKey,
        scripts::{self, NumericBindings},
    },
    lua4::Runtime,
    pe::PeImage,
};

pub(super) fn register(
    vm: &mut Runtime,
    image: &PeImage<'_>,
    key: ItemKey<NumericBindings>,
    symbols: &[&str],
) -> Result<(), String> {
    let data = image.game_data()?;
    // Extraction has recorded one capability notice for this optional family.
    let bindings = match data.get(key) {
        Ok(value) => value,
        Err(error)
            if matches!(
                error.reason,
                crate::game_data::Absence::Uncatalogued
                    | crate::game_data::Absence::UnsupportedSchema
            ) =>
        {
            return Err(error.to_string());
        }
        Err(_) => return Ok(()),
    };
    if bindings.values.len() != symbols.len() {
        return Err(format!("Incorrect named binding count for {}", key.id()));
    }
    for (name, value) in symbols.iter().zip(&bindings.values) {
        vm.set_number(name, f64::from(*value))?;
    }
    Ok(())
}

pub(super) fn camera(vm: &mut Runtime, image: &PeImage<'_>) -> Result<(), String> {
    register(vm, image, scripts::CAMERA, scripts::CAMERA_SYMBOLS)
}

pub(super) fn tutorial(vm: &mut Runtime, image: &PeImage<'_>) -> Result<(), String> {
    vm.set_number("TUT_NAVIGATOR_PANEL", 103.)?;
    vm.set_number("TUT_PCP_OPEN_CLOSE", 76.)?;
    vm.set_number("TUT_PCP_TOGGLE_OPTIONS_LEFT", 77.)?;
    vm.set_number("TUT_PCP_TOGGLE_OPTIONS_RIGHT", 78.)?;
    vm.set_number("TUT_PROMPT_1", 0.)?;
    register(vm, image, scripts::TUTORIAL, scripts::TUTORIAL_SYMBOLS)
}
