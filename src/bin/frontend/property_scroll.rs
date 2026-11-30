//! Property rich-text indicators: 4055f0/41f510, 432360 and 443360.
use crate::{locator::report_text, ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Up,
    Down,
    Track,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub list: [f32; 4],
    pub scrollbar: [f32; 4],
    pub rows: usize,
}
impl Layout {
    pub fn new([l, t, r, b]: [f32; 4], width: f32, period: bool, rows: usize) -> Self {
        // 41f510: list bottom-2; indicator starts at the integer list top
        // and extends to the parent's bottom. Both reserve texture105's width.
        let top = (t + if period { 60. } else { 40. }).trunc();
        Self {
            list: [l, top, r - width, b - 2.],
            scrollbar: [
                (r - width).trunc(),
                top,
                (r - width).trunc() + 16.,
                b.trunc(),
            ],
            rows,
        }
    }
    pub fn visible(self) -> usize {
        report_text::Layout { bounds: self.list }.visible_rows()
    }
    pub fn maximum(self) -> usize {
        self.rows.saturating_sub(self.visible())
    }
    pub fn extent(self) -> i32 {
        ui::list_slider_extent(self.rows, self.visible())
    }
    pub fn hit(self, point: [f32; 2]) -> Option<Control> {
        if self.extent() == 0 {
            return None;
        }
        let hit =
            |[l, t, r, b]: [f32; 4]| point[0] > l && point[0] < r && point[1] >= t && point[1] <= b;
        for (control, bounds) in [Control::Up, Control::Down]
            .into_iter()
            .zip(ui::slider_arrows(self.scrollbar, true))
        {
            if hit(bounds) {
                return Some(control);
            }
        }
        hit(ui::slider_track(self.scrollbar, true)).then_some(Control::Track)
    }
    fn selection(self, y: f32) -> usize {
        // 432260 uses the indicator extent; the rich-text viewport clamps
        // its offset separately, including the extra boundary bin (4326d0).
        (ui::slider_selection(
            ui::slider_track(self.scrollbar, true),
            y,
            self.extent(),
            true,
        ) as usize)
            .min(self.maximum())
    }
}
#[derive(Default)]
pub struct Input {
    layout: Option<Layout>,
    tab: usize,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    point: Option<[f32; 2]>,
    services: u32,
}
impl Input {
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    pub fn pointer(
        &mut self,
        layout: Option<Layout>,
        tab: usize,
        point: Option<[f32; 2]>,
        scroll: &mut usize,
    ) {
        if layout.is_none() || tab != self.tab {
            self.cancel();
        }
        self.layout = layout;
        self.tab = tab;
        self.point = point;
        self.hover = layout.and_then(|l| point.and_then(|p| l.hit(p)));
        if let Some(layout) = layout {
            *scroll = (*scroll).min(layout.maximum());
            if self.pressed == Some(Control::Track)
                && let Some([_, y]) = point
            {
                *scroll = layout.selection(y);
            }
        }
    }
    pub fn mouse(&mut self, down: bool, scroll: &mut usize) -> bool {
        let consumed = self.pressed.is_some() || down && self.hover.is_some();
        if down {
            self.pressed = self.hover;
            self.services = 0;
            if self.pressed != Some(Control::Track) {
                self.service(scroll);
            }
        } else {
            self.pressed = None;
            self.services = 0;
        }
        consumed
    }
    pub fn service(&mut self, scroll: &mut usize) {
        let (Some(layout), Some(control)) = (self.layout, self.pressed) else {
            return;
        };
        if control == Control::Track {
            if let Some([_, y]) = self.point {
                *scroll = layout.selection(y);
            }
        } else if self.hover == Some(control) {
            // 443360 mode4: press pulses with counter0; held services1..10
            // are silent, then every service pulses. Release never pulses.
            if self.services == 0 || self.services > 10 {
                *scroll = match control {
                    Control::Up => scroll.saturating_sub(1),
                    _ => scroll.saturating_add(1).min(layout.maximum()),
                };
            }
            self.services = self.services.saturating_add(1);
        } else {
            self.services = 0;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn property_report_arrows_pulse_hold_clamp_and_release() {
        for tab in 1..=4 {
            let layout = Layout::new([30., 40., 190., 320.], 16., matches!(tab, 2 | 3), 60);
            let mut input = Input::default();
            let mut scroll = 0;
            input.pointer(Some(layout), tab, Some([182., 312.]), &mut scroll);
            assert_eq!(input.hover, Some(Control::Down));
            assert!(input.mouse(true, &mut scroll));
            assert_eq!(scroll, 1);
            for _ in 0..10 {
                input.service(&mut scroll);
            }
            assert_eq!(scroll, 1);
            input.service(&mut scroll);
            assert_eq!(scroll, 2);
            for _ in 0..100 {
                input.service(&mut scroll);
            }
            assert_eq!(scroll, layout.maximum());
            input.pointer(Some(layout), tab, Some([500., 500.]), &mut scroll);
            assert!(input.mouse(false, &mut scroll));
            input.service(&mut scroll);
            assert_eq!(scroll, layout.maximum());
            input.pointer(
                Some(layout),
                tab,
                Some([182., layout.scrollbar[1] + 8.]),
                &mut scroll,
            );
            assert!(input.mouse(true, &mut scroll));
            assert_eq!(scroll, layout.maximum() - 1);
            for _ in 0..100 {
                input.service(&mut scroll);
            }
            assert_eq!(scroll, 0);
            input.mouse(false, &mut scroll);
            assert_eq!(scroll, 0, "release over the arrow does not pulse");
        }
    }
    #[test]
    fn property_report_track_follows_capture_and_cancels_on_tab_or_hide() {
        for tab in 1..=4 {
            let layout = Layout::new([30., 40., 190., 320.], 16., matches!(tab, 2 | 3), 60);
            let mut input = Input::default();
            let mut scroll = 0;
            input.pointer(Some(layout), tab, Some([182., 200.]), &mut scroll);
            assert_eq!(input.hover, Some(Control::Track));
            assert!(input.mouse(true, &mut scroll));
            assert_eq!(scroll, 0, "432360 waits for the first held service");
            input.service(&mut scroll);
            assert!(scroll > 0 && scroll < layout.maximum());
            input.pointer(Some(layout), tab, Some([500., 1000.]), &mut scroll);
            assert_eq!(scroll, layout.maximum());
            input.pointer(Some(layout), tab, Some([500., -100.]), &mut scroll);
            assert_eq!(scroll, 0);
            assert!(input.mouse(false, &mut scroll));
            input.pointer(Some(layout), tab, Some([182., 200.]), &mut scroll);
            assert_eq!(scroll, 0, "release ends capture");
            input.mouse(true, &mut scroll);
            input.pointer(Some(layout), tab + 1, Some([500., 1000.]), &mut scroll);
            assert_eq!(input.pressed, None);
            input.pointer(None, tab + 1, None, &mut scroll);
            assert_eq!(input.hover, None);
        }
    }
    #[test]
    fn property_report_geometry_and_extent_use_native_boundary() {
        let mut layout = Layout::new([30., 40., 190., 320.], 16., false, 60);
        assert_eq!(layout.list, [30., 80., 174., 318.]);
        assert_eq!(layout.scrollbar, [174., 80., 190., 320.]);
        layout.rows = layout.visible() - 1;
        assert_eq!(layout.hit([182., 88.]), None);
        layout.rows += 1;
        assert_eq!(layout.maximum(), 0);
        assert_eq!(layout.extent(), 1);
        assert_eq!(layout.hit([182., 88.]), Some(Control::Up));
        assert_eq!(layout.selection(1000.), 0);
        layout.rows += 1;
        assert_eq!(layout.extent(), 2);
        assert_eq!(layout.selection(1000.), 1);
    }
}
