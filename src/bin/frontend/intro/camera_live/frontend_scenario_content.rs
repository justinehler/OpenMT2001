//! Scenario resources and calls into the live controller. The panel retains
//! widget state; selection and difficulty remain owned by the supplied host.
use super::{frontend_rich_ops::Caption, typed_panel::RetainedText, *};
pub enum Content {
    Literal(Vec<u8>),
    Identifier(u32),
}
impl Content {
    pub fn caption(&self) -> Caption<'_> {
        match self {
            Self::Literal(bytes) => Caption::Literal(bytes),
            Self::Identifier(id) => Caption::Identifier(*id),
        }
    }
    pub fn append(&self, text: &mut RetainedText, fonts: &mut Fonts) -> Result<(), String> {
        match self {
            Self::Literal(bytes) => text.text.literal441770_unaligned(fonts, bytes, &mut text.x),
            Self::Identifier(id) => text.identifier(fonts, *id),
        }
    }
}
pub struct Level {
    pub identifier: i32,
    pub tutorial: bool,
    pub kind: u32,
    pub path: Vec<u8>,
    pub completed: [u8; 3],
    pub title: Content,
    pub description: Content,
}
pub trait Host {
    /// Traverse the real resource order each time the source asks for it.
    /// Stop immediately when the visitor returns false.
    fn levels(
        &mut self,
        visit: &mut dyn FnMut(&Level) -> Result<bool, String>,
    ) -> Result<(), String>;
    fn select_level(&mut self, identifier: i32, mode: u32) -> Result<(), String>;
    fn selected_level(&mut self) -> Result<Option<Level>, String>;
    fn apply(&mut self, difficulty: u32) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
}
