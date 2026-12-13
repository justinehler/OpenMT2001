//! Native UI surfaces; original asset parsing stays in shared core modules.
#[path = "ui/text_entry.rs"]
mod text_entry;
#[path = "ui/text_field.rs"]
pub mod text_field;
use openmt2001::{
    render::{SurfaceMode, TexturedDraw},
    texture::TextureRecord,
};
pub use text_entry::{text_entry, text_entry_style0};

/// Render-side model frame shared by the main and comparison owners.
/// 0x43bce0 takes one step per interface pass; 0x41fc80 activates at frame 9.
#[derive(Clone, Copy)]
pub struct PanelTransition {
    frame: usize,
}
impl Default for PanelTransition {
    fn default() -> Self {
        Self::settled(true)
    }
}
impl PanelTransition {
    pub fn settled(open: bool) -> Self {
        Self {
            frame: if open { 9 } else { 0 },
        }
    }
    pub fn frame(self) -> usize {
        self.frame
    }
    pub fn advance(&mut self, open: bool) -> bool {
        let previous = self.frame;
        if open && self.frame < 9 {
            self.frame += 1;
        } else if !open && self.frame > 0 {
            self.frame -= 1;
        }
        self.frame != previous
    }
    pub fn body_active(self, open: bool) -> bool {
        open && self.frame == 9
    }
}

/// Most 50 Hz services (0.5 s) one redraw replays for a held arrow, so a
/// stalled frame, or a counter reset under the hold, cannot run a value away.
pub const HELD_CATCH_UP_TICKS: u32 = 25;

/// Original 443360 mode 4: pulse on press, skip held counts 1..=10,
/// then pulse on every input service. Release and cancellation are silent.
#[derive(Clone, Copy, Default)]
pub struct ButtonRepeat {
    count: u8,
}
impl ButtonRepeat {
    pub fn active(&self) -> bool {
        self.count != 0
    }
    pub fn press(&mut self) {
        self.count = 1;
    }
    pub fn cancel(&mut self) {
        self.count = 0;
    }
    /// The pressed control retains pointer capture, including the repeat delay.
    pub fn is_active(&self) -> bool {
        self.count != 0
    }
    pub fn held(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }
        let pulse = self.count > openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS;
        self.count = self.count.saturating_add(1);
        pulse
    }
}

pub use openmt2001::human_dialog::integer_money;

#[test]
#[ignore = "requires original integer currency observations"]
fn matches_native_integer_currency() {
    let data = std::fs::read(openmt2001::fixtures::path("NATIVE_INTEGER_CURRENCY")).unwrap();
    assert_eq!(&data[..8], b"MTICUR01");
    let word = |at| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let mut at = 12;
    for case in 0..word(8) {
        let value = word(at) as i32;
        let suffix = word(at + 4) != 0;
        let size = word(at + 8) as usize;
        at += 12;
        let symbol = data[at..at + size]
            .iter()
            .map(|b| b - 32)
            .collect::<Vec<_>>();
        at += size;
        let size = word(at) as usize;
        at += 4;
        let expected = data[at..at + size]
            .iter()
            .map(|b| b - 32)
            .collect::<Vec<_>>();
        at += size;
        assert_eq!(
            integer_money(value, &symbol, suffix),
            expected,
            "native currency case{case}"
        );
    }
    assert_eq!(at, data.len());
}

pub use openmt2001::decimal_text::decimal2;

/// Original 43a950: format an absolute f32 with the linked CRT, then place
/// the localized currency symbol before or after it. The negative sign is
/// always first, including when the symbol precedes the digits.
pub fn formatted_float_money(value: f32, symbol: &[u8], suffix: bool) -> Result<Vec<u8>, String> {
    let digits = decimal2(value.abs())?;
    let mut text = Vec::with_capacity(digits.len() + symbol.len() + 1);
    if value < 0. {
        text.push(b'-' - 32);
    }
    if !suffix {
        text.extend_from_slice(symbol);
    }
    text.extend(digits.bytes().map(|byte| byte - 32));
    if suffix {
        text.extend_from_slice(symbol);
    }
    Ok(text)
}

#[cfg(test)]
#[test]
#[ignore = "requires original currency fixture"]
fn matches_native_currency() {
    let data = std::fs::read(openmt2001::fixtures::path("NATIVE_CURRENCY")).unwrap();
    assert_eq!(&data[..8], b"MTCUR001");
    let mut at = 8;
    let word = |at: &mut usize| {
        let value = u32::from_le_bytes(data[*at..*at + 4].try_into().unwrap());
        *at += 4;
        value
    };
    let count = word(&mut at);
    for _ in 0..count {
        let bits = word(&mut at);
        let len = word(&mut at) as usize;
        assert_eq!(
            decimal2(f32::from_bits(bits)).unwrap().as_bytes(),
            &data[at..at + len],
            "{bits:08x}"
        );
        at += len;
    }
    assert_eq!(at, data.len());
}

#[cfg(test)]
#[test]
#[ignore = "requires original 43a950 symbol and side fixture"]
fn matches_native_float_money() {
    let data = std::fs::read(openmt2001::fixtures::path("NATIVE_FLOAT_MONEY")).unwrap();
    assert_eq!(&data[..8], b"MTFMON01");
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let count = word(8) as usize;
    let mut at = 12;
    for case in 0..count {
        let value = f32::from_bits(word(at));
        let suffix = word(at + 4) != 0;
        let symbol_len = word(at + 8) as usize;
        let rendered_len = word(at + 12) as usize;
        at += 16;
        let symbol = data[at..at + symbol_len]
            .iter()
            .map(|byte| byte - 32)
            .collect::<Vec<_>>();
        at += symbol_len;
        let expected = data[at..at + rendered_len]
            .iter()
            .map(|byte| byte - 32)
            .collect::<Vec<_>>();
        at += rendered_len;
        assert_eq!(
            formatted_float_money(value, &symbol, suffix).unwrap(),
            expected,
            "original 43a950 case {case}"
        );
    }
    assert_eq!(at, data.len());
}

/// Original40cd70/41dc20 palettes, submitted by40fe50 through433030.
/// The names resolve the animated mesh frame; these are runtime fills rather
/// than baked colours in the panel texture.
pub fn mpp_background(
    mesh: &openmt2001::mesh::CachedMesh<'_>,
    frame: usize,
    image: &openmt2001::pe::PeImage<'_>,
) -> Result<Surface, String> {
    mpp_background_title(mesh, frame, image, None)
}
pub fn mpp_background_title(
    mesh: &openmt2001::mesh::CachedMesh<'_>,
    frame: usize,
    image: &openmt2001::pe::PeImage<'_>,
    title: Option<[u32; 4]>,
) -> Result<Surface, String> {
    let regions = openmt2001::ui_mesh::regions(mesh, frame)?;
    let mut surface = Surface::solid();
    let body = image
        .game_data()?
        .get(openmt2001::game_data::front_end::PANEL_COLORS)
        .map_err(|error| error.to_string())?
        .body();
    for (name, colors) in mpp_palette(body) {
        // Original43af30 returns its zero-initialized rectangle when the name
        // is absent (43aca0 with part -1). The v1.4 mesh lacks slider backing2.
        if let Some(region) = regions.iter().find(|r| r.name == name) {
            surface.rect(
                region.bounds,
                if name == "P_MAIN_TITLE_AREA_BACKING" {
                    title.unwrap_or(colors)
                } else {
                    colors
                },
            );
        }
    }
    Ok(surface)
}

fn mpp_palette(body: u32) -> [(&'static str, [u32; 4]); 6] {
    [
        ("P_MAIN_MAIN_WINDOW", [body; 4]),
        (
            "P_MAIN_VERTCAL_BAR_BACKING",
            [0xff777777, 0x66777777, 0x66777777, 0xff777777],
        ),
        (
            "P_MAIN_TITLE_AREA_BACKING",
            [0xff777777, 0xff777777, 0x66777777, 0x66777777],
        ),
        ("P_MAIN_TITLE_AREA1", [0x00ff0000; 4]),
        ("P_MAIN_TITLE_AREA2", [0x00ff0000; 4]),
        ("P_MAIN_SLIDER_BACKING2", [0xff777777; 4]),
    ]
}

/// The state of one tab in a panel's tab row, as the original's button draw
/// (0x443080) resolves it.
///
/// The tab rows are toggle-mode buttons (+0x338 = 1). They are built by the
/// info-tab loop in 0x41dcf0 (block and building panels) and the
/// mode-tab loops at 0x40da50 and 0x40cfba (city and locator panels). The
/// draw starts from the normal image. Hover replaces it, or the pressed image
/// replaces it when the button is held: a press (phase 2, 0x443426) clears the
/// hover flag. A disabled button (+0x333) then takes the disabled image, and a
/// selected button (+0x336) finally takes the selected image over every other
/// state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    Normal,
    Hover,
    Pressed,
    Disabled,
    Selected,
}

impl TabState {
    pub fn of(selected: bool, disabled: bool, pressed: bool, hover: bool) -> Self {
        if selected {
            Self::Selected
        } else if disabled {
            Self::Disabled
        } else if pressed {
            Self::Pressed
        } else if hover {
            Self::Hover
        } else {
            Self::Normal
        }
    }

    /// The generic texture for this state's tab backing. 0x41dcf0, 0x40da50
    /// and 0x40cfba all load images 13 (normal), 15 (hover), 17 (disabled),
    /// 14 (pressed) and 16 (selected, the backing with the rim) into the
    /// button's five image slots.
    pub fn backing_image(self) -> usize {
        match self {
            Self::Normal => 13,
            Self::Hover => 15,
            Self::Pressed => 14,
            Self::Disabled => 17,
            Self::Selected => 16,
        }
    }
}

/// Generic image of the raised (selected) tab in a panel's tab strip.
pub const SELECTED_TAB_IMAGE: usize = 195;
/// Generic image of every other tab in the strip.
pub const TAB_IMAGE: usize = 196;
/// The translucent grey band 0x41f990 lays under the block, building and
/// business panels' tab rows (the city panel's 0x412660 has none).
pub const TAB_BAND_COLOR: u32 = 0x40909090;

/// The grey tab strip behind a panel's tab row: one tab sprite per button,
/// drawn under the button. 0x412660 (city panel pages, from 0x40fe50) and
/// 0x41f990 (block, building and business panels, from 0x401250 and 0x409d00)
/// both start at the main window's corner moved by (+1, +2) and truncated,
/// then step by the width of image 195. Each tab keeps its image's size, so it
/// frames its button with a one-pixel margin above and to the left.
#[derive(Clone, Debug, PartialEq)]
pub struct TabStrip {
    pub tabs: Vec<[f32; 4]>,
    /// The 0x41f990 band: the main window's width, from its top to one pixel
    /// below the tab height.
    pub band: [f32; 4],
}

pub fn tab_strip(window: [f32; 4], tab: [u32; 2], count: usize) -> TabStrip {
    let left = (f64::from(window[0]) + 1.).trunc() as i32;
    let top = (f64::from(window[1]) + 2.).trunc() as i32;
    let [width, height] = tab.map(|v| v as i32);
    let tabs = (0..count as i32)
        .map(|i| {
            let x = left + i * width;
            [
                x as f32,
                top as f32,
                (x + width) as f32,
                (top + height) as f32,
            ]
        })
        .collect();
    TabStrip {
        tabs,
        band: [
            window[0],
            window[1],
            window[2],
            window[1] + height as f32 + 1.,
        ],
    }
}

/// The tab strip's surfaces, to be drawn before the row's buttons. `images`
/// holds images 195 and 196; `selected` is the raised tab's position, if any.
pub fn tab_strip_surfaces(
    images: &[Surface; 2],
    window: [f32; 4],
    count: usize,
    selected: Option<usize>,
    band: bool,
) -> Vec<Surface> {
    tab_strip_surfaces_sized(
        images,
        window,
        [images[0].width, images[0].height],
        count,
        selected,
        band,
    )
}

pub fn tab_strip_surfaces_sized(
    images: &[Surface; 2],
    window: [f32; 4],
    dimensions: [u32; 2],
    count: usize,
    selected: Option<usize>,
    band: bool,
) -> Vec<Surface> {
    let strip = tab_strip(window, dimensions, count);
    let mut surfaces = Vec::with_capacity(count + 1);
    if band {
        let mut fill = Surface::solid();
        fill.rect(strip.band, [TAB_BAND_COLOR; 4]);
        surfaces.push(fill);
    }
    for (i, [l, t, r, b]) in strip.tabs.into_iter().enumerate() {
        let mut tab = images[usize::from(selected != Some(i))].clone();
        tab.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        surfaces.push(tab);
    }
    surfaces
}

pub struct MppModes {
    pub buttons: [[f32; 4]; 6],
    pub icons: [[f32; 4]; 4],
    pub header: [f32; 4],
}
/// Canonical 4:3 interface art bank dimensions for `layout`.
/// In `Widescreen`, high-DPI/Retina and ultrawide windows (e.g. 3024x1964,
/// 2560x1600, 1920x1080, 3440x1440) would otherwise divide the 1024x768 bank
/// art by physical pixels, shrinking and squishing HUD tabs and buttons.
/// Choosing the matching canonical 4:3 bank keeps bank-2 crispness and exact
/// 1:1 icon proportions across every widescreen and Retina display.
/// All legacy layouts retain the raw window dimensions unchanged.
pub fn display_bank_size(
    window: [u32; 2],
    layout: crate::render_settings::FrameLayout,
) -> [u32; 2] {
    if layout != crate::render_settings::FrameLayout::Widescreen {
        return window;
    }
    let [_, _, ui_w, ui_h] = crate::present::ui_rect(window, layout);
    if ui_w >= 1024. || ui_h >= 768. {
        [1024, 768]
    } else if ui_w >= 800. || ui_h >= 600. {
        [800, 600]
    } else {
        [640, 480]
    }
}

/// Bank selection is 0x4c0e70; 0x4c71c0 makes 1280/1600 use the
/// 640/800 divisors respectively.
pub fn resolution_bank(display: [u32; 2]) -> (usize, [u32; 2]) {
    match display[0] {
        1280 => (0, [640, 480]),
        1600 => (1, [800, 600]),
        640 => (0, [640, display[1].max(1)]),
        800 => (1, [800, display[1].max(1)]),
        _ => (2, [display[0].max(1), display[1].max(1)]),
    }
}
/// 0x40db79..0x40dbab: two units below the tab, 14 units tall.
/// 0x433010 divides before conversion to float (39 * 480 / 768 = 24).
pub fn city_header(bounds: [f32; 4], tab_heights: [u32; 3], display: [u32; 2]) -> [f32; 4] {
    let height = city_tab_dimensions(tab_heights.map(|height| [0, height]), display)[1];
    let top = bounds[1] + (height + 2) as f32;
    [bounds[0], top, bounds[2], top + 14.]
}
/// 0x4c0e70 chooses the image bank; 0x4c71c0 sets the conversion
/// divisors. Both tab sprites (0x4330b0) and buttons (0x40d90c) use
/// integer pixel conversions before placing them on the 640x480 canvas.
pub fn city_tab_dimensions(banks: [[u32; 2]; 3], display: [u32; 2]) -> [u32; 2] {
    let (bank, divisor) = resolution_bank(display);
    std::array::from_fn(|axis| banks[bank][axis] * [640, 480][axis] / divisor[axis].max(1))
}
pub fn mpp_icon(button: [f32; 4]) -> Result<[f32; 4], String> {
    use openmt2001::x87::Sum;
    let mut icon = [0.; 4];
    for axis in 0..4 {
        let mut inset = Sum::from_f64(0.025)?;
        inset.mul_f32(button[axis])?;
        if axis >= 2 {
            inset = inset.negated();
        }
        inset.add_f32(button[axis])?;
        icon[axis] = inset.to_f32();
    }
    Ok(icon)
}
/// Original40d90c..40dc09, then410dbd..410e8d. Texture195 supplies
/// horizontal spacing, texture13 the button dimensions. The supplied set
/// uses25x25 for both. Original icon inset scales absolute coordinates.
pub fn mpp_modes(bounds: [f32; 4], dimensions: [u32; 2]) -> Result<MppModes, String> {
    if dimensions.contains(&0) {
        return Err("unsupported MPP screen dimensions".into());
    }
    mpp_modes_with_spacing(bounds, dimensions, dimensions)
}

/// 0x40d90c uses image 195 for spacing and image 13 for button extents.
/// Their dimensions need not match in the higher-resolution banks.
pub fn mpp_modes_with_spacing(
    bounds: [f32; 4],
    spacing: [u32; 2],
    dimensions: [u32; 2],
) -> Result<MppModes, String> {
    use openmt2001::x87::Sum;
    if bounds.iter().any(|v| !v.is_finite() || v.abs() > 16384.)
        || dimensions.iter().chain(&spacing).any(|&v| v > 1024)
    {
        return Err("unsupported MPP screen dimensions".into());
    }
    let x = (bounds[0] + 1.).trunc() as i32 + 1;
    let y = (bounds[1] + 2.).trunc() as i32 + 1;
    let extent = |start: f32, size: u32| -> Result<f32, String> {
        let mut v = Sum::from_f64(0.9)?;
        v.mul_f32(size as f32)?;
        v.add_f32(start)?;
        Ok(v.to_f32())
    };
    let mut buttons = [[0.; 4]; 6];
    for (i, button) in buttons.iter_mut().enumerate() {
        let left = (x + i as i32 * spacing[0] as i32) as f32;
        *button = [
            left,
            y as f32,
            extent(left, dimensions[0])?,
            extent(y as f32, dimensions[1])?,
        ];
    }
    let mut icons = [[0.; 4]; 4];
    for (icon, button) in icons.iter_mut().zip(buttons) {
        *icon = mpp_icon(button)?;
    }
    Ok(MppModes {
        buttons,
        icons,
        header: [
            bounds[0],
            bounds[1] + spacing[1] as f32 + 2.,
            bounds[2],
            bounds[1] + spacing[1] as f32 + 16.,
        ],
    })
}

pub fn panel_base(
    index: &openmt2001::archive::ArchiveIndex,
    archive: &[u8],
    name: &str,
    parts: &[usize],
) -> Result<(Vec<Surface>, Vec<[f32; 4]>), String> {
    panel_frame_base(index, archive, name, parts, 0)
}

/// The original UI preset stores cull state 3 at 0x459237, which becomes
/// CULL_CW at 0x4efa5e–0x4efa69 for the shared widget mesh pass (0x43c4e0).
/// In the panel's X/-Y screen pose, reverse-facing triangles mark layout
/// regions; drawing them would back runtime translucent fills with texture.
fn panel_triangle_visible(points: [[f32; 3]; 3]) -> bool {
    let [a, b, c] = points.map(|p| [f64::from(p[0]), -f64::from(p[1])]);
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    area.is_finite() && area < 0.
}

pub fn panel_frame_base(
    index: &openmt2001::archive::ArchiveIndex,
    archive: &[u8],
    name: &str,
    parts: &[usize],
    frame: usize,
) -> Result<(Vec<Surface>, Vec<[f32; 4]>), String> {
    let payload = |name: &str| -> Result<&[u8], String> {
        let e = index
            .find(name)
            .ok_or_else(|| format!("missing panel asset {name}"))?;
        archive
            .get(e.offset as usize..(e.offset + e.length) as usize)
            .ok_or("panel asset range".into())
    };
    let mesh = openmt2001::mesh::CachedMesh::parse(payload(name)?)?;
    let bounds = openmt2001::ui_mesh::regions(&mesh, frame)?
        .iter()
        .map(|r| r.bounds)
        .collect();
    let pos = mesh.positions(frame)?;
    let uv = mesh.uvs();
    let mut base = vec![];
    for &i in parts {
        let part = mesh.parts.get(i).ok_or("missing panel part")?;
        let tex = openmt2001::texture::TextureSet::parse(payload(
            mesh.texture_names[part.texture as usize],
        )?)
        .map_err(|e| e.to_string())?;
        let mut s = Surface::from_cached_texture(&tex.textures[0]);
        let indices = part.vertex_indices().collect::<Vec<_>>();
        for triangle in indices.as_chunks::<3>().0 {
            if panel_triangle_visible(triangle.map(|v| pos[v])) {
                for &v in triangle {
                    s.vertices
                        .push([pos[v][0], -pos[v][1], 0.5, 1., 1., 1., uv[v][0], uv[v][1]]);
                    s.alpha.push(255);
                }
            }
        }
        if !s.vertices.is_empty() {
            base.push(s);
        }
    }
    Ok((base, bounds))
}
#[derive(Clone)]
pub struct Surface {
    pub vertices: Vec<[f32; 8]>,
    pub alpha: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
impl Surface {
    /// Archive records already contain the loader's colour conversion (#712).
    /// 0x4ffb42 skips 0x4ffb75 on a cache hit; 0x4ffd6f/0x4ffdb5
    /// reads the cached record and texels unchanged before registration.
    /// Collections use the equivalent cache-hit branch at 0x4ff8a7.
    /// Loose font .tab files contain metrics; their image pages are archived.
    pub fn from_cached_texture(texture: &TextureRecord<'_>) -> Self {
        Self::with_pixels(texture, texture.texels.to_vec())
    }
    fn with_pixels(texture: &TextureRecord<'_>, pixels: Vec<u8>) -> Self {
        Self {
            vertices: vec![],
            alpha: vec![],
            width: texture.width,
            height: texture.height,
            pixels,
        }
    }
    pub fn solid() -> Self {
        Self {
            vertices: vec![],
            alpha: vec![],
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        }
    }
    pub fn quad(&mut self, p: [[f32; 2]; 4], uv: [[f32; 2]; 4], c: [u32; 4]) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.vertices.push([
                p[i][0],
                p[i][1],
                0.5,
                ((c[i] >> 16) & 255) as f32 / 255.,
                ((c[i] >> 8) & 255) as f32 / 255.,
                (c[i] & 255) as f32 / 255.,
                uv[i][0],
                uv[i][1],
            ]);
            self.alpha.push((c[i] >> 24) as u8);
        }
    }
    pub fn rect(&mut self, b: [f32; 4], c: [u32; 4]) {
        let [l, t, r, b] = b;
        self.quad([[l, t], [l, b], [r, b], [r, t]], [[0., 0.]; 4], c);
    }
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], c: u32) {
        if a[0] == b[0] {
            self.rect(
                [a[0] - 0.5, a[1].min(b[1]), a[0] + 0.5, a[1].max(b[1])],
                [c; 4],
            )
        } else {
            self.rect(
                [a[0].min(b[0]), a[1] - 0.5, a[0].max(b[0]), a[1] + 0.5],
                [c; 4],
            )
        }
    }
    pub fn draw(&self) -> TexturedDraw<'_> {
        TexturedDraw {
            view_projection: None,
            vertices: &self.vertices,
            specular: None,
            diffuse_alpha: Some(&self.alpha),
            light_keys: None,
            mode: SurfaceMode::Overlay,
            width: self.width,
            height: self.height,
            rgba: &self.pixels,
            mipmaps: false,
            secondary: None,
        }
    }

    pub fn same_contents(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.alpha == other.alpha
            && self.vertices.len() == other.vertices.len()
            && self.pixels == other.pixels
            && bytemuck::cast_slice::<[f32; 8], u8>(&self.vertices)
                == bytemuck::cast_slice::<[f32; 8], u8>(&other.vertices)
    }
}

pub fn same_surfaces(a: &[Surface], b: &[Surface]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_contents(y))
}

pub fn button(
    surface: &mut Surface,
    bounds: [f32; 4],
    rgb: [u8; 3],
    hover: bool,
    pressed: bool,
    disabled: bool,
) -> Result<(), String> {
    button_state(
        surface,
        bounds,
        rgb,
        openmt2001::ui_button::State {
            flag_330: pressed,
            flag_334: pressed,
            flag_335: hover && !disabled,
            flag_333: disabled,
        },
    )
}
/// Original colored backgrounds also distinguish held entry from press origin.
pub fn button_state(
    surface: &mut Surface,
    bounds: [f32; 4],
    rgb: [u8; 3],
    state: openmt2001::ui_button::State,
) -> Result<(), String> {
    use openmt2001::ui_button::{self, Primitive};
    for p in ui_button::background(bounds, rgb, state)? {
        match p {
            Primitive::Gradient { bounds, colors } => surface.rect(bounds, colors),
            Primitive::Outline {
                bounds: [l, t, r, b],
                color,
            } => {
                for (a, z) in [
                    ([l, t], [r, t]),
                    ([r, t], [r, b]),
                    ([r, b], [l, b]),
                    ([l, b], [l, t]),
                ] {
                    surface.line(a, z, color)
                }
            }
            Primitive::Line { start, end, color } => surface.line(start, end, color),
        }
    }
    Ok(())
}
/// Generic 442b10 switches unavailable captions to palette style 8, also
/// used by the disabled Save button. Font art retains its embossed edges.
pub fn button_label(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    disabled: bool,
) -> Result<(), String> {
    text_widget_style9(
        pages,
        tab,
        encoded,
        bounds,
        if disabled { 0xff646464 } else { 0xffffffff },
    )
}

/// 4a1250 / 4a8730 draw SELECTP before the translucent player backing.
/// Opaque name, portrait and lower-slot art then mask its interior. The
/// authored rectangles determine the border width; this is not a line box.
#[derive(Default)]
pub struct LobbyHighlight {
    tick: u32,
}
impl LobbyHighlight {
    pub fn advance(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }
    pub fn paint(&self, surface: &mut Surface, bounds: [f32; 4]) {
        let alpha = 255 - (self.tick.wrapping_mul(8) & 255);
        surface.rect(bounds, [(alpha << 24) | 0x00ff00; 4]);
    }
}
/// Shared 430b50 list bars; selection is drawn after hover in the original.
pub fn list_highlight(
    shapes: &mut Surface,
    layout: openmt2001::frontend_list::Layout,
    row: usize,
    selected: bool,
    hovered: bool,
    counter: u32,
) {
    if let Some(color) = openmt2001::frontend_list::row_color(selected, hovered, counter) {
        shapes.rect(layout.highlight(row), [color; 4]);
    }
}

/// 4406a0 style0 inset3 + 2; 4419f0 advances rows without row-edge clipping.
pub fn list_text(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    layout: openmt2001::frontend_list::Layout,
    row: usize,
) -> Result<(), String> {
    let font = openmt2001::font::Font::parse(tab)?;
    // 0x4419f0 admits whole rows, then emits whole glyphs. Widget bounds
    // choose the row count and origin; they are not a glyph clipping rectangle.
    for quad in font.layout(
        encoded,
        openmt2001::font::Layout {
            origin: layout.text_origin(row),
            depth: 0.5,
            scale: 1.,
            gap: -1,
            baseline: 0,
        },
    )? {
        pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [u32::MAX; 4]);
    }
    Ok(())
}

pub fn text(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    center: bool,
    color: u32,
) -> Result<(), String> {
    text_scaled(pages, tab, encoded, bounds, center, color, 1.)
}
/// Text palette 0x536288 entry 16 (mint, via 440ad0), the attribute every
/// original section caption passes. 0xff00ff00 is entry 4, which no caption
/// uses.
pub const SECTION_HEADER_COLOR: u32 = 0xff3afd87;
/// Text palette 0x536288 entry 16 (mint), the attribute that Save 496c70
/// and Load 4940f0 give the captions on their green field bars.
pub const FIELD_CAPTION_COLOR: u32 = 0xff3afd87;
/// Save 497ab0 and Load 494d70 fill each field's caption bar with this green
/// (palette entry 17) and the value region under it with this half-alpha
/// navy band (entry 15 at alpha 0x80), over the 0x5362c0 panel backing.
pub const FIELD_HEADER_BAR: u32 = 0xff01762f;
pub const FIELD_VALUE_BAND: u32 = 0x801f2f70;

/// Original 4a2f86/4a2fe9/4a3052/4a30bb and 49964a select style 9:
/// center each caption using its glyph extent, including vertical offsets.
/// The black outline is already in the font image. 4419f0 -> 4e7730 ->
/// 4554e0 submits one textured quad per glyph, without a shadow pass.
pub fn section_header(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
) -> Result<(), String> {
    text_widget_style9(pages, tab, encoded, bounds, SECTION_HEADER_COLOR)
}
pub fn text_fit(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    right: bool,
    color: u32,
) -> Result<(), String> {
    text_fit_with_scale(pages, tab, encoded, bounds, right, color, 1.)
}
/// Original 440540 default style 0 for the planner's static adjustment
/// captions. The widget truncates its origin and applies a two-pixel inset.
pub fn text_widget_style0(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    if bounds.into_iter().any(|value| !value.is_finite())
        || bounds[2] <= bounds[0]
        || bounds[3] <= bounds[1]
    {
        return Err("invalid text widget bounds".into());
    }
    let font = Font::parse(tab)?;
    let origin = [bounds[0].trunc() + 2., bounds[1].trunc()];
    for quad in font.layout(
        encoded,
        Layout {
            origin,
            depth: 0.5,
            scale: 1.,
            gap: -1,
            baseline: 0,
        },
    )? {
        pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
    }
    Ok(())
}
/// Original 440650 style 3, used by construction quality labels and Gameplay
/// descriptions. Rows keep full-size glyphs and the retained W line advance.
pub fn text_widget_style3(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    let font = Font::parse(tab)?;
    let w = usize::from(b'W' - 32);
    let at = 4 + w * 44 + 36;
    let height = i32::from_le_bytes(
        tab.get(at..at + 4)
            .ok_or("font W height metric")?
            .try_into()
            .unwrap(),
    );
    let width = f64::from(bounds[2]) - f64::from(bounds[0]);
    let widget_height = f64::from(bounds[3]) - f64::from(bounds[1]);
    if !width.is_finite() || !widget_height.is_finite() || width <= 0. || widget_height <= 0. {
        return Err("invalid text widget bounds".into());
    }
    let (offsets, wrapped) =
        openmt2001::prompt_queue::wrap_with_gap(tab, encoded, width.trunc() as i32, -1)?;
    let rows = offsets.windows(2).collect::<Vec<_>>();
    let top = bounds[1].trunc()
        + ((widget_height - rows.len().max(1) as f64 * f64::from(height)) * 0.5).trunc() as f32;
    for (line, range) in rows.into_iter().enumerate() {
        // Original row storage includes one scratch terminator per row.
        let end = range[1].saturating_sub(1).min(wrapped.len());
        let row = &wrapped[range[0].min(end)..end];
        let origin = [bounds[0].trunc() + 2., top + line as f32 * height as f32];
        for quad in font.layout(
            row,
            Layout {
                origin,
                depth: 0.5,
                scale: 1.,
                gap: -1,
                baseline: 0,
            },
        )? {
            pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
        }
    }
    Ok(())
}
/// Original 440650 style 4 at scale 1, used by construction stage headings.
/// Native 1512/1521 glyph streams fix the integer center and baseline here.
pub fn text_widget_style4(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    let font = Font::parse(tab)?;
    let height_at = 4 + usize::from(b'W' - 32) * 44 + 36;
    let height = i32::from_le_bytes(
        tab.get(height_at..height_at + 4)
            .ok_or("font W height metric")?
            .try_into()
            .unwrap(),
    );
    let span = [
        f64::from(bounds[2]) - f64::from(bounds[0]),
        f64::from(bounds[3]) - f64::from(bounds[1]),
    ];
    if span.into_iter().any(|v| !v.is_finite() || v <= 0.) {
        return Err("invalid text widget bounds".into());
    }
    let (offsets, wrapped) =
        openmt2001::prompt_queue::wrap_with_gap(tab, encoded, span[0].trunc() as i32, -1)?;
    let rows = offsets.windows(2).collect::<Vec<_>>();
    let top = bounds[1].trunc()
        + ((span[1] - rows.len().max(1) as f64 * f64::from(height)) * 0.5).trunc() as f32;
    for (line, range) in rows.into_iter().enumerate() {
        // Native line storage includes one terminal scratch byte per row.
        let end = range[1].saturating_sub(1).min(wrapped.len());
        let row = &wrapped[range[0].min(end)..end];
        let width = f64::from(text_width(tab, row, 1.)?);
        let origin = [
            bounds[0].trunc() + ((span[0] - width) * 0.5 + 0.5).trunc() as f32,
            top + line as f32 * height as f32,
        ];
        for quad in font.layout(
            row,
            Layout {
                origin,
                depth: 0.5,
                scale: 1.,
                gap: -1,
                baseline: 0,
            },
        )? {
            pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
        }
    }
    Ok(())
}
/// Original 440650 style 5, used by the construction "current of total"
/// numeric captions. Native glyph origins are right aligned and vertically
/// centered without rescaling the font.
pub fn text_widget_style5(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    let font = Font::parse(tab)?;
    let height_at = 4 + usize::from(b'W' - 32) * 44 + 36;
    let height = i32::from_le_bytes(
        tab.get(height_at..height_at + 4)
            .ok_or("font W height metric")?
            .try_into()
            .unwrap(),
    );
    let span = f64::from(bounds[3]) - f64::from(bounds[1]);
    if !span.is_finite() || span <= 0. {
        return Err("invalid text widget bounds".into());
    }
    let width = text_width(tab, encoded, 1.)? as f32;
    let origin = [
        bounds[2].trunc() - width,
        bounds[1].trunc() + ((span - f64::from(height)) * 0.5).trunc() as f32,
    ];
    for quad in font.layout(
        encoded,
        Layout {
            origin,
            depth: 0.5,
            scale: 1.,
            gap: -1,
            baseline: 0,
        },
    )? {
        pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
    }
    Ok(())
}
/// Original 440650 style 9 used by Graphics Options. Each wrapped row is
/// centered separately. Vertical centering uses the first row's greatest glyph
/// y-offset plus height for every row; advancing still uses the W line height.
pub fn text_widget_style9(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    let font = Font::parse(tab)?;
    let span = [
        f64::from(bounds[2]) - f64::from(bounds[0]),
        f64::from(bounds[3]) - f64::from(bounds[1]),
    ];
    if span.into_iter().any(|v| !v.is_finite() || v <= 0.) {
        return Err("invalid text widget bounds".into());
    }
    let (offsets, wrapped) =
        openmt2001::prompt_queue::wrap_with_gap(tab, encoded, span[0].trunc() as i32, -1)?;
    let rows = offsets
        .windows(2)
        .map(|range| {
            let end = range[1].saturating_sub(1).min(wrapped.len());
            &wrapped[range[0].min(end)..end]
        })
        .collect::<Vec<_>>();
    // 0x4406a0 calls 0x4e79b0 for row zero once, then reuses that
    // extent for the entire block. Later rows cannot move the first baseline.
    let first_height = rows
        .first()
        .into_iter()
        .flat_map(|row| row.iter())
        .map(|&glyph| {
            let record = 4 + usize::from(glyph) * 44;
            let height = i32::from_le_bytes(tab[record + 36..record + 40].try_into().unwrap());
            let offset = i32::from_le_bytes(tab[record + 40..record + 44].try_into().unwrap());
            height.wrapping_add(offset) as u32
        })
        .max()
        .unwrap_or(0) as i32;
    let total_height = first_height.wrapping_mul(rows.len().max(1) as i32);
    let w_at = 4 + usize::from(b'W' - 32) * 44 + 36;
    let line_advance = i32::from_le_bytes(tab[w_at..w_at + 4].try_into().unwrap());
    let mut y = bounds[1].trunc() + ((span[1] - f64::from(total_height)) * 0.5).trunc() as f32;
    for row in rows {
        let width = f64::from(text_width(tab, row, 1.)?);
        let x = bounds[0].trunc() + ((span[0] - width) * 0.5 + 0.5).trunc() as f32;
        for quad in font.layout(
            row,
            Layout {
                origin: [x, y],
                depth: 0.5,
                scale: 1.,
                gap: -1,
                baseline: 0,
            },
        )? {
            pages[quad.page].quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
        }
        y += line_advance as f32;
    }
    Ok(())
}
pub fn text_fit_with_scale(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    right: bool,
    color: u32,
    max_scale: f32,
) -> Result<(), String> {
    let width = text_width(tab, encoded, 1.)? as f32;
    let scale = if width > 0. {
        ((bounds[2] - bounds[0]) / width).min(max_scale)
    } else {
        max_scale
    };
    let scaled_width = text_width(tab, encoded, scale)? as f32;
    text_scaled(
        pages,
        tab,
        encoded,
        [
            if right {
                bounds[2] - scaled_width
            } else {
                bounds[0]
            },
            bounds[1],
            bounds[2],
            bounds[3],
        ],
        false,
        color,
        scale,
    )
}
/// Original4e74f0 sums each truncated glyph advance, including the global
/// minus-one gap set by4c13de..4c145a through4e6ea0.
pub fn text_width(tab: &[u8], encoded: &[u8], scale: f32) -> Result<i32, String> {
    openmt2001::font::Font::parse(tab)?;
    if !scale.is_finite() || scale <= 0. {
        return Err("invalid text measurement scale".into());
    }
    encoded.iter().try_fold(0i32, |sum, &glyph| {
        let at = 4 + usize::from(glyph) * 44 + 32;
        let width = i32::from_le_bytes(
            tab.get(at..at + 4)
                .ok_or("text glyph metric")?
                .try_into()
                .unwrap(),
        );
        let advance = (f64::from(width.wrapping_sub(1)) * f64::from(scale)).trunc();
        if advance < f64::from(i32::MIN) || advance > f64::from(i32::MAX) {
            return Err("text advance overflow".into());
        }
        sum.checked_add(advance as i32)
            .ok_or_else(|| "text width overflow".into())
    })
}

/// Bound externally supplied text to the selected font before measuring or
/// drawing it. Missing glyphs are omitted; malformed local font assets still fail.
pub fn supported_text(tab: &[u8], encoded: &[u8]) -> Result<Vec<u8>, String> {
    let font = openmt2001::font::Font::parse(tab)?;
    Ok(encoded
        .iter()
        .copied()
        .filter(|&glyph| font.contains_glyph(glyph))
        .collect())
}

/// The common language mapping, with unsupported peer characters omitted.
pub fn literal_text(tab: &[u8], map: &[u8], text: &[u8]) -> Result<Vec<u8>, String> {
    supported_text(tab, &openmt2001::prompt_format::map_text_lossy(text, map))
}
fn text_scaled(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    center: bool,
    color: u32,
    scale: f32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    let font = Font::parse(tab)?;
    let [l, t, r, _] = bounds;
    let layout = Layout {
        origin: [0., 0.],
        depth: 0.5,
        scale,
        gap: -1,
        baseline: 0,
    };
    let width = text_width(tab, encoded, scale)? as f32;
    text_at(
        pages,
        &font,
        encoded,
        bounds,
        color,
        Layout {
            origin: [if center { (l + r - width) / 2. } else { l }, t],
            ..layout
        },
    )
}

fn text_at(
    pages: &mut [Surface],
    font: &openmt2001::font::Font<'_>,
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
    layout: openmt2001::font::Layout,
) -> Result<(), String> {
    for q in font.layout(encoded, layout)? {
        // Host clipping keeps long names inside their original widget bounds.
        // Glyph order is bottom-left, bottom-right, top-right, top-left.
        let left = q.positions[0][0];
        let right = q.positions[1][0];
        let top = q.positions[2][1];
        let bottom = q.positions[0][1];
        let clip = [
            left.max(bounds[0] - 0.5),
            top.max(bounds[1] - 0.5),
            right.min(bounds[2] - 0.5),
            bottom.min(bounds[3] - 0.5),
        ];
        if clip[0] >= clip[2] || clip[1] >= clip[3] {
            continue;
        }
        let positions = [
            [clip[0], clip[3]],
            [clip[2], clip[3]],
            [clip[2], clip[1]],
            [clip[0], clip[1]],
        ];
        let uv = positions.map(|p| {
            let x = (p[0] - left) / (right - left);
            let y = (p[1] - top) / (bottom - top);
            std::array::from_fn(|axis| {
                let upper = q.uv[3][axis] + (q.uv[2][axis] - q.uv[3][axis]) * x;
                let lower = q.uv[0][axis] + (q.uv[1][axis] - q.uv[0][axis]) * x;
                upper + (lower - upper) * y
            })
        });
        pages[q.page].quad(positions, uv, [color; 4]);
    }
    Ok(())
}

// Original432260 divides the integer mouse coordinate into maximum+1 bins.
pub fn slider_selection(track: [f32; 4], point: f32, maximum: i32, vertical: bool) -> i32 {
    let axis = usize::from(vertical);
    let mut position = openmt2001::x87::Sum::from_i32(point as i32);
    if position
        .compare(openmt2001::x87::Sum::from_f32(track[axis]).unwrap())
        .is_lt()
    {
        position = openmt2001::x87::Sum::from_f32(track[axis]).unwrap();
    }
    position.add_f32(-track[axis]).unwrap();
    let mut width = openmt2001::x87::Sum::from_f32(track[axis + 2]).unwrap();
    width.add_f32(-track[axis]).unwrap();
    position.div(width).unwrap();
    position.mul(openmt2001::x87::Sum::from_i32(maximum + 1));
    position.ftol_low_word().min(maximum)
}

// Original4321e0 stores the pixel center;432a80 sizes and clamps the handle.
pub fn slider_handle(track: [f32; 4], selection: i32, maximum: i32, vertical: bool) -> [f32; 4] {
    use openmt2001::x87::Sum;
    let axis = usize::from(vertical);
    let mut width = Sum::from_f32(track[axis + 2]).unwrap();
    width.add_f32(-track[axis]).unwrap();
    let mut size = width;
    size.div(Sum::from_i32(maximum + 1)).unwrap();
    let mut offset = width;
    offset.mul(Sum::from_i32(selection));
    offset.div(Sum::from_i32(maximum + 1)).unwrap();
    let mut half = size;
    half.mul_f32(0.5).unwrap();
    offset.add(half);
    let stored_center = offset.to_f32();
    if size.compare(Sum::from_i32(5)).is_lt() {
        size = Sum::from_i32(5);
    }
    let mut half = size;
    half.mul_f32(0.5).unwrap();
    let mut left = Sum::from_f32(stored_center).unwrap();
    left.add_f32(track[axis]).unwrap();
    left.add(half.negated());
    let mut stored_left = left.to_f32();
    if left.compare(Sum::from_f32(track[axis]).unwrap()).is_lt() {
        stored_left = track[axis];
    }
    let mut right = Sum::from_f32(stored_left).unwrap();
    right.add(size);
    if right
        .compare(Sum::from_f32(track[axis + 2]).unwrap())
        .is_gt()
    {
        left = Sum::from_f32(track[axis + 2]).unwrap();
        left.add(size.negated());
        stored_left = left.to_f32();
    }
    let mut right = Sum::from_f32(stored_left).unwrap();
    right.add(size);
    if vertical {
        [track[0] + 5., stored_left, track[2] - 5., right.to_f32()]
    } else {
        [stored_left, track[1] + 4., right.to_f32(), track[3] - 3.]
    }
}
pub fn slider_edges([l, t, r, b]: [f32; 4]) -> [[[f32; 2]; 4]; 2] {
    [
        [[l, t], [r + 0.5, t], [r, t], [r, b]],
        [[l, t + 0.5], [l, b], [l, b], [r, b]],
    ]
}
pub fn slider_arrow_texture(
    side: usize,
    pressed: bool,
    hovered: bool,
    enabled: bool,
    vertical: bool,
) -> usize {
    let base = if vertical {
        [105, 93][side]
    } else {
        97 + side * 4
    };
    base + if !enabled {
        3
    } else if pressed {
        2
    } else if hovered {
        1
    } else {
        0
    }
}

/// Original43f510/431f50 native sixteen-pixel arrows and track rectangles.
pub fn slider_arrows(bounds: [f32; 4], vertical: bool) -> [[f32; 4]; 2] {
    if vertical {
        [
            [bounds[0], bounds[1], bounds[2], bounds[1] + 16.],
            [bounds[0], bounds[3] - 16., bounds[2], bounds[3]],
        ]
    } else {
        [
            [bounds[0], bounds[1], bounds[0] + 16., bounds[3]],
            [bounds[2] - 16., bounds[1], bounds[2], bounds[3]],
        ]
    }
}
pub fn slider_track(bounds: [f32; 4], vertical: bool) -> [f32; 4] {
    if vertical {
        [bounds[0], bounds[1] + 18., bounds[2], bounds[3] - 18.]
    } else {
        [
            bounds[0] + 16.,
            bounds[1] + 0.5,
            bounds[2] - 16.,
            bounds[3] - 0.5,
        ]
    }
}

fn slider_contains([l, t, r, b]: [f32; 4], [x, y]: [f32; 2]) -> bool {
    x >= l && x <= r && y >= t && y <= b
}

/// 0x4326d0: max(primary rows, secondary rows) - visible rows + 1,
/// clamped to zero at 0x4327fe. Callers supply the actual row count; empty
/// viewport slots are not list entries. Save/Load also use this input maximum.
pub fn list_slider_extent(rows: usize, visible: usize) -> i32 {
    openmt2001::frontend_list::rich_scroll_maximum(rows, visible).min(i32::MAX as usize) as i32
}

pub struct Slider {
    pub bounds: [f32; 4],
    pub vertical: bool,
    pub value: f32,
    pub range: [f32; 2],
    pub pointer: Option<[f32; 2]>,
    pub pressed: Option<[f32; 2]>,
}
pub fn slider_background([l, t, r, b]: [f32; 4], vertical: bool, enabled: bool) -> ([f32; 4], u32) {
    let bounds = if vertical {
        [l + 2., t - 7., r - 1., b + 7.]
    } else {
        [l - 5., t + 1., r + 6., b - 1.]
    };
    (bounds, if enabled { 0xcc183088 } else { 0xcc444444 })
}
impl Slider {
    /// Original432990 paints the track before432a80 paints its handle.
    fn background_with_extent(&self, extent: i32) -> ([f32; 4], u32) {
        slider_background(
            slider_track(self.bounds, self.vertical),
            self.vertical,
            extent > 0,
        )
    }
    pub fn paint_handle(&self, surface: &mut Surface) {
        self.paint_handle_with_extent(surface, (self.range[1] - self.range[0]) as i32);
    }
    fn paint_handle_with_extent(&self, surface: &mut Surface, extent: i32) {
        let track = slider_track(self.bounds, self.vertical);
        let [min, _] = self.range;
        let value = self.value;
        let handle = slider_handle(track, (value - min) as i32, extent, self.vertical);
        let enabled = extent > 0;
        surface.rect(handle, [if enabled { 0xff1067cf } else { 0xcc676767 }; 4]);
        // Native renderer mode0 submits these exact two line strips. The portable
        // Surface.line producer expands each segment to a one-pixel quad.
        // 0x432360 sets the held flag for track input until release;
        // 0x432a80 reverses the enabled handle's two edge strips then.
        let colors = if !enabled {
            [0xb4505050, 0xb4909090]
        } else if self.pressed.is_some_and(|p| slider_contains(track, p)) {
            [0xff104790, 0xff90c0e0]
        } else {
            [0xff90c0e0, 0xff104790]
        };
        for (points, color) in slider_edges(handle).into_iter().zip(colors) {
            for segment in points.windows(2) {
                surface.line(segment[0], segment[1], color);
            }
        }
    }

    pub fn paint(&self, surface: &mut Surface, controls: &mut Vec<Surface>, textures: &[Surface]) {
        self.paint_with_extent(
            surface,
            controls,
            textures,
            (self.range[1] - self.range[0]) as i32,
        );
    }
    /// Native 431ba0→4326d0 stores a paint extent on the slider separately
    /// from the list's scrollable offset. Keep input clamping in the caller.
    pub fn paint_with_extent(
        &self,
        surface: &mut Surface,
        controls: &mut Vec<Surface>,
        textures: &[Surface],
        extent: i32,
    ) {
        let (bounds, color) = self.background_with_extent(extent);
        surface.rect(bounds, [color; 4]);
        self.paint_handle_with_extent(surface, extent);
        let enabled = extent > 0;
        for (i, arrow) in slider_arrows(self.bounds, self.vertical)
            .into_iter()
            .enumerate()
        {
            let hovered = self.pointer.is_some_and(|p| slider_contains(arrow, p));
            let captured = self.pressed.is_some_and(|p| slider_contains(arrow, p));
            let mut icon = textures
                [slider_arrow_texture(i, captured, hovered, enabled, self.vertical)]
            .clone();
            let [l, t, r, b] = arrow;
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            controls.push(icon);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scrollbar_handle_reverses_its_bevel_only_while_the_track_is_held() {
        use super::*;
        for vertical in [false, true] {
            let bounds = if vertical {
                [10., 20., 26., 220.]
            } else {
                [10., 20., 210., 36.]
            };
            let track = slider_track(bounds, vertical);
            let center = [(track[0] + track[2]) / 2., (track[1] + track[3]) / 2.];
            let arrow = [bounds[0] + 4., bounds[1] + 4.];
            for extent in [0, 4] {
                let mut slider = Slider {
                    bounds,
                    vertical,
                    value: 0.,
                    range: [0., extent as f32],
                    pointer: Some([700., 700.]),
                    pressed: None,
                };
                let mut idle = Surface::solid();
                slider.paint_handle(&mut idle);
                for pressed in [Some(center), Some(arrow), None] {
                    slider.pressed = pressed;
                    let mut surface = Surface::solid();
                    slider.paint_handle(&mut surface);
                    let rects = crate::save_dialog::solid_rects(&surface);
                    let edges = if extent == 0 {
                        [0xb4505050, 0xb4909090]
                    } else if pressed == Some(center) {
                        [0xff104790, 0xff90c0e0]
                    } else {
                        [0xff90c0e0, 0xff104790]
                    };
                    assert_eq!(
                        rects[0].1,
                        if extent == 0 { 0xcc676767 } else { 0xff1067cf }
                    );
                    assert!(rects[1..4].iter().all(|(_, c)| *c == edges[0]));
                    assert!(rects[4..7].iter().all(|(_, c)| *c == edges[1]));
                    let positions =
                        |s: &Surface| s.vertices.iter().map(|v| [v[0], v[1]]).collect::<Vec<_>>();
                    assert_eq!(positions(&surface), positions(&idle));
                    if extent == 0 || pressed != Some(center) {
                        assert_eq!(surface.vertices, idle.vertices);
                        assert_eq!(surface.alpha, idle.alpha);
                    }
                }
            }
        }
    }

    #[test]
    fn list_slider_extent_uses_actual_entries_including_the_native_boundary() {
        for rows in [0, 1, 2, 6, 20] {
            assert_eq!(super::list_slider_extent(rows, 21), 0);
        }
        // 4326d0 adds one after subtracting capacity. Exactly full and
        // overflowing lists retain that native boundary and handle sizing.
        assert_eq!(super::list_slider_extent(21, 21), 1);
        assert_eq!(super::list_slider_extent(22, 21), 2);
        assert_eq!(super::list_slider_extent(40, 21), 20);
    }

    #[test]
    fn city_header_uses_the_active_tab_bank_without_moving_tab_tops() {
        let window = [30., 29.6, 190., 300.];
        // Synthetic image heights exercise the same bank conversion as the
        // City Information, Player Info and business locator caption.
        for (display, height) in [
            ([640, 480], 25.),
            ([800, 600], 24.),
            ([1024, 768], 24.),
            ([1280, 960], 25.),
            ([1600, 1200], 24.),
        ] {
            let header = super::city_header(window, [25, 31, 39], display);
            assert_eq!(header, [30., 29.6 + height + 2., 190., 29.6 + height + 16.]);
            assert_eq!(header[3] - header[1], 14.);
            for count in [4, 6, 3] {
                let tabs = super::tab_strip(window, [25, 25], count);
                assert!(tabs.tabs.iter().all(|tab| tab[1] == 31.));
            }
            if display == [1024, 768] {
                assert_eq!(header, [30., 55.6, 190., 69.6]);
                assert_eq!((header[1] * 1.6).floor(), 88.);
                assert_eq!((31_f32 * 1.6).round(), 50.);
            }
        }
    }

    #[test]
    fn city_tabs_and_heading_share_resolution_conversion() {
        let window = [30., 29.6, 190., 300.];
        let banks = [[25, 25], [31, 31], [39, 39]];
        for (display, expected) in [
            ([640, 480], [25, 25]),
            ([800, 600], [24, 24]),
            ([1024, 768], [24, 24]),
            ([1280, 960], [25, 25]),
            ([1600, 1200], [24, 24]),
            ([1920, 1080], [13, 17]),
            ([3840, 2160], [6, 8]),
        ] {
            let size = super::city_tab_dimensions(banks, display);
            assert_eq!(size, expected);
            let heading = super::city_header(window, banks.map(|size| size[1]), display);
            let modes = super::mpp_modes(window, size).unwrap();
            assert_eq!(modes.header, heading);
            let tabs = super::tab_strip(window, size, 4);
            let images = std::array::from_fn(|_| super::Surface::solid());
            let surfaces =
                super::tab_strip_surfaces_sized(&images, window, size, 4, Some(0), false);
            for (index, tab) in tabs.tabs.iter().enumerate() {
                let button = modes.buttons[index];
                let icon = modes.icons[index];
                assert_eq!(tab[0], 31. + index as f32 * size[0] as f32);
                assert_eq!(surfaces[index].vertices[2][1], tab[3]);
                assert!(tab[3] <= heading[1], "{display:?}: tab overlaps heading");
                assert!(
                    button[3] <= heading[1],
                    "{display:?}: button overlaps heading"
                );
                assert!(icon[3] <= heading[1], "{display:?}: icon overlaps heading");
            }
        }
    }

    #[test]
    fn widescreen_display_bank_keeps_crisp_square_tabs_on_retina_and_ultrawide() {
        use crate::render_settings::FrameLayout::{Pillarbox, Stretch, Widescreen};
        let banks = [[25, 25], [31, 31], [39, 39]];
        for window in [
            [1024, 768],  // 4:3
            [1440, 900],  // 16:10
            [1728, 1117], // 16" MacBook Pro logical
            [2560, 1600], // 16:10 Retina
            [3024, 1964], // 14" MacBook Pro Retina (2x)
            [1920, 1080], // 16:9
            [2560, 1440], // 16:9 QHD
            [3440, 1440], // 21:9 ultrawide
            [3840, 2160], // 4K
        ] {
            let bank_display = super::display_bank_size(window, Widescreen);
            assert_eq!(bank_display, [1024, 768], "{window:?}");
            assert_eq!(super::resolution_bank(bank_display).0, 2);
            assert_eq!(super::city_tab_dimensions(banks, bank_display), [24, 24]);
        }
        assert_eq!(super::display_bank_size([960, 600], Widescreen), [800, 600]);
        assert_eq!(super::display_bank_size([640, 480], Widescreen), [640, 480]);
        // Legacy layouts remain completely untouched.
        for layout in [Stretch, Pillarbox] {
            assert_eq!(super::display_bank_size([3024, 1964], layout), [3024, 1964]);
        }
    }

    #[test]
    fn city_button_size_is_independent_of_tab_spacing() {
        let bounds = [30., 29.6, 190., 300.];
        let layout = super::mpp_modes_with_spacing(bounds, [24, 24], [22, 22]).unwrap();
        assert_eq!(layout.buttons[1][0] - layout.buttons[0][0], 24.);
        assert_eq!(layout.buttons[0][2], 32. + 0.9 * 22.);
        assert_eq!(
            layout.header,
            super::city_header(bounds, [25, 31, 39], [1024, 768])
        );
    }

    #[test]
    fn tab_strip_frames_each_button_and_raises_the_selected_tab() {
        use super::{Surface, TAB_BAND_COLOR, mpp_modes, tab_strip, tab_strip_surfaces};
        let window = [30., 29.6, 190., 300.];
        let strip = tab_strip(window, [25, 25], 4);
        // 0x412660/0x41f990: trunc(left + 1), trunc(top + 2), stepping by
        // image 195's width.
        assert_eq!(
            strip.tabs,
            vec![
                [31., 31., 56., 56.],
                [56., 31., 81., 56.],
                [81., 31., 106., 56.],
                [106., 31., 131., 56.],
            ]
        );
        assert_eq!(strip.band, [30., 29.6, 190., 29.6 + 26.]);
        // Every tab sits one pixel above and left of its 0x40d080 button.
        let buttons = mpp_modes(window, [25, 25]).unwrap().buttons;
        for (tab, button) in strip.tabs.iter().zip(buttons) {
            assert_eq!([tab[0] + 1., tab[1] + 1.], [button[0], button[1]]);
            assert!(tab[2] >= button[2] && tab[3] >= button[3]);
        }

        let image = |shade: u8| Surface {
            vertices: vec![],
            alpha: vec![],
            width: 25,
            height: 25,
            pixels: vec![shade; 25 * 25 * 4],
        };
        let images = [image(149), image(100)];
        let shades =
            |surfaces: &[Surface]| -> Vec<u8> { surfaces.iter().map(|s| s.pixels[0]).collect() };
        let player_tabs = tab_strip_surfaces(&images, window, 4, Some(1), false);
        assert_eq!(shades(&player_tabs), [100, 149, 100, 100]);
        assert!(player_tabs.iter().all(|s| s.vertices.len() == 6));
        let none_raised = tab_strip_surfaces(&images, window, 3, None, false);
        assert_eq!(shades(&none_raised), [100, 100, 100]);
        // The block and business panels' strips start with the grey band.
        let block_tabs = tab_strip_surfaces(&images, window, 5, Some(0), true);
        assert_eq!(block_tabs.len(), 6);
        assert_eq!(block_tabs[0].alpha, vec![(TAB_BAND_COLOR >> 24) as u8; 6]);
        assert_eq!(shades(&block_tabs[1..]), [149, 100, 100, 100, 100]);
    }

    #[test]
    fn tab_backings_follow_the_original_button_states() {
        use super::TabState;
        // 0x41dcf0 image slots: normal 13, hover 15, disabled 17, pressed 14,
        // selected 16.
        for (state, image) in [
            (TabState::Normal, 13),
            (TabState::Hover, 15),
            (TabState::Pressed, 14),
            (TabState::Disabled, 17),
            (TabState::Selected, 16),
        ] {
            assert_eq!(state.backing_image(), image, "{state:?}");
        }
        // 0x443080: the selected image wins over every other state, and the
        // disabled image over hover and press.
        assert_eq!(TabState::of(false, false, false, false), TabState::Normal);
        assert_eq!(TabState::of(false, false, false, true), TabState::Hover);
        assert_eq!(TabState::of(false, false, true, true), TabState::Pressed);
        assert_eq!(TabState::of(false, true, true, true), TabState::Disabled);
        assert_eq!(TabState::of(true, true, true, true), TabState::Selected);
        assert_eq!(TabState::of(true, false, false, false), TabState::Selected);
    }

    #[test]
    fn panel_backings_reject_clockwise_layout_faces() {
        let front = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.]];
        assert!(super::panel_triangle_visible(front));
        assert!(!super::panel_triangle_visible([
            front[0], front[2], front[1]
        ]));
        assert!(!super::panel_triangle_visible([front[0]; 3]));
        let moved = front.map(|p| [p[0] + 42., p[1] - 12., p[2] + 0.3]);
        assert!(super::panel_triangle_visible(moved));
        assert!(!super::panel_triangle_visible([[f32::NAN; 3]; 3]));
    }

    #[test]
    fn cached_texture_keeps_saturation_sensitive_rgb_and_alpha() {
        // #712: both single textures (0x4ffb42) and collections (0x4ff8a7)
        // skip saturation when their records already exist in the archive.
        let mut bytes = vec![0; 60];
        for (offset, word) in [
            (0, 1u32),
            (8, 2),
            (12, 1),
            (16, 2f32.to_bits()),
            (20, 1f32.to_bits()),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        let stored = [24, 56, 198, 128, 80, 90, 100, 0];
        bytes.extend(stored);
        let set = openmt2001::texture::TextureSet::parse(&bytes).unwrap();
        let record = &set.textures[0];
        assert_ne!(openmt2001::texture::loader_pixels(record), stored);
        let surface = super::Surface::from_cached_texture(record);
        assert_eq!((surface.width, surface.height), (2, 1));
        assert_eq!(surface.pixels, stored);
        assert!(surface.vertices.is_empty());
        assert!(surface.alpha.is_empty());
    }

    #[test]
    #[ignore = "requires original archived font collections"]
    fn archived_font_saturation_does_not_change_outline_or_alpha() {
        use openmt2001::{archive::ArchiveIndex, texture::TextureSet};
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let directory = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        for resolution in [640, 800, 1024] {
            let entry = index
                .find(&format!("gamedata2/font{resolution}/textures.gtd"))
                .unwrap();
            let set = TextureSet::parse(
                &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap();
            for (page, record) in set.textures.iter().enumerate() {
                // #712/#232: the outline is embedded in grayscale font RGB.
                // Saturation cannot restore missing black pixels or alpha.
                assert!(
                    record
                        .texels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| p[0] == p[1] && p[1] == p[2])
                );
                let converted = openmt2001::texture::loader_pixels(record);
                assert_eq!(converted, record.texels, "font{resolution} page {page}");
                assert_eq!(
                    super::Surface::from_cached_texture(record).pixels,
                    record.texels
                );
            }
        }
    }

    #[test]
    fn default_panel_loaders_cull_layout_quads_without_losing_texture_alpha_or_bounds() {
        // A front-facing textured triangle and a reverse-facing layout
        // triangle share a rectangle, as the original panel meshes do.
        let mut mesh = vec![0u8; 164];
        mesh[..8].copy_from_slice(&[3, 0, 2, 0, 1, 0, 9, 0]);
        mesh[8..12].copy_from_slice(&1u32.to_le_bytes());
        for point in [[0f32, 0., 0.], [1., 0., 0.], [1., 1., 0.]] {
            for value in point {
                mesh.extend(value.to_le_bytes());
            }
        }
        mesh.extend([0u8; 3 * 20]); // UVs and normals.
        let mut region = [0u8; 35];
        region[..6].copy_from_slice(b"LAYOUT");
        region[33] = 1;
        mesh.extend(region);
        for _ in 0..2 {
            let mut part = [0u8; 20];
            part[6..8].copy_from_slice(&3u16.to_le_bytes());
            part[16..20].copy_from_slice(&2u32.to_le_bytes());
            mesh.extend(part);
        }
        mesh.extend(6u32.to_le_bytes());
        for index in [0u16, 1, 2, 0, 2, 1] {
            mesh.extend(index.to_le_bytes());
        }
        mesh.extend(b"alpha.tt\0");
        let mut texture = vec![0u8; 60];
        for (offset, value) in [
            (0, 1u32),
            (8, 1),
            (12, 1),
            (16, 1f32.to_bits()),
            (20, 1f32.to_bits()),
        ] {
            texture[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        texture.extend([80, 90, 100, 128]);
        let mut archive = mesh.clone();
        archive.extend(texture);
        let mut directory = vec![0u8; 32 + 2 * 308];
        directory[..4].copy_from_slice(&3u32.to_le_bytes());
        directory[4..8].copy_from_slice(&2u32.to_le_bytes());
        for (i, name, offset, length) in [
            (0, "panel.tm", 0, mesh.len()),
            (1, "alpha.tt", mesh.len(), archive.len() - mesh.len()),
        ] {
            let at = 32 + i * 308;
            directory[at..at + name.len()].copy_from_slice(name.as_bytes());
            directory[at + 260..at + 264].copy_from_slice(&(offset as u32).to_le_bytes());
            directory[at + 264..at + 268].copy_from_slice(&(length as u32).to_le_bytes());
        }
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        for (base, bounds) in [
            super::panel_base(&index, &archive, "panel.tm", &[0, 1]).unwrap(),
            super::panel_frame_base(&index, &archive, "panel.tm", &[0, 1], 0).unwrap(),
        ] {
            assert_eq!(base.len(), 1);
            assert_eq!(base[0].vertices.len(), 3);
            assert_eq!(base[0].alpha, [255; 3]);
            // #712: this archive record is already converted. A second saturation
            // pass would change RGB even though it preserves alpha.
            assert_eq!(base[0].pixels, [80, 90, 100, 128]);
            assert_eq!(bounds, [[0., -1., 1., -0.]]);
        }
    }

    #[test]
    #[ignore = "requires original v1.4 Graphics Options style9 fixture"]
    fn graphics_style9_matches_native_glyph_streams() {
        assert_style9_fixture(
            "NATIVE_GRAPHICS_STYLE9",
            &[1587, 1656, 1588, 1591, 1594, 1596, 1129, 1130],
        );
    }
    #[test]
    #[ignore = "requires original v1.4 Main Options style9 fixture"]
    fn main_options_style9_matches_native_glyph_streams() {
        assert_style9_fixture(
            "NATIVE_OPTIONS_MAIN_STYLE9",
            &[1679, 1607, 1608, 1609, 1610, 1770, 1435, 1139],
        );
    }
    #[test]
    #[ignore = "requires original v1.4 in-game Options style9 fixture"]
    fn game_options_style9_matches_native_glyph_streams() {
        assert_style9_fixture("NATIVE_GAME_OPTIONS_STYLE9", &[1678, 1680, 1679, 1682]);
    }
    #[test]
    #[ignore = "requires original v1.4 Tutorial caption fixture"]
    fn tutorial_captions_match_native_glyph_streams() {
        assert_style9_fixture("NATIVE_TUTORIAL_STYLE9", &[1667, 1668]);
    }
    fn assert_style9_fixture(path: &str, ids: &[u32]) {
        let data = std::fs::read(openmt2001::fixtures::path(path)).unwrap();
        assert_eq!(&data[..8], b"MTG9TX01");
        let mut at = 8usize;
        let word = |at: &mut usize| {
            let value = u32::from_le_bytes(data[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        };
        assert_eq!(word(&mut at), 0x037f);
        let mut fonts = std::collections::HashMap::new();
        for _ in 0..word(&mut at) {
            let id = word(&mut at);
            let len = word(&mut at) as usize;
            fonts.insert(id, &data[at..at + len]);
            at += len;
        }
        assert_eq!(word(&mut at) as usize, ids.len());
        for &expected_id in ids {
            let id = word(&mut at);
            assert_eq!(id, expected_id);
            let font_id = word(&mut at);
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let len = word(&mut at) as usize;
            let encoded = &data[at..at + len];
            at += len;
            let mut pages = [super::Surface::solid(), super::Surface::solid()];
            super::text_widget_style9(&mut pages, fonts[&font_id], encoded, bounds, 0xffffffff)
                .unwrap();
            for (page, actual) in pages.iter().enumerate() {
                let count = word(&mut at) as usize;
                assert_eq!(
                    actual.vertices.len(),
                    count * 6,
                    "caption {id} page {page} count"
                );
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let got = actual.vertices[glyph * 6 + index];
                        for (axis, value) in got[..3].iter().enumerate() {
                            assert_eq!(
                                value.to_bits(),
                                word(&mut at),
                                "caption {id} page {page} glyph {glyph} vertex {vertex}:{axis}"
                            );
                        }
                    }
                }
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let got = actual.vertices[glyph * 6 + index];
                        for axis in 0..2 {
                            assert_eq!(
                                got[6 + axis].to_bits(),
                                word(&mut at),
                                "caption {id} page {page} glyph {glyph} UV {vertex}:{axis}"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(at, data.len());
    }
    #[test]
    #[ignore = "requires original v1.4 Gameplay Options caption fixture"]
    fn gameplay_captions_match_native_glyph_streams() {
        let data = std::fs::read(openmt2001::fixtures::path("NATIVE_GAMEPLAY_CAPTION")).unwrap();
        assert_eq!(&data[..8], b"MTGPTX01");
        let mut at = 8usize;
        let word = |at: &mut usize| {
            let value = u32::from_le_bytes(data[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        };
        assert_eq!(word(&mut at), 0x037f);
        let mut fonts = std::collections::HashMap::new();
        for _ in 0..word(&mut at) {
            let id = word(&mut at);
            let len = word(&mut at) as usize;
            fonts.insert(id, &data[at..at + len]);
            at += len;
        }
        assert_eq!(word(&mut at), 4);
        for expected_id in [1571, 1573, 1575, 1584] {
            let id = word(&mut at);
            assert_eq!(id, expected_id);
            let font_id = word(&mut at);
            let style = word(&mut at);
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let len = word(&mut at) as usize;
            let encoded = &data[at..at + len];
            at += len;
            let mut pages = [super::Surface::solid(), super::Surface::solid()];
            match style {
                3 => super::text_widget_style3(
                    &mut pages,
                    fonts[&font_id],
                    encoded,
                    bounds,
                    0xffffffff,
                ),
                9 => super::text_widget_style9(
                    &mut pages,
                    fonts[&font_id],
                    encoded,
                    bounds,
                    0xffffffff,
                ),
                _ => panic!("unexpected Gameplay caption style {style}"),
            }
            .unwrap();
            for (page, actual) in pages.iter().enumerate() {
                let count = word(&mut at) as usize;
                assert_eq!(
                    actual.vertices.len(),
                    count * 6,
                    "caption {id} page {page} count"
                );
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let got = actual.vertices[glyph * 6 + index];
                        for (axis, value) in got[..3].iter().enumerate() {
                            assert_eq!(
                                value.to_bits(),
                                word(&mut at),
                                "caption {id} page {page} glyph {glyph} vertex {vertex}:{axis}"
                            );
                        }
                    }
                }
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let got = actual.vertices[glyph * 6 + index];
                        for axis in 0..2 {
                            assert_eq!(
                                got[6 + axis].to_bits(),
                                word(&mut at),
                                "caption {id} page {page} glyph {glyph} UV {vertex}:{axis}"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(at, data.len());
    }
    #[test]
    #[ignore = "requires original MPP layout fixture"]
    fn mpp_mode_layout_matches_original() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_MPP_LAYOUT")).unwrap();
        assert_eq!(&bytes[..8], b"MTMPPLAY");
        let mut at = 8;
        let word = |at: &mut usize| {
            let n = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            n
        };
        for _ in 0..word(&mut at) {
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let dimensions = std::array::from_fn(|_| word(&mut at));
            let layout = super::mpp_modes(bounds, dimensions).unwrap();
            assert_eq!(word(&mut at), 7);
            for rectangle in layout
                .buttons
                .into_iter()
                .chain([layout.header])
                .chain(layout.icons)
            {
                assert_eq!(
                    rectangle.map(f32::to_bits),
                    std::array::from_fn(|_| word(&mut at))
                );
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original MPP palette fixture"]
    fn mpp_runtime_palettes_match_original() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_MPP_STYLE")).unwrap();
        assert_eq!(&bytes[..8], b"MTMPP001");
        let mut at = 8;
        let word = |at: &mut usize| {
            let n = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            n
        };
        let count = word(&mut at);
        assert_eq!(count, 2);
        for _ in 0..count {
            for (name, colors) in super::mpp_palette(0xbb000a28) {
                let len = word(&mut at) as usize;
                assert_eq!(&bytes[at..at + len], name.as_bytes());
                at += len;
                assert_eq!(std::array::from_fn::<_, 4, _>(|_| word(&mut at)), colors);
            }
        }
        assert_eq!(at, bytes.len());
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn synthetic_text_font(width: i32, height: i32) -> Vec<u8> {
    let mut tab = 96u32.to_le_bytes().to_vec();
    for _ in 0..96 {
        tab.extend([0; 32]);
        tab.extend(width.to_le_bytes());
        tab.extend(height.to_le_bytes());
        tab.extend(0i32.to_le_bytes());
    }
    tab
}

#[test]
fn singleplayer_text_style_section_header_draws_palette_entry_16_mint() {
    let tab = synthetic_text_font(7, 10);
    let mut pages = vec![Surface::solid(); 2];
    // Synthetic embossed font art: opaque black edge, white face, faded edge.
    // The original 4554e0 callback draws that image once, tinted by palette 16.
    pages[0].width = 3;
    pages[0].pixels = vec![0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 127];
    let pixels = pages[0].pixels.clone();
    section_header(&mut pages, &tab, &[33, 34], [10., 20., 110., 40.]).unwrap();
    assert_eq!(pages[0].pixels, pixels);
    assert_eq!(pages[0].vertices.len(), 12);
    let mint = [0x3a, 0xfd, 0x87].map(|c: u8| f32::from(c) / 255.);
    for vertex in &pages[0].vertices {
        for (actual, expected) in vertex[3..6].iter().zip(mint) {
            assert!((actual - expected).abs() < 1e-6, "{:?}", &vertex[3..6]);
        }
    }
    assert_eq!(pages[0].alpha, [255; 12]);
    assert_eq!(pages[0].vertices[0][0], 53.5);
    assert_eq!(pages[0].vertices[2][1], 24.5);
}

#[test]
fn section_header_centers_glyph_extent_instead_of_the_w_line_height() {
    let mut tab = synthetic_text_font(7, 10);
    for (glyph, height, offset) in [(33usize, 8i32, 3i32), (34, 12, 4)] {
        let at = 4 + glyph * 44;
        tab[at + 36..at + 40].copy_from_slice(&height.to_le_bytes());
        tab[at + 40..at + 44].copy_from_slice(&offset.to_le_bytes());
    }
    let mut pages = vec![Surface::solid(); 2];
    section_header(&mut pages, &tab, &[33, 34], [10.75, 20.75, 110.75, 44.75]).unwrap();
    // 4406a0 style 9 centers the maximum height + offset (16), not W (10).
    // Its integer origin is (54, 24), before glyph offsets and the half pixel.
    assert_eq!(&pages[0].vertices[2][..2], &[60.5, 26.5]);
    assert_eq!(&pages[0].vertices[8][..2], &[66.5, 27.5]);
    assert_eq!(pages[0].vertices[6][1], 39.5);
    assert_eq!(pages[0].vertices.len(), 12);
    assert!(pages[1].vertices.is_empty());
}

#[cfg(test)]
mod text_widget_style4_tests {
    use super::*;

    // Glyph cells 5 wide (advance 4 with the -1 gap) and 6 high, no rise;
    // glyph 2 is 4 wide so the odd width exercises the +0.5 rounding.
    fn synthetic_font() -> Vec<u8> {
        let mut tab = vec![0; 4 + 64 * 44];
        tab[..4].copy_from_slice(&64u32.to_le_bytes());
        for glyph in 0..64 {
            let at = 4 + glyph * 44;
            let width: i32 = if glyph == 2 { 4 } else { 5 };
            tab[at + 32..at + 36].copy_from_slice(&width.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&6i32.to_le_bytes());
        }
        tab
    }
    fn extent(pages: &[Surface]) -> [f32; 4] {
        pages.iter().flat_map(|p| p.vertices.iter()).fold(
            [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
            |b, v| {
                [
                    b[0].min(v[0]),
                    b[1].min(v[1]),
                    b[2].max(v[0]),
                    b[3].max(v[1]),
                ]
            },
        )
    }

    #[test]
    fn style4_centres_a_title_in_the_main_panel_bar() {
        let tab = synthetic_font();
        // The block panel's title bar: panel content left/right, 14 high.
        let bar = [30., 57.6, 190., 71.6];
        let mut pages = vec![Surface::solid(), Surface::solid()];
        text_widget_style4(&mut pages, &tab, &[33; 5], bar, 0xffffffff).unwrap();
        // Width 20: x = 30 + trunc((160 - 20) / 2 + 0.5) = 100, and
        // y = trunc(57.6) + trunc((14 - 6) / 2) = 61, less the half pixel.
        assert_eq!(extent(&pages), [99.5, 60.5, 120.5, 66.5]);

        let mut pages = vec![Surface::solid(), Surface::solid()];
        text_widget_style4(&mut pages, &tab, &[2], bar, 0xffffffff).unwrap();
        // Width 3 rounds up to x 109; plain centring would start at 108.5.
        assert_eq!(extent(&pages)[0], 108.5);
    }

    #[test]
    fn same_surfaces_detects_vertex_alpha_and_pixel_changes() {
        let mut a = Surface::solid();
        a.quad(
            [[0., 0.], [10., 0.], [10., 10.], [0., 10.]],
            [[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            [0xffffffff; 4],
        );
        let b = a.clone();
        assert!(same_surfaces(
            std::slice::from_ref(&a),
            std::slice::from_ref(&b)
        ));
        assert!(!same_surfaces(
            std::slice::from_ref(&a),
            &[b.clone(), a.clone()]
        ));

        let mut moved = b.clone();
        moved.vertices[0][0] += 1.0;
        assert!(!same_surfaces(std::slice::from_ref(&a), &[moved]));

        let mut recoloured = b.clone();
        recoloured.pixels[0] = 0x10;
        assert!(!same_surfaces(std::slice::from_ref(&a), &[recoloured]));

        let mut faded = b;
        faded.alpha[0] = 128;
        assert!(!same_surfaces(&[a], &[faded]));
    }
}

#[cfg(any(test, feature = "test-support"))]
#[path = "ui/peer_text_test.rs"]
pub mod peer_text_test;

#[cfg(test)]
#[path = "ui/text_id_tests.rs"]
mod text_id_tests;

#[cfg(test)]
#[path = "ui_draw_tests.rs"]
mod draw_tests;
