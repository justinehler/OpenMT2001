//! By-value source inputs. No Scene, worker request or orbit approximation.
use super::owner::Owner;
use openmt2001::camera::{bank::SelectedActorInput, primary::BlockInitialization};

pub use openmt2001::camera::script_api::SelectedBuilding;

pub fn block(
    assets: &crate::selection::Assets,
    category_id: u32,
    height_word: u32,
    radius_word: u32,
) -> Result<BlockInitialization, String> {
    assets.camera_block_initialization(category_id, height_word, radius_word)
}

pub fn actor(
    owner: &Owner,
    assets: &crate::selection::Assets,
    selected: SelectedBuilding,
    auto_rotate: bool,
) -> Result<SelectedActorInput, String> {
    let capture = owner.capture();
    let parameter = u32::from_le_bytes(capture.records()[0][0xa8..0xac].try_into().unwrap());
    if parameter == 2 {
        // This branch reads no actor/model/entrance/kind. Poison unused
        // float operands deliberately; they are NOT a fallback camera pose.
        // No model lookup can reject an operation that never reads a model.
        return Ok(SelectedActorInput {
            selected_xz_words: selected.selected_xz_words,
            actor_translation: [f32::NAN; 3],
            actor_model_center: [f32::NAN; 3],
            building_kind: selected.building_kind,
            entrance: selected.entrance_words.map(f32::from_bits),
            auto_rotate,
        });
    }
    let block = assets.camera_block_initialization(selected.category_id, 0, 0)?;
    // 462f30 -> category key -> descriptor_at(key). The selected actor is the
    // CATEGORY pavement, not the selected building's registered mesh/0.5 Y.
    // Every category/pavement operand is immutable here and already loaded.
    // Dynamic entrance/XZ words above remain MOV data until the core reads
    // their actual branch (parameter2, no-auto, auto-landscape or auto-other).
    Ok(SelectedActorInput {
        selected_xz_words: selected.selected_xz_words,
        actor_translation: block.actor_translation.map(f32::from_bits),
        actor_model_center: block.model_offsets.map(f32::from_bits),
        building_kind: selected.building_kind,
        entrance: selected.entrance_words.map(f32::from_bits),
        auto_rotate,
    })
}
