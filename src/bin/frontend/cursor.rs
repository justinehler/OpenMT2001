//! Original default, right-drag, pan, enabled-menu-hover and city-hover (states 4-7)
//! images. The native host owns cursor presentation; no OS cursor API enters shared
//! assets or simulation.
use crate::render_settings::{FrameLayout, UiFilter};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{archive::ArchiveIndex, texture::TextureSet};
use winit::{event_loop::ActiveEventLoop, window::CustomCursor};
struct Image {
    width: u16,
    height: u16,
    rgba: Vec<u8>,
    hotspot: [u16; 2],
}
/// Host cursor count: original states 0-7 (records 0-7 of the cursor collection).
pub const COUNT: usize = 8;

/// Host image for a UI widget's hover request. The base control defaults its
/// cursor field (+0x18) to state 1 (0x43e700); hover entry/exit applies that
/// field or state 0 at priority 1 (0x43e870). Buttons (0x42c940) and image
/// triggers, including radios (0x42f1e0), also request state 1 on pointer hit.
pub fn control_kind(hovered: bool) -> usize {
    if hovered { 3 } else { 0 }
}

/// Cursor-only bounds admission from 0x4342c0. Click routing retains its own
/// existing bounds; the original excludes horizontal edges and includes Y.
pub fn control_hover(bounds: [f32; 4], pointer: Option<[f32; 2]>) -> bool {
    let [l, t, r, b] = bounds;
    pointer.is_some_and(|[x, y]| x > l && x < r && y >= t && y <= b)
}
pub struct Images([Image; COUNT]);
impl Images {
    /// 0x439000 loads eight on-disk Windows cursors, in native state order.
    /// Their art and hotspots differ from the software GTD collection.
    pub fn load_hardware(installer: &std::path::Path) -> Result<Self, String> {
        let names = [
            "pointer", "rotate", "track", "hand", "block", "building", "people", "city",
        ];
        let images = names
            .into_iter()
            .map(|name| {
                let path = installer
                    .content_join("Standard/cursors")
                    .content_join(format!("mono_cursor_{name}.cur"));
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                Image::from_cur(&bytes)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self(
            images.try_into().map_err(|_| "hardware cursor count")?,
        ))
    }

    pub fn load(index: &ArchiveIndex, archive: &[u8]) -> Result<Self, String> {
        // Original004bd677 registers this collection in file order at6874f0.
        let entry = index
            .find("gamedata2/Cursors/textures.gtd")
            .ok_or("missing original cursors")?;
        let data = archive
            .get(entry.offset as usize..(entry.offset + entry.length) as usize)
            .ok_or("cursor collection outside archive")?;
        let set = TextureSet::parse(data).map_err(|e| e.to_string())?;
        // Host order keeps the first four city indices; states 4-7 follow in order.
        let images = [
            (0, 5, 1),
            (2, 8, 8),
            (3, 5, -1),
            (1, 8, 1),
            (4, 5, -1),
            (5, 5, -1),
            (6, 5, -1),
            (7, 5, -1),
        ]
        .into_iter()
        .map(|(i, hotspot_x, hotspot_y): (usize, u16, i8)| {
            // Original004391e0 sets dimensions from the registered image and
            // these hotspots;004390a0 subtracts them from pointer coordinates.
            let image = set.textures.get(i).ok_or("missing inspection cursor")?;
            // #712: 0x4ff8a7 skips conversion for this archived collection.
            let mut rgba = image.texels.to_vec();
            // Hotspot Y -1 (states 3-7): the image starts one pixel below the pointer.
            // Native custom cursors require a nonnegative hotspot, so prepend one clear row.
            let padded = hotspot_y < 0;
            if padded {
                let mut rows = vec![0; image.width as usize * 4];
                rows.extend(rgba);
                rgba = rows;
            }
            Ok(Image {
                width: u16::try_from(image.width).map_err(|_| "cursor width")?,
                height: u16::try_from(image.height + u32::from(padded))
                    .map_err(|_| "cursor height")?,
                rgba,
                hotspot: [hotspot_x, hotspot_y.max(0).unsigned_abs().into()],
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
        Ok(Self(images.try_into().map_err(|_| "cursor count")?))
    }
}

/// Size of the original's virtual UI space. With `HardwareCursor = false` the original
/// hides the OS pointer (0x438fd0) and 0x4390a0 draws the cursor quad in this space.
/// The host scales the image and hotspot per axis with the presented frame,
/// using the same rectangle as drawing and pointer input.
const UI_SPACE: [u32; 2] = [640, 480];

/// Clamp a display DPI scale factor into a safe, non-shrinking range.
/// Invalid or sub-1.0 scale factors fall back to 1.0 so cursors never shrink
/// below their native texel size.
pub fn sanitize_scale_factor(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.clamp(1.0, 4.0)
    } else {
        1.0
    }
}

/// Hardware cursor backing scale for `winit::window::CustomCursor::from_rgba`.
///
/// On Windows (`CreateIconIndirect`), X11 (`XcursorImage`), and Wayland
/// (`PhysicalSize/PhysicalPosition::to_logical(scale)`), `CustomCursor` takes
/// **physical pixels**, so a 32x32 `.cur` uploaded unscaled on a 2x HiDPI
/// display renders at 0.5x tiny size; scaling by `scale_factor` keeps the
/// cursor at its proper 32x32 logical size with crisp Retina detail.
///
/// On macOS, `winit 0.30`'s `CustomCursor` creates an `NSImage` whose logical
/// point size equals `(width, height)`, so 32x32 already renders at 32x32 pt
/// (64x64 Retina pixels) without doubling.
pub fn hardware_scale(scale_factor: f64, logical_points_api: bool) -> [f64; 2] {
    if logical_points_api {
        return [1.0, 1.0];
    }
    let s = sanitize_scale_factor(scale_factor);
    [s, s]
}

/// Per-axis scale of the software cursor in a window of `size` physical pixels.
/// At 1.0x DPI, hardware cursors stay at texel size, as loaded by 0x439000.
#[cfg(test)]
fn ui_scale(size: [u32; 2], hardware_cursor: bool, layout: FrameLayout) -> [f64; 2] {
    ui_scale_for_dpi(size, hardware_cursor, layout, 1.0, false)
}

/// DPI-aware per-axis scale for custom cursors in a window of `size` physical
/// pixels at display `scale_factor`.
pub fn ui_scale_for_dpi(
    size: [u32; 2],
    hardware_cursor: bool,
    layout: FrameLayout,
    scale_factor: f64,
    logical_points_api: bool,
) -> [f64; 2] {
    if size[0] == 0 || size[1] == 0 {
        return [1.0, 1.0];
    }
    if hardware_cursor {
        return hardware_scale(scale_factor, logical_points_api);
    }
    let [_, _, width, height] = crate::present::ui_rect(size, layout);
    [
        f64::from(width) / f64::from(UI_SPACE[0]),
        f64::from(height) / f64::from(UI_SPACE[1]),
    ]
}

impl Image {
    /// Decode the original single-image, 4-bit palette Windows CUR format.
    fn from_cur(bytes: &[u8]) -> Result<Self, String> {
        let word = |at| -> Result<u16, String> {
            Ok(u16::from_le_bytes(
                bytes
                    .get(at..at + 2)
                    .ok_or("truncated cursor")?
                    .try_into()
                    .unwrap(),
            ))
        };
        let dword = |at| -> Result<u32, String> {
            Ok(u32::from_le_bytes(
                bytes
                    .get(at..at + 4)
                    .ok_or("truncated cursor")?
                    .try_into()
                    .unwrap(),
            ))
        };
        if word(0)? != 0 || word(2)? != 2 || word(4)? != 1 {
            return Err("expected a single Windows cursor".into());
        }
        let at = dword(18)? as usize;
        let data = bytes.get(at..).ok_or("cursor image outside file")?;
        // All eight originals use a 40-byte DIB, 16 BGRA palette entries,
        // bottom-up XOR rows followed by bottom-up 1-bit transparency rows.
        let header = data.get(..104).ok_or("truncated cursor bitmap")?;
        let w = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let h = u32::from_le_bytes(header[8..12].try_into().unwrap()) / 2;
        if header[..4] != 40u32.to_le_bytes()
            || header[12..16] != [1, 0, 4, 0]
            || header[16..20] != [0; 4]
            || w == 0
            || h == 0
            || w > 256
            || h > 256
        {
            return Err("unsupported cursor bitmap".into());
        }
        let (w, h) = (w as usize, h as usize);
        let xor_stride = (w * 4).div_ceil(32) * 4;
        let and_stride = w.div_ceil(32) * 4;
        let pixels = data
            .get(104..104 + (xor_stride + and_stride) * h)
            .ok_or("truncated cursor rows")?;
        let hotspot = [word(10)?, word(12)?];
        if usize::from(hotspot[0]) >= w || usize::from(hotspot[1]) >= h {
            return Err("cursor hotspot outside image".into());
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in (0..h).rev() {
            for x in 0..w {
                let packed = pixels[y * xor_stride + x / 2];
                let color = usize::from(if x.is_multiple_of(2) {
                    packed >> 4
                } else {
                    packed & 15
                });
                let palette = &header[40 + color * 4..44 + color * 4];
                let clear =
                    pixels[xor_stride * h + y * and_stride + x / 8] & (0x80 >> (x % 8)) != 0;
                rgba.extend_from_slice(&[
                    palette[2],
                    palette[1],
                    palette[0],
                    if clear { 0 } else { 255 },
                ]);
            }
        }
        Ok(Self {
            width: w as u16,
            height: h as u16,
            rgba,
            hotspot,
        })
    }

    /// Magnify the source art without changing the displayed size or hotspot.
    /// The existing bilinear presentation resampling still uses the same final
    /// physical dimensions. MMPX runs only when the cursor set is rebuilt.
    fn filtered_scaled(&self, scale: [f64; 2], filter: UiFilter) -> Result<Self, String> {
        if filter == UiFilter::Original {
            return Ok(self.scaled(scale));
        }
        let width = self
            .width
            .checked_mul(2)
            .ok_or("MMPX cursor width overflow")?;
        let height = self
            .height
            .checked_mul(2)
            .ok_or("MMPX cursor height overflow")?;
        let enlarged = Self {
            width,
            height,
            rgba: openmt2001::mmpx::scale2x(
                u32::from(self.width),
                u32::from(self.height),
                &self.rgba,
            ),
            hotspot: self.hotspot.map(|coordinate| coordinate * 2),
        };
        Ok(enlarged.scaled(scale.map(|factor| factor / 2.0)))
    }

    /// Crisp nearest-neighbor scaling for pixel-art hardware cursors on HiDPI
    /// displays: keeps 1px outlines razor-sharp and preserves binary alpha
    /// (`0` / `255`) with zero blurry fringes at 1.5x, 2.0x, etc.
    fn scaled_nearest(&self, scale: [f64; 2]) -> Self {
        if scale == [1.0, 1.0] {
            return Self {
                width: self.width,
                height: self.height,
                rgba: self.rgba.clone(),
                hotspot: self.hotspot,
            };
        }
        let source = [u32::from(self.width), u32::from(self.height)];
        let size = [0, 1].map(|axis| {
            ((f64::from(source[axis]) * scale[axis]).round() as u32).clamp(1, u32::from(u16::MAX))
        });
        let stride = source[0] as usize * 4;
        let mut rgba = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
        for y in 0..size[1] {
            let sy =
                (((f64::from(y) + 0.5) / scale[1]).floor() as usize).min(source[1] as usize - 1);
            for x in 0..size[0] {
                let sx = (((f64::from(x) + 0.5) / scale[0]).floor() as usize)
                    .min(source[0] as usize - 1);
                let at = sy * stride + sx * 4;
                rgba.extend_from_slice(&self.rgba[at..at + 4]);
            }
        }
        let hotspot = [0, 1].map(|axis| {
            ((f64::from(self.hotspot[axis]) * scale[axis]).round() as u32).min(size[axis] - 1)
                as u16
        });
        Self {
            width: size[0] as u16,
            height: size[1] as u16,
            rgba,
            hotspot,
        }
    }

    /// HiDPI-aware scaling for on-disk hardware `.cur` images. At `1.0x` with
    /// `UiFilter::Original` the uploaded bytes and hotspot are bit-identical.
    fn scaled_hardware(&self, scale: [f64; 2], filter: UiFilter) -> Result<Self, String> {
        if filter == UiFilter::Mmpx2x {
            return self.filtered_scaled(scale, filter);
        }
        Ok(self.scaled_nearest(scale))
    }

    /// The image as the original's 2D path shows it at `scale`: bilinear samples at
    /// texel centres with clamped edges, interpolating straight RGBA like the
    /// fixed-function sampler, and the hotspot scaled with it.
    fn scaled(&self, scale: [f64; 2]) -> Self {
        if scale == [1.0, 1.0] {
            return Self {
                width: self.width,
                height: self.height,
                rgba: self.rgba.clone(),
                hotspot: self.hotspot,
            };
        }
        let source = [u32::from(self.width), u32::from(self.height)];
        let size = [0, 1].map(|axis| {
            ((f64::from(source[axis]) * scale[axis]).round() as u32).clamp(1, u32::from(u16::MAX))
        });
        // One source row or column per destination pixel: the two neighbours and the
        // weight of the second.
        let taps = |axis: usize| -> Vec<(usize, usize, f64)> {
            let last = source[axis] as usize - 1;
            (0..size[axis])
                .map(|i| {
                    let at = ((f64::from(i) + 0.5) / scale[axis] - 0.5).max(0.0);
                    let low = (at.floor() as usize).min(last);
                    let high = (low + 1).min(last);
                    (low, high, at - low as f64)
                })
                .collect()
        };
        let (columns, rows) = (taps(0), taps(1));
        let stride = source[0] as usize * 4;
        let texel =
            |x: usize, y: usize, channel: usize| f64::from(self.rgba[y * stride + x * 4 + channel]);
        let mut rgba = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
        for &(top, bottom, down) in &rows {
            for &(left, right, across) in &columns {
                for channel in 0..4 {
                    let upper = texel(left, top, channel) * (1.0 - across)
                        + texel(right, top, channel) * across;
                    let lower = texel(left, bottom, channel) * (1.0 - across)
                        + texel(right, bottom, channel) * across;
                    rgba.push((upper * (1.0 - down) + lower * down).round() as u8);
                }
            }
        }
        let hotspot = [0, 1].map(|axis| {
            ((f64::from(self.hotspot[axis]) * scale[axis]).round() as u32).min(size[axis] - 1)
                as u16
        });
        Self {
            width: size[0] as u16,
            height: size[1] as u16,
            rgba,
            hotspot,
        }
    }
}

/// Native cursors for the original hardware images. Software images use the
/// rendered overlay below. Hardware uploads retain their original texel size.
pub struct Cursors {
    images: Images,
    filter: UiFilter,
    scale: Option<[f64; 2]>,
    cursors: Vec<CustomCursor>,
}
impl Cursors {
    pub fn new(images: Images, filter: UiFilter) -> Self {
        Self {
            images,
            filter,
            scale: None,
            cursors: Vec::new(),
        }
    }
    pub fn set_filter(&mut self, filter: UiFilter) {
        if self.filter != filter {
            self.filter = filter;
            self.scale = None;
        }
    }
    /// Rebuilds the cursors for a window of `size` physical pixels at display
    /// `scale_factor`. Returns whether they changed, in which case the shown
    /// cursor has to be set again.
    pub fn update(
        &mut self,
        event_loop: &ActiveEventLoop,
        size: [u32; 2],
        hardware_cursor: bool,
        layout: FrameLayout,
        scale_factor: f64,
    ) -> Result<bool, String> {
        let scale = ui_scale_for_dpi(
            size,
            hardware_cursor,
            layout,
            scale_factor,
            cfg!(target_os = "macos"),
        );
        if self.scale == Some(scale) {
            return Ok(false);
        }
        self.cursors = self
            .images
            .0
            .iter()
            .map(|image| {
                let image = if hardware_cursor {
                    image.scaled_hardware(scale, self.filter)?
                } else {
                    image.filtered_scaled(scale, self.filter)?
                };
                let source = CustomCursor::from_rgba(
                    image.rgba,
                    image.width,
                    image.height,
                    image.hotspot[0],
                    image.hotspot[1],
                )
                .map_err(|e| e.to_string())?;
                Ok(event_loop.create_custom_cursor(source))
            })
            .collect::<Result<_, String>>()?;
        self.scale = Some(scale);
        Ok(true)
    }
    pub fn get(&self, kind: usize) -> Option<&CustomCursor> {
        self.cursors.get(kind)
    }
}
#[cfg(test)]
mod tests {
    use super::{FrameLayout, Image, UiFilter, ui_scale};

    #[test]
    fn close_panel_cursor_uses_the_shared_widget_hover_rule() {
        let close_panel = [4.8, 4.8, 28.8, 28.8];
        assert_eq!(
            super::control_kind(super::control_hover(close_panel, Some([16., 16.]))),
            3
        );
        for point in [None, Some([40., 16.]), Some([4.8, 16.]), Some([28.8, 16.])] {
            assert_eq!(
                super::control_kind(super::control_hover(close_panel, point)),
                0
            );
        }
        for y in [4.8, 28.8] {
            assert_eq!(
                super::control_kind(super::control_hover(close_panel, Some([16., y]))),
                3
            );
        }
    }

    #[test]
    fn frame_layout_cursor_scales_per_axis() {
        assert_eq!(
            ui_scale([1920, 1080], false, FrameLayout::Stretch),
            [3., 2.25]
        );
        assert_eq!(
            ui_scale([1920, 1080], false, FrameLayout::Pillarbox),
            [2.25, 2.25]
        );
        for window in [[640, 480], [1024, 768], [1280, 960]] {
            assert_eq!(
                ui_scale(window, false, FrameLayout::Stretch),
                ui_scale(window, false, FrameLayout::Pillarbox)
            );
        }
    }

    #[test]
    fn archived_cursor_loader_preserves_stored_rgba() {
        // #712: 0x4bd550 loads this bank through 0x4ff880's cache-hit path.
        let stored = [24, 56, 198, 128];
        let mut archive = 8u32.to_le_bytes().to_vec();
        for _ in 0..8 {
            let mut record = [0u32; 14];
            record[1] = 1;
            record[2] = 1;
            record[3] = 1f32.to_bits();
            record[4] = 1f32.to_bits();
            for word in record {
                archive.extend(word.to_le_bytes());
            }
            archive.extend(stored);
        }
        let index = openmt2001::archive::ArchiveIndex {
            header_words: [0; 8],
            version: 3,
            header_flags: 0,
            entries: vec![openmt2001::archive::ArchiveEntry {
                path: "gamedata2/Cursors/textures.gtd".into(),
                offset: 0,
                length: archive.len() as u64,
                metadata: [0; 13],
            }],
        };
        let images = super::Images::load(&index, &archive).unwrap();
        for (i, image) in images.0.iter().enumerate() {
            assert_eq!(image.width, 1);
            assert_eq!(image.height, if [0, 1, 3].contains(&i) { 1 } else { 2 });
            assert_eq!(&image.rgba[image.rgba.len() - 4..], stored);
            assert!(image.rgba[..image.rgba.len() - 4].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn original_cursor_upload_bytes_are_unchanged() {
        let source = image(5, 3, [2, 2], [1, 1], [2, 1]);
        for scale in [[1.0, 1.0], [2.0, 2.0], [1.5, 2.25]] {
            let original = source.scaled(scale);
            let filtered = source.filtered_scaled(scale, UiFilter::Original).unwrap();
            assert_eq!(filtered.rgba, original.rgba);
            assert_eq!(
                (filtered.width, filtered.height),
                (original.width, original.height)
            );
            assert_eq!(filtered.hotspot, original.hotspot);
        }
    }

    #[test]
    fn mmpx_cursor_preserves_display_dimensions_and_hotspot() {
        let source = image(5, 3, [2, 2], [1, 1], [2, 1]);
        for scale in [[1.0, 1.0], [2.0, 2.0], [1.5, 2.25]] {
            let original = source.scaled(scale);
            let filtered = source.filtered_scaled(scale, UiFilter::Mmpx2x).unwrap();
            assert_eq!(
                (filtered.width, filtered.height),
                (original.width, original.height)
            );
            assert_eq!(filtered.hotspot, original.hotspot);
        }
        let filtered = source
            .filtered_scaled([2.0, 2.0], UiFilter::Mmpx2x)
            .unwrap();
        assert_eq!(filtered.rgba, openmt2001::mmpx::scale2x(5, 3, &source.rgba));
        assert!(
            filtered
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 0 || pixel[3] == 255)
        );
    }

    /// A `width`x`height` image, clear except for an opaque white `lit` rectangle
    /// starting at `at`.
    fn image(width: u16, height: u16, lit: [u16; 2], at: [u16; 2], hotspot: [u16; 2]) -> Image {
        let mut rgba = vec![0; usize::from(width) * usize::from(height) * 4];
        for y in at[1]..at[1] + lit[1] {
            for x in at[0]..at[0] + lit[0] {
                let i = (usize::from(y) * usize::from(width) + usize::from(x)) * 4;
                rgba[i..i + 4].copy_from_slice(&[255; 4]);
            }
        }
        Image {
            width,
            height,
            rgba,
            hotspot,
        }
    }

    /// Width and height of the pixels at least half opaque.
    fn lit_span(image: &Image) -> [u32; 2] {
        let (mut low, mut high) = ([u32::MAX; 2], [0; 2]);
        for (i, pixel) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] >= 128 {
                let at = [
                    i as u32 % u32::from(image.width),
                    i as u32 / u32::from(image.width),
                ];
                for axis in 0..2 {
                    low[axis] = low[axis].min(at[axis]);
                    high[axis] = high[axis].max(at[axis]);
                }
            }
        }
        [0, 1].map(|axis| high[axis] + 1 - low[axis])
    }

    #[test]
    fn software_cursor_scale_is_unchanged_at_four_by_three() {
        assert_eq!(
            ui_scale([640, 480], false, FrameLayout::Pillarbox),
            [1.0, 1.0]
        );
        assert_eq!(
            ui_scale([1024, 768], false, FrameLayout::Pillarbox),
            [1.6, 1.6]
        );
        assert_eq!(
            ui_scale([1280, 960], false, FrameLayout::Pillarbox),
            [2.0, 2.0]
        );
        // Hardware cursors keep their on-disk dimensions.
        assert_eq!(
            ui_scale([1024, 768], true, FrameLayout::Pillarbox),
            [1.0, 1.0]
        );
        // A minimised window keeps whatever cursors it has at texel size.
        assert_eq!(ui_scale([0, 0], false, FrameLayout::Pillarbox), [1.0, 1.0]);
        assert_eq!(
            ui_scale([0, 480], false, FrameLayout::Pillarbox),
            [1.0, 1.0]
        );
        assert_eq!(
            ui_scale([640, 0], false, FrameLayout::Pillarbox),
            [1.0, 1.0]
        );
    }

    #[test]
    fn pillarbox_cursor_follows_the_four_by_three_frame_axes() {
        for (window, expected) in [
            ([1280, 480], 1.0),
            ([1920, 1080], 2.25),
            ([3440, 1440], 3.0),
            ([3840, 2160], 4.5),
        ] {
            assert_eq!(
                ui_scale(window, false, FrameLayout::Pillarbox),
                [expected; 2],
                "{window:?}"
            );
        }
        // The rectangle retains subpixel dimensions; each axis uses its own scale.
        let scale = ui_scale([1920, 1079], false, FrameLayout::Pillarbox);
        assert_eq!(scale[1], 1079. / 480.);
        assert!((scale[0] - scale[1]).abs() < 0.0000001);
    }

    #[test]
    fn scaled_cursor_size_hotspot_and_lit_span_follow_the_ui_scale() {
        // Block cursor: 36x35 record plus the clear row for hotspot (5,-1), about 30x30
        // lit texels. Arrow: hotspot (5,1), 12x16 lit texels.
        let block = image(36, 36, [30, 30], [3, 3], [5, 0]);
        let arrow = image(32, 32, [12, 16], [4, 1], [5, 1]);
        for (window, block_size, block_hotspot, block_lit, arrow_hotspot, arrow_lit) in [
            ([640, 480], [36, 36], [5, 0], [30, 30], [5, 1], [12, 16]),
            ([1024, 768], [58, 58], [8, 0], [48, 48], [8, 2], [20, 25]),
            ([1280, 960], [72, 72], [10, 0], [60, 60], [10, 2], [24, 32]),
            ([1920, 1080], [81, 81], [11, 0], [67, 67], [11, 2], [27, 36]),
        ] {
            let scale = ui_scale(window, false, FrameLayout::Pillarbox);
            let scaled = block.scaled(scale);
            assert_eq!([scaled.width, scaled.height], block_size, "{window:?}");
            assert_eq!(scaled.hotspot, block_hotspot, "{window:?}");
            assert_eq!(lit_span(&scaled), block_lit, "{window:?}");
            // The padded row stays clear, so the image still starts below the pointer.
            assert!(
                scaled.rgba[..usize::from(scaled.width) * 4]
                    .iter()
                    .all(|&v| v == 0)
            );
            let scaled = arrow.scaled(scale);
            assert_eq!(scaled.hotspot, arrow_hotspot, "{window:?}");
            assert_eq!(lit_span(&scaled), arrow_lit, "{window:?}");
        }
        // At 640x480 the image is the original texels unchanged.
        assert_eq!(
            block
                .scaled(ui_scale([640, 480], false, FrameLayout::Pillarbox))
                .rgba,
            block.rgba
        );
    }

    #[test]
    fn exact_integer_scale_keeps_solid_texels_solid() {
        let scaled = image(4, 4, [2, 2], [1, 1], [1, 1]).scaled([2.0, 2.0]);
        let alpha = |x: usize, y: usize| scaled.rgba[(y * 8 + x) * 4 + 3];
        // Texel (1,1) covers destination (2..4, 2..4); its inner pixels stay opaque.
        assert_eq!(alpha(3, 3), 255);
        assert_eq!(alpha(4, 4), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(7, 7), 0);
    }

    #[test]
    #[ignore = "requires original pan cursor oracle and archive"]
    fn matches_native_pan_cursor() {
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = openmt2001::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let images = super::Images::load(&directory, &archive).unwrap();
        let b = read("OPENMT2001_NATIVE_PAN_CURSORS");
        assert_eq!(&b[..8], b"MTCURS01");
        let w = |at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        assert_eq!(w(8), 3);
        assert_eq!(b.len(), 72);
        let i = &images.0[2];
        assert_eq!(w(52), 3);
        assert_eq!(u32::from(i.width), w(56));
        assert_eq!(u32::from(i.height), w(60) + 1);
        assert_eq!(u32::from(i.hotspot[0]), w(64));
        assert_eq!(w(68), u32::MAX);
        assert_eq!(i.hotspot[1], 0);
        assert!(i.rgba[..usize::from(i.width) * 4].iter().all(|&v| v == 0));
    }
    #[test]
    #[ignore = "requires original archive"]
    fn city_hover_cursors_use_records_four_to_seven_one_row_below_the_pointer() {
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = openmt2001::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let entry = directory.find("gamedata2/Cursors/textures.gtd").unwrap();
        let set = openmt2001::texture::TextureSet::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        let images = super::Images::load(&directory, &archive).unwrap();
        for record in 4..8 {
            let texture = &set.textures[record];
            let image = &images.0[record];
            assert_eq!(u32::from(image.width), texture.width);
            // Hotspot (5,-1): one clear row above the record's own pixels.
            assert_eq!(u32::from(image.height), texture.height + 1);
            assert_eq!(image.hotspot, [5, 0]);
            let row = usize::from(image.width) * 4;
            assert!(image.rgba[..row].iter().all(|&v| v == 0));
            // #712: cursor collection cache hits preserve the archived bytes.
            assert_eq!(image.rgba[row..], texture.texels[..]);
        }
    }
    #[test]
    #[ignore = "requires original archive and native cursor setter observations"]
    fn matches_native_inspection_cursor() {
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let directory = openmt2001::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let images = super::Images::load(&directory, &archive).unwrap();
        let fixture = read("OPENMT2001_NATIVE_INSPECTION_CURSOR");
        assert_eq!(&fixture[..8], b"MTCURS01");
        let word = |at| u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
        assert_eq!(word(8), 2);
        assert_eq!(fixture.len(), 52);
        for (i, image) in images.0.iter().take(2).enumerate() {
            let at = 12 + i * 20;
            assert_eq!(word(at), [0, 2][i]);
            assert_eq!(
                [
                    u32::from(image.width),
                    u32::from(image.height),
                    u32::from(image.hotspot[0]),
                    u32::from(image.hotspot[1])
                ],
                std::array::from_fn(|j| word(at + 4 + j * 4))
            );
        }
    }
}

/// The original 0x439060 software path submits the selected GTD quad last,
/// in 640x480 UI coordinates. Keep this in the rendered frame, not the OS.
pub struct Software {
    scenes: Vec<openmt2001::render::PreparedScene>,
}
impl Software {
    pub fn new(images: &Images, renderer: &openmt2001::render::Renderer) -> Result<Self, String> {
        let scenes = images
            .0
            .iter()
            .map(|image| {
                let mut surface = crate::ui::Surface {
                    vertices: Vec::new(),
                    alpha: Vec::new(),
                    width: u32::from(image.width),
                    height: u32::from(image.height),
                    pixels: image.rgba.clone(),
                };
                let [x, y] = image.hotspot.map(|v| -f32::from(v));
                surface.quad(
                    [
                        [x, y],
                        [x, y + f32::from(image.height)],
                        [x + f32::from(image.width), y + f32::from(image.height)],
                        [x + f32::from(image.width), y],
                    ],
                    [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    [0xffffffff; 4],
                );
                renderer.prepare(&[surface.draw()], Self::projection([0.; 2]), None)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { scenes })
    }
    fn projection([x, y]: [f32; 2]) -> [f32; 16] {
        [
            2. / 640.,
            0.,
            0.,
            0.,
            0.,
            -2. / 480.,
            0.,
            0.,
            0.,
            0.,
            1.,
            0.,
            -1. + x * 2. / 640.,
            1. - y * 2. / 480.,
            0.,
            1.,
        ]
    }
    fn widescreen_projection([x, y]: [f32; 2], target: [u32; 2]) -> [f32; 16] {
        let [tw, th] = target.map(|v| v.max(1) as f32);
        let [ux, uy, uw, uh] =
            openmt2001::render::aspect_ui_viewport(target[0].max(1), target[1].max(1))
                .map(|v| v as f32);
        let sx = uw / 640.;
        let sy = uh / 480.;
        [
            2. * sx / tw,
            0.,
            0.,
            0.,
            0.,
            -2. * sy / th,
            0.,
            0.,
            0.,
            0.,
            1.,
            0.,
            -1. + 2. * (ux + x * sx) / tw,
            1. - 2. * (uy + y * sy) / th,
            0.,
            1.,
        ]
    }
    pub fn draw(
        &self,
        renderer: &openmt2001::render::Renderer,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        kind: usize,
        pointer: [f32; 2],
    ) -> Result<(), String> {
        if let Some(scene) = self.scenes.get(kind) {
            renderer.update_camera(scene, 0, Self::projection(pointer), None)?;
            renderer.draw_overlay(color, depth, scene);
        }
        Ok(())
    }
    /// Draw the software cursor across the full widescreen target while keeping
    /// its size locked to the centred 4:3 UI scale so it remains crisp, square,
    /// and visible inside the left/right widescreen wings.
    pub fn draw_widescreen(
        &self,
        renderer: &mut openmt2001::render::Renderer,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        kind: usize,
        pointer: [f32; 2],
        target: [u32; 2],
    ) -> Result<(), String> {
        if let Some(scene) = self.scenes.get(kind) {
            renderer.update_camera(scene, 0, Self::widescreen_projection(pointer, target), None)?;
            renderer.draw_full_window_overlay(color, depth, scene);
        }
        Ok(())
    }
    /// Physical pixel rectangle `[left, top, width, height]` of a software
    /// cursor quad when drawn on a `target` framebuffer with `layout`.
    /// The hotspot maps directly onto the physical pointer coordinate.
    pub fn physical_rect(
        image_size: [u16; 2],
        hotspot: [u16; 2],
        pointer_ui: [f32; 2],
        target: [u32; 2],
        layout: FrameLayout,
    ) -> [f32; 4] {
        let [ux, uy, uw, uh] = crate::present::ui_rect(target, layout);
        let sx = uw / 640.;
        let sy = uh / 480.;
        let left = ux + (pointer_ui[0] - f32::from(hotspot[0])) * sx;
        let top = uy + (pointer_ui[1] - f32::from(hotspot[1])) * sy;
        [
            left,
            top,
            f32::from(image_size[0]) * sx,
            f32::from(image_size[1]) * sy,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    System,
    Hardware(usize),
    Software(usize),
}
/// Show a desktop pointer outside the focused client, including its black bars.
/// 0x4c6960 similarly restores the OS pointer for non-client mouse movement.
pub fn presentation(
    hardware: bool,
    focused: bool,
    pointer: Option<[f32; 2]>,
    kind: Option<usize>,
) -> Presentation {
    match (focused, pointer, kind) {
        (true, Some(_), Some(kind)) if hardware => Presentation::Hardware(kind),
        (true, Some(_), Some(kind)) => Presentation::Software(kind),
        _ => Presentation::System,
    }
}

/// Map physical client coordinates to the cursor's virtual UI space.
/// In `Widescreen`, positions across the entire window (including the left and
/// right widescreen wings) stay admitted in square 4:3-scaled UI coordinates so
/// the custom game cursor never drops to the OS arrow while picking in the wings.
pub fn pointer(position: [f64; 2], size: [u32; 2], layout: FrameLayout) -> Option<[f32; 2]> {
    let [x, y, width, height] = crate::present::ui_rect(size, layout);
    let [px, py] = position.map(|v| v as f32);
    if width <= 0. || height <= 0. {
        return None;
    }
    if layout == FrameLayout::Widescreen {
        let [win_w, win_h] = size.map(|v| v as f32);
        if px < 0. || py < 0. || px >= win_w || py >= win_h {
            return None;
        }
        return Some([(px - x) * 640. / width, (py - y) * 480. / height]);
    }
    let beyond = if layout == FrameLayout::Aspect {
        px > x + width || py > y + height
    } else {
        px >= x + width || py >= y + height
    };
    if px < x || py < y || beyond {
        return None;
    }
    Some([(px - x) * 640. / width, (py - y) * 480. / height])
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    #[test]
    fn frame_layout_aspect_cursor_has_square_scale_and_rejects_the_world_margins() {
        assert_eq!(
            ui_scale([1920, 1080], false, FrameLayout::Aspect),
            [2.25, 2.25]
        );
        assert_eq!(
            pointer([240., 540.], [1920, 1080], FrameLayout::Aspect),
            Some([0., 240.])
        );
        assert_eq!(
            pointer([1680., 540.], [1920, 1080], FrameLayout::Aspect),
            Some([640., 240.])
        );
        assert_eq!(
            pointer([100., 540.], [1920, 1080], FrameLayout::Aspect),
            None
        );
    }
    #[test]
    fn frame_layout_widescreen_cursor_stays_square_and_tracks_full_viewport_including_wings() {
        for (window, expected_scale) in [
            ([1024, 768], [1.6, 1.6]),
            ([1440, 900], [1.875, 1.875]),
            ([1920, 1080], [2.25, 2.25]),
            ([2560, 1440], [3.0, 3.0]),
            ([3440, 1440], [3.0, 3.0]),
        ] {
            assert_eq!(
                ui_scale(window, false, FrameLayout::Widescreen),
                expected_scale,
                "{window:?}"
            );
        }
        // Retina 14" MacBook Pro (3024x1964): whole-pixel 2619x1964 UI canvas
        // stays square to within 1/2619 (< 0.05%).
        let retina_scale = ui_scale([3024, 1964], false, FrameLayout::Widescreen);
        assert!((retina_scale[0] - retina_scale[1]).abs() < 0.002);
        // Left/right wings stay active (unlike Aspect) and project back to the exact physical pixel.
        for window in [
            [1440, 900],
            [3024, 1964],
            [1920, 1080],
            [2560, 1440],
            [3440, 1440],
            [1024, 768],
        ] {
            let [ux, _, uw, _] = crate::present::ui_rect(window, FrameLayout::Widescreen);
            let right_ui = (ux + uw).min(window[0] as f32 - 1.);
            for px in [10., ux, ux + uw * 0.5, right_ui, window[0] as f32 - 10.] {
                let py = window[1] as f32 * 0.5;
                let pt = pointer(
                    [f64::from(px), f64::from(py)],
                    window,
                    FrameLayout::Widescreen,
                )
                .expect("in-window widescreen cursor must stay active");
                let m = Software::widescreen_projection(pt, window);
                // Origin (0,0) of cursor quad maps to the exact physical pixel (px, py).
                let ndc_x = m[12];
                let ndc_y = m[13];
                let out_x = (ndc_x + 1.) * 0.5 * window[0] as f32;
                let out_y = (1. - ndc_y) * 0.5 * window[1] as f32;
                assert!((out_x - px).abs() < 1e-3, "{window:?} px={px} -> {out_x}");
                assert!((out_y - py).abs() < 1e-3, "{window:?} py={py} -> {out_y}");
            }
            assert_eq!(pointer([-1., 100.], window, FrameLayout::Widescreen), None);
            assert_eq!(
                pointer(
                    [f64::from(window[0]), 100.],
                    window,
                    FrameLayout::Widescreen
                ),
                None
            );
        }
    }
    #[test]
    fn frame_layout_integer_cursor_uses_exact_integer_scale_and_rejects_border() {
        assert_eq!(
            ui_scale([1920, 1080], false, FrameLayout::Integer),
            [2., 2.]
        );
        assert_eq!(
            ui_scale([2560, 1440], false, FrameLayout::Integer),
            [3., 3.]
        );
        assert_eq!(
            ui_scale([3840, 2160], false, FrameLayout::Integer),
            [4., 4.]
        );
        assert_eq!(
            pointer([320., 60.], [1920, 1080], FrameLayout::Integer),
            Some([0., 0.])
        );
        assert_eq!(
            pointer([960., 540.], [1920, 1080], FrameLayout::Integer),
            Some([320., 240.])
        );
        assert_eq!(
            pointer([319., 540.], [1920, 1080], FrameLayout::Integer),
            None
        );
        assert_eq!(
            pointer([960., 59.], [1920, 1080], FrameLayout::Integer),
            None
        );
        assert_eq!(
            pointer([1600., 540.], [1920, 1080], FrameLayout::Integer),
            None
        );
    }
    #[test]
    fn flag_selects_cursor_owner_and_focus_or_leaving_restores_system_pointer() {
        for kind in 0..COUNT {
            assert_eq!(
                presentation(true, true, Some([20.; 2]), Some(kind)),
                Presentation::Hardware(kind)
            );
            assert_eq!(
                presentation(false, true, Some([20.; 2]), Some(kind)),
                Presentation::Software(kind)
            );
            for flag in [false, true] {
                assert_eq!(
                    presentation(flag, false, Some([20.; 2]), Some(kind)),
                    Presentation::System
                );
                assert_eq!(
                    presentation(flag, true, None, Some(kind)),
                    Presentation::System
                );
                assert_eq!(
                    presentation(flag, true, Some([20.; 2]), None),
                    Presentation::System
                );
            }
        }
        use FrameLayout::{Pillarbox, Stretch};
        for layout in [Stretch, Pillarbox] {
            assert_eq!(
                pointer([960., 540.], [1920, 1080], layout),
                Some([320., 240.])
            );
            assert_eq!(pointer([0., 0.], [0, 0], layout), None);
        }
        assert_eq!(pointer([0., 540.], [1920, 1080], Pillarbox), None);
        // Stretch has no bars: the window edge is the UI edge on both axes.
        assert_eq!(pointer([0., 540.], [1920, 1080], Stretch), Some([0., 240.]));
        assert_eq!(
            pointer([1440., 270.], [1920, 1080], Stretch),
            Some([480., 120.])
        );
    }
    #[test]
    fn decodes_palette_transparency_bottom_up_rows_and_hardware_hotspot() {
        let mut bytes = vec![0; 22 + 104 + 16];
        bytes[2..4].copy_from_slice(&2u16.to_le_bytes());
        bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&1u16.to_le_bytes());
        bytes[18..22].copy_from_slice(&22u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&40u32.to_le_bytes());
        bytes[26..30].copy_from_slice(&2u32.to_le_bytes());
        bytes[30..34].copy_from_slice(&4u32.to_le_bytes());
        bytes[34..38].copy_from_slice(&[1, 0, 4, 0]);
        bytes[22 + 44..22 + 48].copy_from_slice(&[3, 2, 1, 0]);
        bytes[126] = 0x10; // bottom: palette 1, palette 0.
        bytes[130] = 0x01; // top: palette 0, palette 1.
        bytes[138] = 0x80; // top left transparent.
        let image = Image::from_cur(&bytes).unwrap();
        assert_eq!(image.hotspot, [1, 0]);
        assert_eq!([image.width, image.height], [2, 2]);
        assert_eq!(
            image.rgba,
            [0, 0, 0, 0, 1, 2, 3, 255, 1, 2, 3, 255, 0, 0, 0, 255]
        );
        assert!(Image::from_cur(&bytes[..130]).is_err());
        bytes[10..12].copy_from_slice(&2u16.to_le_bytes());
        assert!(Image::from_cur(&bytes).is_err());
    }

    #[test]
    fn hidpi_hardware_cursor_scales_crisply_across_1x_1_5x_and_2x_without_shrinking() {
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 4..20 {
            for x in 4..16 {
                let i = (y * 32 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let cursor = Image {
            width: 32,
            height: 32,
            rgba,
            hotspot: [7, 12],
        };

        // 1.0x Original 1024x768 must remain bit-identical.
        assert_eq!(
            ui_scale_for_dpi([1024, 768], true, FrameLayout::Stretch, 1.0, false),
            [1.0, 1.0]
        );
        let original = cursor
            .scaled_hardware([1.0, 1.0], UiFilter::Original)
            .unwrap();
        assert_eq!([original.width, original.height], [32, 32]);
        assert_eq!(original.hotspot, [7, 12]);
        assert_eq!(original.rgba, cursor.rgba);

        // 1.5x (Windows 150%) and 2.0x (Retina / 200%) physical-pixel APIs scale
        // dimensions and hotspots proportionally with crisp binary alpha.
        for (scale_factor, expected_dim, expected_hotspot) in [
            (1.0_f64, [32, 32], [7, 12]),
            (1.5_f64, [48, 48], [11, 18]),
            (2.0_f64, [64, 64], [14, 24]),
        ] {
            for layout in [FrameLayout::Stretch, FrameLayout::Widescreen] {
                let window = [
                    (1024.0 * scale_factor).round() as u32,
                    (768.0 * scale_factor).round() as u32,
                ];
                let scale = ui_scale_for_dpi(window, true, layout, scale_factor, false);
                assert_eq!(
                    scale,
                    [scale_factor, scale_factor],
                    "{layout:?} {scale_factor}"
                );
                let scaled = cursor.scaled_hardware(scale, UiFilter::Original).unwrap();
                assert_eq!([scaled.width, scaled.height], expected_dim);
                assert_eq!(scaled.hotspot, expected_hotspot);
                assert!(
                    scaled
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|px| px[3] == 0 || px[3] == 255),
                    "hardware nearest scaling must preserve crisp binary alpha at {scale_factor}x"
                );
            }
        }

        // Exact 2x MMPX hardware cursor produces crisp 64x64 with doubled hotspot.
        let mmpx_2x = cursor
            .scaled_hardware([2.0, 2.0], UiFilter::Mmpx2x)
            .unwrap();
        assert_eq!([mmpx_2x.width, mmpx_2x.height], [64, 64]);
        assert_eq!(mmpx_2x.hotspot, [14, 24]);

        // Logical-point APIs (macOS NSCursor) stay 1.0x so macOS does not double-size to 64pt.
        assert_eq!(
            ui_scale_for_dpi([3024, 1964], true, FrameLayout::Widescreen, 2.0, true),
            [1.0, 1.0]
        );
        // Invalid or sub-1.0 scale factors safely clamp to 1.0.
        for bad in [0.0, -2.0, 0.5, f64::NAN, f64::INFINITY] {
            assert_eq!(sanitize_scale_factor(bad), 1.0);
        }
    }

    #[test]
    fn software_cursor_size_and_hotspot_match_hidpi_scale_factors_in_stretch_and_widescreen() {
        // Logical 1024x768 (4:3 Stretch) and logical 1280x800 (16:10 Widescreen)
        // across 1.0x, 1.5x, and 2.0x display scale factors must keep identical
        // logical cursor sizes and map the hotspot onto the exact physical pointer.
        let cursor_size = [32u16, 32u16];
        let hotspot = [5u16, 1u16];

        for (layout, logical) in [
            (FrameLayout::Stretch, [1024u32, 768u32]),
            (FrameLayout::Widescreen, [1280u32, 800u32]),
        ] {
            let mut baseline_logical_size: Option<[f32; 2]> = None;
            for scale_factor in [1.0f64, 1.5, 2.0] {
                let physical = [
                    (f64::from(logical[0]) * scale_factor).round() as u32,
                    (f64::from(logical[1]) * scale_factor).round() as u32,
                ];
                let scale = ui_scale_for_dpi(physical, false, layout, scale_factor, false);
                // Logical cursor scale = physical scale / scale_factor stays constant (no 0.5x shrink!).
                let px = [f64::from(physical[0]) * 0.37, f64::from(physical[1]) * 0.42];
                let pt_ui = pointer(px, physical, layout).unwrap();
                let [left, top, width, height] =
                    Software::physical_rect(cursor_size, hotspot, pt_ui, physical, layout);
                let logical_w = width / scale_factor as f32;
                let logical_h = height / scale_factor as f32;
                if let Some([base_w, base_h]) = baseline_logical_size {
                    assert!(
                        (logical_w - base_w).abs() < 0.1,
                        "{layout:?} {scale_factor}x width drift: {logical_w} vs {base_w}"
                    );
                    assert!(
                        (logical_h - base_h).abs() < 0.1,
                        "{layout:?} {scale_factor}x height drift: {logical_h} vs {base_h}"
                    );
                } else {
                    baseline_logical_size = Some([logical_w, logical_h]);
                }
                // Hotspot physical pixel equals the exact pointer coordinate.
                let hs_x = left + f32::from(hotspot[0]) * scale[0] as f32;
                let hs_y = top + f32::from(hotspot[1]) * scale[1] as f32;
                assert!(
                    (hs_x - px[0] as f32).abs() < 0.01,
                    "{layout:?} {scale_factor}x hotspot x: {hs_x} vs {}",
                    px[0]
                );
                assert!(
                    (hs_y - px[1] as f32).abs() < 0.01,
                    "{layout:?} {scale_factor}x hotspot y: {hs_y} vs {}",
                    px[1]
                );
            }
        }

        // Retina 14" MacBook Pro (3024x1964 @ 2.0x Widescreen) keeps square cursor
        // proportions and exact hotspot placement in both centre UI and wings.
        let retina = [3024u32, 1964u32];
        let scale = ui_scale_for_dpi(retina, false, FrameLayout::Widescreen, 2.0, true);
        assert!(scale[0] > 4.0 && scale[1] > 4.0);
        for px in [[40.0, 982.0], [1512.0, 982.0], [2980.0, 982.0]] {
            let pt_ui = pointer(px, retina, FrameLayout::Widescreen).unwrap();
            let [left, top, width, height] = Software::physical_rect(
                cursor_size,
                hotspot,
                pt_ui,
                retina,
                FrameLayout::Widescreen,
            );
            assert!((width - height).abs() < 0.1);
            let hs_x = left + f32::from(hotspot[0]) * scale[0] as f32;
            let hs_y = top + f32::from(hotspot[1]) * scale[1] as f32;
            assert!((hs_x - px[0] as f32).abs() < 0.01);
            assert!((hs_y - px[1] as f32).abs() < 0.01);
        }
    }
}

#[cfg(test)]
mod hardware_asset_tests {
    #[test]
    #[ignore = "requires original installer cursors"]
    fn original_hardware_images_keep_file_hotspots_in_host_state_order() {
        let parameters = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameters.parent().unwrap().parent().unwrap();
        let images = super::Images::load_hardware(installer).unwrap();
        for (image, hotspot) in images.0.iter().zip([
            [0, 0],
            [7, 12],
            [12, 12],
            [3, 0],
            [0, 0],
            [0, 0],
            [0, 0],
            [0, 0],
        ]) {
            assert_eq!([image.width, image.height], [32, 32]);
            assert_eq!(image.hotspot, hotspot);
            assert!(
                image
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] == 255)
            );
            assert!(
                image
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] == 0)
            );
        }
    }
}
