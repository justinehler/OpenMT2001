//! Text configuration shared by the retained Secondary layouts.
use super::typed_panel::RetainedText;
use super::*;
pub fn label(
    label: &mut RetainedText,
    fonts: &mut Fonts,
    identifier: u32,
    font: u32,
    style: u32,
) -> Result<(), String> {
    label.text.extent440900(label.text.bounds)?;
    label.text.set_font(fonts, font)?;
    label.identifier(fonts, identifier)?;
    label.text.resize_unaligned(&mut label.x)?;
    label.text.colors[..label.text.group.count as usize].fill(0);
    label.text.style440650(
        style,
        values::PANEL_KEEP_STYLE_OFFSET,
        values::PANEL_KEEP_STYLE_OFFSET,
    );
    Ok(())
}
pub fn literal(label: &mut RetainedText, fonts: &mut Fonts, bytes: &[u8]) -> Result<(), String> {
    label.clear()?;
    label
        .text
        .literal441770_unaligned(fonts, bytes, &mut label.x)
}

/// Screen rectangles are stored binary32 before the source signed conversion.
pub fn integer(value: f32) -> Result<i32, String> {
    super::super::super::case_zero_text::trunc(f64::from(value))
}
