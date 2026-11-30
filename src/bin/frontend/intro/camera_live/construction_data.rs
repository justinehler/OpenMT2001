//! Named game data the interface construction reads. The primitive owner keeps
//! one copy for the process lifetime, beside the cells and models it builds.
use openmt2001::{
    game_data::interface::{
        PANEL_LAYOUT, PANEL_MODELS, PROPERTY_PANEL, PanelLayout, PanelModels, PropertyPanel,
        TEXT_LITERALS,
    },
    pe::PeImage,
};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct ConstructionData {
    pub models: PanelModels,
    pub layout: PanelLayout,
    pub property: PropertyPanel,
    /// The separator literal the constructors set empty-looking rows to.
    pub space: Vec<u8>,
    /// Colour words the main panel's third region takes after construction.
    pub text_colors: [u32; 4],
}
impl ConstructionData {
    pub fn from_image(image: &PeImage<'_>) -> Result<Arc<Self>, String> {
        let data = image.game_data()?;
        let literals = data.get(TEXT_LITERALS).map_err(|e| e.to_string())?;
        Ok(Arc::new(Self {
            models: data.get(PANEL_MODELS).map_err(|e| e.to_string())?.clone(),
            layout: data.get(PANEL_LAYOUT).map_err(|e| e.to_string())?.clone(),
            property: data.get(PROPERTY_PANEL).map_err(|e| e.to_string())?.clone(),
            space: literals.space.clone(),
            text_colors: literals.colors,
        }))
    }
}
