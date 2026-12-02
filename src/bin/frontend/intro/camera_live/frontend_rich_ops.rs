//! Complete finite rich-list column operations over the retained Rect2/Rect3
//! products. Literal and language content are supplied by their resource owner.
use super::super::{
    frontend_controls::{OrdinaryList, Scroll},
    frontend_selectable_list::SelectableList,
};
use super::typed_panel::RetainedText;
use super::*;
#[derive(Clone, Copy)]
pub enum Caption<'a> {
    Literal(&'a [u8]),
    Identifier(u32),
}
fn append(text: &mut RetainedText, fonts: &mut Fonts, caption: Caption<'_>) -> Result<(), String> {
    match caption {
        Caption::Literal(bytes) => text.text.literal441770_unaligned(fonts, bytes, &mut text.x),
        Caption::Identifier(id) => {
            let glyphs = fonts.packed(id)?;
            text.text
                .append_glyphs_unaligned(fonts, &glyphs, &mut text.x)
        }
    }
}
fn append_plain(text: &mut Text, fonts: &mut Fonts, caption: Caption<'_>) -> Result<(), String> {
    match caption {
        Caption::Literal(bytes) => text.literal(fonts, bytes, &[]),
        Caption::Identifier(id) => text.append_packed(fonts, id),
    }
}
/// clear_view's measure/layout uses the same X allocation. Supported layout
/// styles write active X before reading it; unknown tails retain their carrier.
fn fit(text: &mut RetainedText, fonts: &mut Fonts) -> Result<(), String> {
    if text.text.style > 9 || !text.text.x.is_empty() {
        return Err("Rich list fit requires supported sole X ownership".into());
    }
    let needs_layout = text.text.dirty == 0;
    text.text.x = text.x.iter().map(|v| v.unwrap_or(0)).collect();
    let result = text.text.clear_view(fonts);
    if needs_layout && text.text.dirty != 0 {
        for (out, &x) in text
            .x
            .iter_mut()
            .zip(&text.text.x)
            .take(text.text.group.count as usize)
        {
            *out = Some(x);
        }
    }
    text.text.x.clear();
    result
}
fn pad_retained(
    primary: u32,
    secondary: &mut RetainedText,
    fonts: &mut Fonts,
    blank: &[u8],
    short: bool,
) -> Result<(), String> {
    let missing = primary
        .wrapping_sub(secondary.text.group.count)
        .wrapping_sub(u32::from(short)) as i32;
    for _ in 0..missing.max(0) {
        append(secondary, fonts, Caption::Literal(blank))?;
    }
    Ok(())
}
fn pad_plain(
    primary: u32,
    secondary: &mut Text,
    fonts: &mut Fonts,
    blank: &[u8],
    short: bool,
) -> Result<(), String> {
    let missing = primary
        .wrapping_sub(secondary.group.count)
        .wrapping_sub(u32::from(short)) as i32;
    for _ in 0..missing.max(0) {
        append_plain(secondary, fonts, Caption::Literal(blank))?;
    }
    Ok(())
}
fn columns(scroll: &mut Scroll, primary: &Text, secondary: &Text) -> Result<(), String> {
    let count = primary.group.count.max(secondary.group.count);
    let extent = (count as i32)
        .wrapping_sub(primary.visible as i32)
        .wrapping_add(1) as f32;
    scroll.extent = extent;
    let disabled = scroll.active == 0 || extent <= 0.;
    scroll.disabled = u8::from(disabled);
    if scroll.active != 0 && extent <= 0. {
        scroll.extent = 0.;
    }
    for arrow in [&mut scroll.previous, &mut scroll.next] {
        let arrow = arrow.as_mut().ok_or("Live rich-list scroll arrow absent")?;
        arrow.scalars.insert(0x1d, u32::from(disabled));
        arrow.scalars.insert(0x333, u32::from(disabled));
        if disabled {
            arrow.scalars.insert(0x335, 0);
        }
    }
    Ok(())
}
fn adjust_selectable(
    list: &mut SelectableList,
    fonts: &mut Fonts,
    first: u32,
    scroll: Option<&mut Scroll>,
) -> Result<(), String> {
    list.ensure()?;
    let mode = list.value.ok_or("Rich-list row mode absent")?;
    for row in first..list.primary.text.group.count {
        list.states[row as usize] = mode;
        if let Some(&color) = values::FRONTEND_RICH_ROW_COLORS.get(mode as usize) {
            list.primary.text.colors[row as usize] = color;
        }
    }
    if let Some(id) = list.indicator {
        let scroll = scroll
            .filter(|s| s.id == id)
            .ok_or("Rich list requires the same live scroll")?;
        scroll.extent = list
            .primary
            .text
            .group
            .count
            .max(list.secondary.text.group.count) as f32;
        columns(scroll, &list.primary.text, &list.secondary.text)?;
    }
    fit(&mut list.primary, fonts)?;
    fit(&mut list.secondary, fonts)
}
pub fn selectable_row(
    list: &mut SelectableList,
    fonts: &mut Fonts,
    caption: Caption<'_>,
    enabled: u8,
    blank: &[u8],
    scroll: Option<&mut Scroll>,
) -> Result<usize, String> {
    list.ensure()?;
    let first = list.primary.text.group.count;
    list.value = Some(values::FRONTEND_RICH_ITEM_MODE);
    append(&mut list.primary, fonts, caption)?;
    adjust_selectable(list, fonts, first, scroll)?;
    pad_retained(
        list.primary.text.group.count,
        &mut list.secondary,
        fonts,
        blank,
        true,
    )?;
    list.enabled[first as usize] = enabled;
    Ok(first as usize)
}
pub fn selectable_header(
    list: &mut SelectableList,
    fonts: &mut Fonts,
    caption: Caption<'_>,
    blank: &[u8],
    scroll: Option<&mut Scroll>,
) -> Result<usize, String> {
    list.ensure()?;
    let first = list.primary.text.group.count;
    list.value = Some(values::FRONTEND_RICH_HEADER_MODE);
    append(&mut list.primary, fonts, caption)?;
    adjust_selectable(list, fonts, first, scroll)?;
    pad_retained(
        list.primary.text.group.count,
        &mut list.secondary,
        fonts,
        blank,
        false,
    )?;
    Ok(first as usize)
}
pub fn selectable_blank(
    list: &mut SelectableList,
    fonts: &mut Fonts,
    blank: &[u8],
) -> Result<(), String> {
    append(&mut list.primary, fonts, Caption::Literal(blank))?;
    append(&mut list.secondary, fonts, Caption::Literal(blank))
}
pub fn selectable_column(
    list: &mut SelectableList,
    fonts: &mut Fonts,
    caption: Caption<'_>,
    blank: &[u8],
) -> Result<(), String> {
    list.scratch.clear()?;
    append(&mut list.scratch, fonts, caption)?;
    let row = list
        .primary
        .text
        .group
        .count
        .checked_sub(1)
        .ok_or("Column requires a preceding rich-list row")?;
    let width = fonts.width(list.primary.text.group.row(row)?)?;
    let other = fonts.width(list.scratch.text.group.row(0)?)?;
    if width.wrapping_add(other)
        > super::frontend_text::integer(
            list.primary.text.bounds[2]
                - list.primary.text.bounds[0]
                - list.primary.text.inset.wrapping_mul(2) as f32,
        )?
    {
        append(&mut list.secondary, fonts, Caption::Literal(blank))?;
    }
    list.secondary.text.group.append(&list.scratch.text.group)?;
    let missing = list
        .secondary
        .text
        .group
        .count
        .wrapping_sub(list.primary.text.group.count) as i32;
    for _ in 0..missing.max(0) {
        append(&mut list.primary, fonts, Caption::Literal(blank))?;
    }
    list.secondary
        .text
        .resize_unaligned(&mut list.secondary.x)?;
    let row = list
        .secondary
        .text
        .group
        .count
        .checked_sub(1)
        .ok_or("Column produced no retained row")? as usize;
    list.secondary.text.colors[row] = values::FRONTEND_RICH_COLUMN_COLOR;
    list.secondary.text.blink[row] = 0;
    list.secondary.text.blink_colors[row] = 0;
    list.secondary.text.dirty = 0;
    Ok(())
}
pub fn ordinary_pair(
    list: &mut OrdinaryList,
    fonts: &mut Fonts,
    caption: Caption<'_>,
    blank: &[u8],
    scroll: Option<&mut Scroll>,
) -> Result<(), String> {
    let id = list.indicator;
    if matches!(caption, Caption::Identifier(_)) {
        list.product
            .as_mut()
            .ok_or("Ordinary list incomplete")?
            .scratch
            .reset(fonts)?;
    }
    list.ensure_rows()?;
    let p = list
        .product
        .as_mut()
        .ok_or("Ordinary list product absent")?;
    let first = p.primary.group.count;
    p.value = values::FRONTEND_RICH_ITEM_MODE;
    append_plain(&mut p.primary, fonts, caption)?;
    list.ensure_rows()?;
    let p = list.product.as_mut().unwrap();
    for row in first..p.primary.group.count {
        p.markers[row as usize] = p.value;
        p.primary.colors[row as usize] = values::FRONTEND_RICH_ROW_COLORS[p.value as usize];
    }
    if let Some(id) = id {
        let scroll = scroll
            .filter(|s| s.id == id)
            .ok_or("Ordinary pair requires same live scroll")?;
        if p.primary.group.count.max(p.secondary.group.count) >= p.primary.visible {
            columns(scroll, &p.primary, &p.secondary)?;
        }
    }
    p.primary.clear_view(fonts)?;
    p.secondary.clear_view(fonts)?;
    pad_plain(p.primary.group.count, &mut p.secondary, fonts, blank, true)
}
pub fn select(
    list: &mut SelectableList,
    row: usize,
    callback: &mut impl FnMut(&SelectableList, u32, usize) -> Result<(), String>,
) -> Result<bool, String> {
    let enabled = *list
        .enabled
        .get(row)
        .ok_or("Rich-list selection before/beyond row storage")?;
    if enabled == 0 {
        return Ok(false);
    }
    list.clear_selection()?;
    list.selected[row] = 1;
    callback(list, list.source_key, row)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    use crate::intro::camera_live::ui_graph::{WidgetId, WidgetKind};
    fn id() -> WidgetId {
        WidgetId {
            panel: PanelId::Frontend(12),
            kind: WidgetKind::FrontendRow(7),
        }
    }
    #[test]
    fn ordinary_pairs_retain_real_row_visuals_across_clear() {
        let mut f = fixture::fonts();
        let mut list = OrdinaryList::new(id(), 7, [0., 0., 180., 100.]);
        list.initialize(&mut f).unwrap();
        ordinary_pair(&mut list, &mut f, Caption::Literal(b"Quartz"), b".", None).unwrap();
        assert_eq!(
            list.row_visuals.len(),
            list.product.as_ref().unwrap().entries.len()
        );
        assert!(!list.row_visuals.is_empty());
        let visual = &*list.row_visuals[0] as *const _;
        list.clear(&mut f).unwrap();
        ordinary_pair(&mut list, &mut f, Caption::Identifier(7), b".", None).unwrap();
        assert_eq!(visual, &*list.row_visuals[0] as *const _);
        assert_eq!(list.product.as_ref().unwrap().markers[0], 2);
    }
    #[test]
    fn header_is_inert_and_item_selection_calls_back_after_live_mutation() {
        let mut f = fixture::fonts();
        let mut list = SelectableList::new(id(), 7, [0., 0., 180., 100.]);
        list.initialize().unwrap();
        list.primary.text.set_font(&mut f, 1).unwrap();
        list.secondary.text.set_font(&mut f, 1).unwrap();
        let header =
            selectable_header(&mut list, &mut f, Caption::Literal(b"Garnet"), b".", None).unwrap();
        let row =
            selectable_row(&mut list, &mut f, Caption::Literal(b"Mica"), 1, b".", None).unwrap();
        list.associate(row, 91).unwrap();
        let mut calls = Vec::new();
        assert!(
            !select(&mut list, header, &mut |_, key, row| {
                calls.push((key, row));
                Ok(())
            })
            .unwrap()
        );
        assert!(
            select(&mut list, row, &mut |_, key, row| {
                calls.push((key, row));
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(calls, vec![(7, row)]);
        assert_eq!(list.first_selected().unwrap(), row);
        assert_eq!(list.row_value(row as i32).unwrap(), 91);
        assert_eq!(list.primary.text.colors[header], 16);
        assert_eq!(list.primary.text.colors[row], 0);
        assert_eq!(list.entries.len(), list.capacity);
    }
}
