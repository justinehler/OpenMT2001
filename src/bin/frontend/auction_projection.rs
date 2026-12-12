//! World-anchored auction plates in the ordinary HUD's coordinate space.
use crate::render_settings::FrameLayout;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub world_size: [f32; 2],
    /// Physical display dimensions select the original interface image bank.
    pub display: [u32; 2],
    pub camera: Option<[f32; 16]>,
    aspect_target: Option<[u32; 2]>,
}

impl Default for Projection {
    fn default() -> Self {
        Self::new([1280., 960.], FrameLayout::Stretch, [1280, 960])
    }
}

impl Projection {
    pub fn new(world_size: [f32; 2], layout: FrameLayout, target: [u32; 2]) -> Self {
        Self {
            world_size,
            display: crate::ui::display_bank_size(target, layout),
            camera: None,
            aspect_target: layout.preserves_ui_aspect_over_world().then_some(target),
        }
    }

    pub fn anchor(self, clip: glam::Vec4) -> [f32; 2] {
        // 0x414c40/0x414d7a project the seat anchor into the world viewport,
        // then normalize it to the original 640x480 widget coordinates.
        let projected = [(clip.x / clip.w + 1.) * 320., (1. - clip.y / clip.w) * 240.];
        let Some([width, height]) = self.aspect_target else {
            // Keep the Original/stretch/pillarbox arithmetic unchanged.
            return projected;
        };
        let [x, y, w, h] = openmt2001::render::aspect_ui_viewport(width, height);
        // The world fills the target, while the overlay uses the centred UI
        // viewport. Invert that viewport for the anchor only: plate dimensions,
        // glyphs and the interactive HUD retain their original aspect ratio.
        [
            (projected[0] * width as f32 / 640. - x as f32) * 640. / w as f32,
            (projected[1] * height as f32 / 480. - y as f32) * 480. / h as f32,
        ]
    }
}
