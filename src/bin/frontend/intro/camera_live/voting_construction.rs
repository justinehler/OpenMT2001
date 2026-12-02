//! Retained Voting layout and specialized lifecycle.
use super::super::super::visual_construction::{ImageRef, Visual};
use super::{typed_panel::*, *};
pub struct Voting {
    pub owner: PanelOwner,
    pub layout: crate::market_share_panel::Layout,
    pub button: Option<Box<Visual>>,
    pub labels: Vec<Box<RetainedText>>,
    pub selected: Option<usize>,
    pub remaining: u32,
}
impl Voting {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let id = PanelId::OtherPrimary(1);
        let owner = PanelOwner::bind(builder, id, 0x5c8, None)?;
        let layout = crate::market_share_panel::Layout::resolve(|name| named(builder, id, name))?;
        Ok(Self {
            owner,
            layout,
            button: None,
            labels: Vec::new(),
            selected: None,
            remaining: 0,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [ImageRef; 4],
    ) -> Result<(), String> {
        if self.button.is_some() {
            return Err("Voting layout cannot replay".into());
        }
        self.button = Some(Box::new(Visual::normal_fields()));
        self.owner.child(0);
        let button = self.button.as_mut().unwrap();
        button.initialize442600(self.layout.button)?;
        for (offset, image) in [0x300, 0x304, 0x308, 0x30c].into_iter().zip(images) {
            button.images.insert(offset, image);
        }
        button.images.insert(0x348, images[0]);
        button.scalars.insert(0x13c, 3);
        button.caption.set_font(fonts, values::VOTING_FONTS[0])?;
        center(&mut button.caption);
        // Voting initializes the embedded caption directly; unlike Chat's
        // Visual set_text, it does not write the Visual identifier field.
        let x = button.caption_x.get_or_insert_with(Vec::new);
        button.caption.reset_unaligned(x)?;
        button
            .caption
            .identifier441220_unaligned(fonts, values::VOTING_BUTTON_TEXT, x)?;
        for row in 0..values::VOTING_ROWS {
            let r = self.layout.rosettes[row];
            let p = [
                r[0] + values::VOTING_PERCENT_INSET,
                self.layout.graph[3],
                r[2],
                self.layout.graph[3] + values::VOTING_PERCENT_HEIGHT,
            ];
            let label = self.add_label(p);
            label
                .text
                .literal441770_unaligned(fonts, b"0%%", &mut label.x)?;
            center(&mut label.text);
            label.text.set_font(fonts, values::VOTING_FONTS[1])?;
            let label = self.add_label(r);
            label
                .text
                .literal441770_unaligned(fonts, b"0", &mut label.x)?;
            center(&mut label.text);
            label.text.set_font(fonts, values::VOTING_FONTS[2])?;
            label.text.bounds[1] += values::VOTING_COUNT_Y;
            label.text.bounds[3] += values::VOTING_COUNT_Y;
        }
        let label = self.add_label(self.layout.notice);
        center(&mut label.text);
        label.text.set_font(fonts, values::VOTING_FONTS[3])?;
        let label = self.add_label(self.layout.title);
        label.identifier(fonts, values::VOTING_TITLE_TEXT)?;
        center(&mut label.text);
        label.text.set_font(fonts, values::VOTING_FONTS[4])?;
        self.selected = None;
        self.owner.hit_mode = values::VOTING_HIT_MODE;
        self.owner.finish_layout(builder)
    }
    fn add_label(&mut self, bounds: [f32; 4]) -> &mut RetainedText {
        self.owner.child(self.labels.len() as u32 + 1);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        self.labels.last_mut().unwrap()
    }
    pub fn show(&mut self, fonts: &mut Fonts, mode: u32) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.remaining = values::VOTING_DURATION;
            let notice = &mut self.labels[values::VOTING_ROWS * 2];
            notice.clear()?;
            notice.identifier(
                fonts,
                values::VOTING_NOTICE_TEXT[usize::from(mode == values::VOTING_NOTICE_MODE)],
            )?;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            self.selected = None;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    /// Specialized clear-selection slot is RET; construction reset cannot replay.
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if code == 1 {
            self.remaining = self.remaining.wrapping_sub(1);
            if self.remaining as i32 <= 0 {
                self.hide(group)?;
            }
        } else if code == 12 && action == 0 {
            self.hide(group)?;
        }
        Ok(())
    }
}
fn center(text: &mut Text) {
    text.style440650(
        values::PANEL_CENTER_STYLE,
        values::PANEL_KEEP_STYLE_OFFSET,
        values::PANEL_KEEP_STYLE_OFFSET,
    );
}
